use crate::chain::{network_name, top_height};
use crate::format::{difficulty_value, format_xmr};
use crate::rpc::{BlockHeader, BlockRef, GetInfo, RpcError};
use crate::state::AppState;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

pub const RANGES: [u64; 3] = [25, 100, 720];
pub const TAIL_HEIGHT: u64 = 2_641_623;
const SUBSIDY: u128 = 600_000_000_000;

pub struct Window {
    pub info: Arc<GetInfo>,
    pub headers: Arc<Vec<BlockHeader>>,
    pub range: u64,
}

pub enum WindowError {
    Invalid(&'static str),
    Rpc(RpcError),
}

impl Window {
    pub async fn load(state: &AppState, q: &HashMap<String, String>) -> Result<Self, WindowError> {
        let range = match q.get("blocks") {
            None => 100,
            Some(s) => s
                .parse()
                .ok()
                .filter(|n| RANGES.contains(n))
                .ok_or(WindowError::Invalid("Choose 25, 100 or 720 blocks."))?,
        };
        let info = state.rpc.get_info().await.map_err(WindowError::Rpc)?;
        let end = match q.get("end") {
            None => top_height(&info),
            Some(s) => s
                .parse()
                .ok()
                .filter(|&n| n < info.height)
                .ok_or(WindowError::Invalid(
                    "Choose an end height between genesis and the current tip.",
                ))?,
        };
        let start = end.saturating_sub(range - 1);
        let headers = if info.height == 0 {
            Arc::default()
        } else {
            let headers = state
                .rpc
                .get_headers_range(start, end)
                .await
                .map_err(WindowError::Rpc)?;
            if headers.len() as u64 != end - start + 1
                || !headers.iter().zip(start..).all(|(h, n)| h.height == n)
            {
                return Err(WindowError::Rpc(RpcError::InvalidData));
            }
            headers
        };
        Ok(Self {
            info,
            headers,
            range,
        })
    }

    pub fn elapsed(&self) -> Option<u64> {
        let start = self.headers.first()?.timestamp;
        let end = self.headers.last()?.timestamp;
        end.checked_sub(start).filter(|&t| start > 0 && t > 0)
    }

    pub fn summary(&self) -> Summary {
        let headers = self.headers.as_slice();
        let edges = headers.first().zip(headers.last());
        let elapsed = self.elapsed();
        let txs = headers.iter().map(|h| u128::from(h.num_txes)).sum::<u128>();
        let tx_after_first = txs - headers.first().map_or(0, |h| h.num_txes as u128);
        let difficulty =
            |h: &BlockHeader| difficulty_value(&h.wide_difficulty, h.difficulty) as f64;
        let empty = headers.iter().filter(|h| h.num_txes == 0).count();
        Summary {
            network: network_name(&self.info),
            start: headers.first().map(|h| h.height),
            end: headers.last().map(|h| h.height),
            blocks: headers.len(),
            transactions: txs.to_string(),
            transactions_per_second: elapsed.map(|s| tx_after_first as f64 / s as f64),
            empty_blocks: empty,
            empty_percent: (!headers.is_empty())
                .then(|| empty as f64 * 100.0 / headers.len() as f64),
            difficulty_change_percent: edges
                .filter(|(a, _)| difficulty(a) > 0.0)
                .map(|(a, b)| (difficulty(b) / difficulty(a) - 1.0) * 100.0),
            rewards_xmr: format_xmr(headers.iter().map(|h| h.reward as u128).sum()),
            current_weight_limit: self.info.block_weight_limit,
        }
    }

    pub async fn fee_sample(&self, state: &AppState) -> Option<FeeSample> {
        let nonempty: Vec<_> = self.headers.iter().filter(|h| h.num_txes > 0).collect();
        let selected: Vec<_> = sample_indices(nonempty.len(), 25)
            .map(|i| nonempty[i])
            .collect();
        let total: u128 = selected.iter().map(|h| u128::from(h.num_txes)).sum();
        let quota = |n: u128| (n * total.min(250) / total) as usize;
        let mut offset = 0;
        let mut hashes = Vec::new();
        for batch in selected.chunks(5) {
            let mut tasks = tokio::task::JoinSet::new();
            for h in batch {
                // Allocate the sample proportionally so busy blocks contribute more fees.
                let before = offset;
                offset += u128::from(h.num_txes);
                let count = quota(offset) - quota(before);
                if count == 0 {
                    continue;
                }
                let rpc = state.rpc.clone();
                let height = h.height;
                let hash = h.hash.clone();
                tasks.spawn(async move {
                    let block = rpc.get_block(BlockRef::Height(height)).await.ok()?;
                    if block.block_header.height != height || block.block_header.hash != hash {
                        return None;
                    }
                    let sample = sample_indices(block.tx_hashes.len(), count)
                        .map(|i| block.tx_hashes[i].clone())
                        .collect::<Vec<_>>();
                    Some((height, sample))
                });
            }
            while let Some(result) = tasks.join_next().await {
                if let Ok(Some(sample)) = result {
                    hashes.push(sample);
                }
            }
        }
        hashes.sort_unstable_by_key(|(height, _)| *height);
        let sample: Vec<_> = hashes.into_iter().flat_map(|(_, txs)| txs).collect();
        let txs = state.rpc.get_txs(&sample).await.ok()?;
        let mut bins = [0; 5];
        let limits = [50_000_000, 100_000_000, 500_000_000, 1_000_000_000];
        for tx in txs {
            if let Ok(parsed) = crate::crypto::parse_tx_rpc(&tx)
                && let Some(fee) = crate::crypto::tx_fee_pico(&parsed.tx)
            {
                bins[limits.partition_point(|&b| b <= fee)] += 1;
            }
        }
        Some(FeeSample { bins })
    }
}

// Take the midpoint of each equal-sized slice, or every item for small inputs.
fn sample_indices(len: usize, limit: usize) -> impl Iterator<Item = usize> {
    let count = len.min(limit);
    (0..count).map(move |i| (2 * i + 1) * len / (2 * count))
}

pub struct FeeSample {
    pub bins: [usize; 5],
}

#[derive(Serialize)]
pub struct Summary {
    pub network: String,
    pub start: Option<u64>,
    pub end: Option<u64>,
    pub blocks: usize,
    pub transactions: String,
    pub transactions_per_second: Option<f64>,
    pub empty_blocks: usize,
    pub empty_percent: Option<f64>,
    pub difficulty_change_percent: Option<f64>,
    pub rewards_xmr: String,
    pub current_weight_limit: u64,
}

#[derive(Serialize)]
pub struct Emission {
    pub network: String,
    pub height: u64,
    pub tail_active: Option<bool>,
    pub estimated_supply_xmr: Option<String>,
    pub target_daily_xmr: Option<String>,
    pub recent_blocks: u64,
    pub recent_emission_xmr: Option<String>,
    pub recent_fees_xmr: Option<String>,
}

pub async fn emission(state: &AppState, info: &GetInfo) -> Emission {
    let network = network_name(info);
    let height = top_height(info);
    let tail_active = (network == "mainnet" && info.height != 0).then_some(height >= TAIL_HEIGHT);
    let supply = (tail_active == Some(true)).then(|| {
        // The two-minute reward schedule divides remaining supply by 2^19.
        let at_floor = u128::from(u64::MAX) - (SUBSIDY << 19);
        let total = at_floor + SUBSIDY * u128::from(height - TAIL_HEIGHT + 1);
        (total / 1_000_000_000_000).to_string()
    });
    let recent = if state.cfg.public_mode {
        None
    } else {
        state.rpc.recent_emission(info.height).await
    };
    Emission {
        network,
        height,
        tail_active,
        estimated_supply_xmr: supply,
        target_daily_xmr: (tail_active == Some(true)).then(|| format_xmr(SUBSIDY * 720)),
        recent_blocks: info.height.min(crate::rpc::EMISSION_BLOCKS),
        recent_emission_xmr: recent
            .as_ref()
            .map(|s| format_xmr(s.emission_amount.into())),
        recent_fees_xmr: recent.as_ref().map(|s| format_xmr(s.fee_amount.into())),
    }
}
