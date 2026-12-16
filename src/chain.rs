use crate::cache::CacheKey;
use crate::config::VERSION;
use crate::crypto;
use crate::format::{
    difficulty_value, format_age, format_bytes, format_hashrate, format_utc, format_xmr, now_unix,
    valid_hash,
};
use crate::rpc::{BlockHeader, BlockRef, GetInfo, PoolStats, RpcError, TxRpc};
use crate::state::AppState;
use crate::views::{
    AltblocksView, BlockView, FeeTierView, HeaderView, MempoolTxView, MempoolView, NetworkView,
    SearchResult, TxDetail, TxSummary,
};
use monero::Network;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

pub const BLOCKS_PER_PAGE: u64 = 25;
pub const MAX_MEMPOOL_TXS: usize = 250;
pub const MAX_MEMPOOL_FETCH: usize = 2000;
pub const MAX_ALTBLOCKS: usize = 50;

pub fn top_height(info: &GetInfo) -> u64 {
    info.height.saturating_sub(1)
}

pub fn daemon_network(info: &GetInfo) -> Network {
    if info.testnet || info.nettype.eq_ignore_ascii_case("testnet") {
        Network::Testnet
    } else if info.stagenet || info.nettype.eq_ignore_ascii_case("stagenet") {
        Network::Stagenet
    } else {
        Network::Mainnet
    }
}

pub fn network_name(info: &GetInfo) -> String {
    match daemon_network(info) {
        Network::Mainnet => "mainnet".into(),
        Network::Testnet => "testnet".into(),
        Network::Stagenet => "stagenet".into(),
    }
}

pub fn header_view(h: &BlockHeader, now: u64) -> HeaderView {
    let diff = difficulty_value(&h.wide_difficulty, h.difficulty);
    let cum = difficulty_value(&h.wide_cumulative_difficulty, h.cumulative_difficulty);
    HeaderView {
        height: h.height,
        hash: h.hash.to_ascii_lowercase(),
        prev_hash: h.prev_hash.to_ascii_lowercase(),
        timestamp: h.timestamp,
        timestamp_utc: format_utc(h.timestamp),
        age_seconds: now.saturating_sub(h.timestamp),
        age_display: format_age(h.timestamp, now),
        num_txes: h.num_txes,
        block_size: h.block_size,
        block_weight: h.block_weight,
        reward_atomic: h.reward.to_string(),
        reward_xmr: format_xmr(h.reward as u128),
        difficulty: diff.to_string(),
        major_version: h.major_version,
        minor_version: h.minor_version,
        nonce: h.nonce,
        cumulative_difficulty: cum.to_string(),
        depth: h.depth,
        orphan_status: h.orphan_status,
    }
}

pub async fn network_view(state: &AppState) -> Result<NetworkView, RpcError> {
    let info = state.rpc.get_info().await?;
    let (last_res, fee_res, pool_res) = tokio::join!(
        state.rpc.get_last_header(),
        state.rpc.get_fee_estimate(),
        state.rpc.get_pool_stats()
    );
    let last = last_res?;
    let fee = fee_res.ok();
    let pool = pool_res.ok();
    let public_mode = state.cfg.public_mode;
    let hide_mempool_times = state.cfg.hide_mempool_times;
    let extra = if public_mode {
        None
    } else {
        state.rpc.get_info_extra().await
    };
    let rich: &GetInfo = extra.as_deref().unwrap_or(&info);
    let now = now_unix();
    let target = if info.target > 0 { info.target } else { 120 };
    let diff = difficulty_value(&last.wide_difficulty, last.difficulty);
    let hashrate = diff / target as u128;
    let net = network_name(&info);

    let (fee_base_str, fee_base_xmr, fee_tiers) = match &fee {
        Some(f) => {
            let tiers = f
                .fees
                .iter()
                .take(8)
                .map(|t| FeeTierView {
                    per_byte_atomic: t.to_string(),
                    xmr_per_kb: format_xmr((*t as u128) * 1000),
                })
                .collect();
            (
                Some(f.fee.to_string()),
                Some(format_xmr((f.fee as u128) * 1000)),
                tiers,
            )
        }
        None => (None, None, vec![]),
    };

    let (mp_txs, mp_bytes, mp_fee_atomic, mp_fee_xmr, mp_oldest, mp_oldest_age) = match &pool {
        Some(p) => (
            p.txs_total,
            Some(p.bytes_total),
            Some(p.fee_total.to_string()),
            Some(format_xmr(p.fee_total as u128)),
            if hide_mempool_times {
                None
            } else if p.oldest > 0 {
                Some(p.oldest)
            } else {
                None
            },
            if !hide_mempool_times && p.oldest > 0 {
                Some(format_age(p.oldest, now))
            } else {
                None
            },
        ),
        None => (info.tx_pool_size, None, None, None, None, None),
    };

    let synchronized = info.synchronized && !info.busy_syncing;
    let service_degraded = info.offline || !synchronized;
    let (
        database_size,
        database_size_display,
        synchronized,
        busy_syncing,
        offline,
        restricted,
        unrestricted_available,
        incoming_connections,
        outgoing_connections,
        peer_count,
        node_version,
    ) = if public_mode {
        (
            None, None, None, None, None, None, None, None, None, None, None,
        )
    } else {
        let incoming = rich.incoming_connections_count;
        let outgoing = rich.outgoing_connections_count;
        let node_version = if rich.version.trim().is_empty() {
            None
        } else {
            Some(rich.version.trim().to_string())
        };
        (
            Some(rich.database_size),
            Some(if rich.database_size > 0 {
                format_bytes(rich.database_size)
            } else {
                "—".into()
            }),
            Some(synchronized),
            Some(info.busy_syncing),
            Some(info.offline),
            Some(info.restricted),
            Some(extra.is_some()),
            (!rich.restricted).then_some(incoming),
            (!rich.restricted).then_some(outgoing),
            (!rich.restricted).then_some(incoming.saturating_add(outgoing)),
            node_version,
        )
    };

    Ok(NetworkView {
        explorer_version: VERSION.to_string(),
        network: net,
        height: top_height(&info),
        top_hash: info.top_block_hash.to_ascii_lowercase(),
        tip_timestamp: last.timestamp,
        tip_age_display: format_age(last.timestamp, now),
        difficulty: diff.to_string(),
        hashrate_hps: hashrate.to_string(),
        hashrate_display: format_hashrate(hashrate),
        block_reward_atomic: last.reward.to_string(),
        block_reward_xmr: format_xmr(last.reward as u128),
        block_size: last.block_size,
        block_weight: last.block_weight,
        target_block_time: target,
        tx_count: info.tx_count,
        database_size,
        database_size_display,
        synchronized,
        busy_syncing,
        offline,
        restricted,
        unrestricted_available,
        incoming_connections,
        outgoing_connections,
        peer_count,
        node_version,
        mempool_txs: mp_txs,
        mempool_bytes: mp_bytes,
        mempool_fee_atomic: mp_fee_atomic,
        mempool_fee_xmr: mp_fee_xmr,
        mempool_oldest_timestamp: mp_oldest,
        mempool_oldest_age: mp_oldest_age,
        fee_base_per_byte: fee_base_str,
        fee_base_xmr_per_kb: fee_base_xmr,
        fee_tiers,
        public_mode,
        service_degraded,
    })
}

pub async fn blocks_page(
    state: &AppState,
    page: u64,
) -> Result<(Vec<HeaderView>, u64, u64, Option<u64>, Option<u64>), RpcError> {
    let info = state.rpc.get_info().await?;
    let height = top_height(&info);
    if info.height == 0 {
        return Ok((vec![], height, 0, None, None));
    }
    let offset = page.saturating_mul(BLOCKS_PER_PAGE);
    if offset > height {
        return Err(RpcError::NotFound);
    }
    let end = height.saturating_sub(offset);
    let start = end.saturating_sub(BLOCKS_PER_PAGE - 1);
    let headers = state.rpc.get_headers_range(start, end).await?;
    let now = now_unix();
    let mut views: Vec<HeaderView> = headers.iter().map(|h| header_view(h, now)).collect();
    views.reverse();
    let prev_page = if page > 0 { Some(page - 1) } else { None };
    let next_page = if start > 0 { Some(page + 1) } else { None };
    Ok((views, height, end, prev_page, next_page))
}

pub async fn block_view(state: &AppState, block_ref: BlockRef) -> Result<BlockView, RpcError> {
    let info = state.rpc.get_info().await?;
    let block = state.rpc.get_block(block_ref).await?;
    let header = &block.block_header;
    let now = now_unix();
    let mut note: Option<String> = None;
    let hashes: Vec<String> = block
        .tx_hashes
        .iter()
        .map(|h| h.to_ascii_lowercase())
        .collect();

    let mut by_hash: HashMap<String, Arc<TxRpc>> = HashMap::new();
    match state.rpc.get_txs(&hashes).await {
        Ok(txs) => {
            for tx in txs {
                by_hash.insert(tx.tx_hash.to_ascii_lowercase(), tx);
            }
        }
        Err(_) => {
            note = Some("Transaction summaries are currently unavailable.".into());
        }
    }

    let mut txs: Vec<TxSummary> = Vec::with_capacity(hashes.len());
    let mut missing = 0usize;
    for h in &hashes {
        if let Some(tx) = by_hash.get(h) {
            txs.push(crypto::tx_summary_from_rpc(tx));
        } else {
            missing += 1;
            txs.push(TxSummary {
                hash: h.clone(),
                size: 0,
                fee_atomic: None,
                fee_xmr: None,
                inputs: None,
                outputs: None,
                ring_size: None,
                coinbase: false,
                version: 0,
                confirmations: None,
                block_height: Some(header.height),
                timestamp: Some(header.timestamp),
                in_pool: false,
                double_spend_seen: false,
                rct_type: None,
            });
        }
    }
    if missing > 0 && note.is_none() {
        note = Some("Some transaction data is unavailable on this node.".into());
    }

    let raw_available = !block.blob.trim().is_empty();
    Ok(BlockView {
        header: header_view(header, now),
        prev_height: header.height.checked_sub(1),
        next_height: if header.height < top_height(&info) {
            Some(header.height + 1)
        } else {
            None
        },
        miner_tx_hash: block
            .miner_tx_hash
            .clone()
            .or_else(|| header.miner_tx_hash.clone())
            .map(|h| h.to_ascii_lowercase()),
        txs,
        tx_count: hashes.len() as u64 + 1,
        raw_available,
        raw_size_bytes: (block.blob.len() / 2) as u64,
        unavailable_note: note,
    })
}

fn minimal_tx_detail(rpc: &TxRpc, note: String) -> TxDetail {
    let block_timestamp = rpc.block_timestamp;
    TxDetail {
        hash: rpc.tx_hash.to_ascii_lowercase(),
        block_height: rpc.block_height,
        block_timestamp,
        timestamp_utc: block_timestamp.map(format_utc),
        confirmations: rpc.confirmations,
        in_pool: rpc.in_pool.unwrap_or(false),
        double_spend_seen: rpc.double_spend_seen.unwrap_or(false),
        size: rpc.available_bytes(),
        weight: None,
        fee_atomic: None,
        fee_xmr: None,
        version: 0,
        unlock_time: 0,
        rct_type: None,
        rct_type_code: None,
        coinbase: false,
        inputs: vec![],
        outputs: vec![],
        extra_hex: String::new(),
        extra_fields: vec![],
        tx_pubkey: None,
        additional_pubkeys: vec![],
        payment_id: None,
        encrypted_payment_id: None,
        pruned_partial: true,
        raw_available: !rpc.as_hex.trim().is_empty(),
        raw_hex: None,
        ring_lookup_available: false,
        ring_lookup_note: Some(note),
    }
}

pub async fn tx_detail(state: &AppState, hash: &str) -> Result<TxDetail, RpcError> {
    let rpc_tx = state.rpc.get_tx(hash).await?;
    let info = state.rpc.get_info().await?;
    let parsed = match crypto::parse_tx_rpc(&rpc_tx) {
        Ok(p) => p,
        Err(_) => {
            return Ok(minimal_tx_detail(
                &rpc_tx,
                "Transaction details are unavailable on this node (it may be a pruned node)."
                    .into(),
            ));
        }
    };

    let prefix = parsed.prefix();
    let mut all_indices = Vec::new();
    for input in &prefix.inputs {
        if let monero::TxIn::ToKey {
            amount,
            key_offsets,
            ..
        } = input
        {
            let indices =
                crypto::key_offsets_to_indices(key_offsets).map_err(|_| RpcError::InvalidData)?;
            all_indices.extend(indices.into_iter().map(|i| (amount.0, i)));
        }
    }
    all_indices.sort_unstable();
    all_indices.dedup();
    let (outs, ring_note) = if all_indices.is_empty() {
        (Some(Arc::new(HashMap::new())), None)
    } else if all_indices.len() > crate::rpc::MAX_RING_OUTPUTS {
        (
            None,
            Some(format!(
                "Ring lookup exceeds the limit of {} distinct outputs.",
                crate::rpc::MAX_RING_OUTPUTS
            )),
        )
    } else {
        match state.rpc.get_outs(&rpc_tx.tx_hash, &all_indices).await {
            Ok(map) => (Some(map), None),
            Err(e) => (
                None,
                Some(format!(
                    "Ring member lookup failed: {}",
                    map_rpc_message(&e)
                )),
            ),
        }
    };

    let mut detail =
        crypto::build_tx_detail(&parsed, Some(&rpc_tx), outs.as_deref(), top_height(&info));
    detail.in_pool = rpc_tx.in_pool.unwrap_or(false);
    detail.double_spend_seen = rpc_tx.double_spend_seen.unwrap_or(false);
    detail.raw_hex = crypto::raw_tx_hex(&rpc_tx);
    detail.raw_available = detail.raw_hex.is_some();
    detail.block_height = rpc_tx.block_height;
    detail.block_timestamp = rpc_tx.block_timestamp;
    detail.timestamp_utc = detail.block_timestamp.map(format_utc);
    detail.confirmations = rpc_tx.confirmations;
    detail.ring_lookup_available = outs.is_some();
    detail.ring_lookup_note = ring_note;
    if detail.hash.is_empty() {
        detail.hash = rpc_tx.tx_hash.to_ascii_lowercase();
    }
    Ok(detail)
}

pub fn map_rpc_message(e: &RpcError) -> String {
    match e {
        RpcError::NotFound => "transaction or block not found".into(),
        RpcError::Unsupported => "this method is not available on the connected daemon".into(),
        RpcError::Busy => "the daemon is busy; try again shortly".into(),
        RpcError::Http(401) => "Monero daemon authentication failed".into(),
        RpcError::Unreachable | RpcError::Timeout | RpcError::Http(_) => {
            "the Monero daemon could not be reached".into()
        }
        RpcError::ResponseTooLarge => "the daemon response was too large".into(),
        RpcError::InvalidData => "the daemon returned unusable data".into(),
        RpcError::Daemon { message, .. } => format!("daemon error: {message}"),
    }
}

pub struct MempoolBase {
    pub matched_hashes: usize,
    pub loaded_hashes: usize,
    pub fetched_txs: usize,
    pub stats: PoolStats,
    pub total_hashes: usize,
    pub txs: Vec<MempoolTxView>,
    pub received_time_available: bool,
    pub warning: Option<String>,
}

pub async fn mempool_base(state: &AppState, filter: &str) -> Result<Arc<MempoolBase>, RpcError> {
    let cacheable = filter.is_empty();
    if cacheable && let Some(v) = state.cache.get::<MempoolBase>(&CacheKey::MempoolBase) {
        return Ok(v);
    }
    let _flight_guard = if cacheable {
        let guard = state
            .cache
            .flight(&CacheKey::MempoolBase)
            .lock_owned()
            .await;
        if let Some(v) = state.cache.get::<MempoolBase>(&CacheKey::MempoolBase) {
            return Ok(v);
        }
        Some(guard)
    } else {
        None
    };
    let generation = state.cache.generation();
    let (stats_res, hashes_res) =
        tokio::join!(state.rpc.get_pool_stats(), state.rpc.get_pool_hashes());
    let stats = stats_res?;
    let mut transient = hashes_res.is_err();
    let mut warning = hashes_res
        .as_ref()
        .err()
        .map(|e| format!("Could not load mempool hashes: {}", map_rpc_message(e)));
    let hashes = hashes_res.unwrap_or_default();
    let hide_mempool_times = state.cfg.hide_mempool_times;
    let total_hashes = hashes.len();
    let mut selected = Vec::new();
    let mut matched_hashes = 0;
    for hash in hashes.iter().filter(|h| h.starts_with(filter)) {
        if selected.len() < MAX_MEMPOOL_FETCH {
            selected.push(hash.clone());
        }
        matched_hashes += 1;
    }
    let loaded_hashes = selected.len();
    if matched_hashes > loaded_hashes {
        let note = format!(
            "Only the first {loaded_hashes} of {matched_hashes} matching transactions were loaded for sorting. Filter by hash prefix to narrow the results."
        );
        warning = Some(match warning {
            Some(existing) => format!("{existing} {note}"),
            None => note,
        });
    }
    let now = now_unix();
    let mut txs: Vec<MempoolTxView> = vec![];
    let mut received_time_available = false;
    let mut fetched_txs = 0;

    let records = if hide_mempool_times {
        state.rpc.get_txs(&selected).await
    } else {
        state.rpc.get_pool_txs(&selected).await
    };
    match records {
        Ok(rpc_txs) => {
            fetched_txs = rpc_txs.len();
            for rpc_tx in rpc_txs {
                if rpc_tx.in_pool != Some(true) {
                    continue;
                }
                let hash = rpc_tx.tx_hash.to_ascii_lowercase();
                let (fee, size, inputs, outputs, ring_size) = match crypto::parse_tx_rpc(&rpc_tx) {
                    Ok(parsed) => {
                        let prefix = parsed.prefix();
                        let fee = crypto::tx_fee_pico(&parsed.tx);
                        let size = (!parsed.partial).then_some(parsed.size);
                        (
                            fee,
                            size,
                            Some(prefix.inputs.len() as u32),
                            Some(prefix.outputs.len() as u32),
                            Some(crypto::ring_size(prefix)),
                        )
                    }
                    Err(_) => (None, None, None, None, None),
                };
                let fee_per_byte = fee.zip(size).map(|(f, s)| f as f64 / s as f64);
                let fee_per_kb_xmr = fee
                    .zip(size)
                    .map(|(f, s)| format_xmr((f as u128 * 1000) / s as u128));
                let received_timestamp = if hide_mempool_times {
                    None
                } else {
                    rpc_tx.received_timestamp
                };
                if received_timestamp.is_some() {
                    received_time_available = true;
                }
                let age_seconds = received_timestamp.map(|ts| now.saturating_sub(ts));
                txs.push(MempoolTxView {
                    hash,
                    fee_atomic: fee.map(|f| f.to_string()),
                    fee_xmr: fee.map(|f| format_xmr(f as u128)),
                    fee_per_byte,
                    fee_per_kb_xmr,
                    size,
                    inputs,
                    outputs,
                    ring_size,
                    received_timestamp,
                    age_seconds,
                    age_display: received_timestamp.map(|ts| format_age(ts, now)),
                    double_spend_seen: rpc_tx.double_spend_seen.unwrap_or(false),
                    in_pool: true,
                });
            }
        }
        Err(e) => {
            transient = true;
            warning = Some(format!(
                "Transaction details could not be loaded: {}",
                map_rpc_message(&e)
            ));
        }
    }

    if txs.len() < selected.len() || (total_hashes == 0 && stats.txs_total > 0) {
        transient = true;
        if warning.is_none() {
            warning = Some(
                "The mempool changed or some transactions were unavailable. Refresh to retry."
                    .into(),
            );
        }
    }
    if txs.iter().any(|tx| tx.fee_per_byte.is_none()) {
        transient = true;
        let note = "Some fees or sizes are unavailable. Unknown values sort last.";
        warning = Some(match warning {
            Some(existing) => format!("{existing} {note}"),
            None => note.into(),
        });
    }
    let mut stats_out = (*stats).clone();
    if hide_mempool_times {
        stats_out.oldest = 0;
    }
    let base = Arc::new(MempoolBase {
        matched_hashes,
        loaded_hashes,
        fetched_txs,
        stats: stats_out,
        total_hashes,
        txs,
        received_time_available,
        warning,
    });
    if !cacheable || transient {
        return Ok(base);
    }
    state.cache.insert_current(
        CacheKey::MempoolBase,
        base.clone(),
        base.txs.len() * 512 + 1024,
        Duration::from_secs(5),
        generation,
    );
    Ok(base)
}

pub async fn mempool_view(
    state: &AppState,
    sort: &str,
    order: &str,
    filter: &str,
    page: usize,
    limit: usize,
) -> Result<MempoolView, RpcError> {
    let filter_norm = filter.trim().to_ascii_lowercase();
    let base = mempool_base(state, &filter_norm).await?;
    let sort_norm = match sort {
        "time" if !state.cfg.hide_mempool_times => "time",
        "fee" | "fee_rate" | "size" => sort,
        _ => "fee_rate",
    };
    let order_norm = match order {
        "asc" | "desc" => order,
        _ => "desc",
    };
    let offset = page.saturating_mul(limit);
    if page > 0 && offset >= base.txs.len() {
        return Err(RpcError::NotFound);
    }
    let mut txs = base.txs.clone();

    let missing = |tx: &MempoolTxView| match sort_norm {
        "fee" => tx.fee_atomic.is_none(),
        "size" => tx.size.is_none(),
        "time" => tx.received_timestamp.is_none(),
        _ => tx.fee_per_byte.is_none(),
    };
    txs.sort_by(|a, b| {
        if missing(a) != missing(b) {
            return missing(a).cmp(&missing(b));
        }
        let cmp = match sort_norm {
            "fee" => {
                let amount =
                    |tx: &MempoolTxView| tx.fee_atomic.as_ref().and_then(|v| v.parse::<u64>().ok());
                amount(a).cmp(&amount(b))
            }
            "size" => a.size.cmp(&b.size),
            "time" => a.received_timestamp.cmp(&b.received_timestamp),
            _ => a
                .fee_per_byte
                .partial_cmp(&b.fee_per_byte)
                .unwrap_or(std::cmp::Ordering::Equal),
        };
        let cmp = if order_norm == "asc" {
            cmp
        } else {
            cmp.reverse()
        };
        cmp.then_with(|| a.hash.cmp(&b.hash))
    });
    let txs = txs.into_iter().skip(offset).take(limit).collect();

    Ok(MempoolView {
        page,
        matched_hashes: base.matched_hashes,
        loaded_hashes: base.loaded_hashes,
        stats: base.stats.clone(),
        total_hashes: base.total_hashes,
        fetched_txs: base.fetched_txs,
        pages: base.txs.len().div_ceil(limit),
        pending_txs: base.txs.len(),
        sort: sort_norm.to_string(),
        order: order_norm.to_string(),
        filter: filter_norm,
        received_time_available: base.received_time_available,
        txs,
        warning: base.warning.clone(),
    })
}

pub async fn altblocks_view(state: &AppState) -> AltblocksView {
    if state.cfg.public_mode {
        return AltblocksView {
            available: false,
            reason: Some("Alt block data is not available on this instance.".into()),
            blocks: vec![],
            total: 0,
        };
    }
    if !state.rpc.extra_configured() {
        return AltblocksView {
            available: false,
            reason: Some(
                "This node only exposes restricted RPC. Alt blocks require an unrestricted RPC endpoint."
                    .into(),
            ),
            blocks: vec![],
            total: 0,
        };
    }
    let hashes = match state.rpc.get_alt_blocks_hashes().await {
        Ok(h) => h,
        Err(e) if e.is_unsupported() => {
            return AltblocksView {
                available: false,
                reason: Some(
                    "The configured unrestricted endpoint does not serve alt block data.".into(),
                ),
                blocks: vec![],
                total: 0,
            };
        }
        Err(_) => {
            return AltblocksView {
                available: false,
                reason: Some("Alt block data is currently unavailable.".into()),
                blocks: vec![],
                total: 0,
            };
        }
    };
    let total = hashes.len();
    let now = now_unix();
    let mut blocks = vec![];
    let mut tasks = tokio::task::JoinSet::new();
    for hash in hashes.iter().take(MAX_ALTBLOCKS) {
        let rpc = state.rpc.clone();
        let hash = hash.clone();
        tasks.spawn(async move { rpc.get_alt_header_by_hash(&hash).await });
    }
    while let Some(result) = tasks.join_next().await {
        if let Ok(Ok(header)) = result {
            blocks.push(header_view(&header, now));
        }
    }
    blocks.sort_by_key(|h| std::cmp::Reverse(h.height));
    AltblocksView {
        available: true,
        reason: (blocks.len() < total.min(MAX_ALTBLOCKS))
            .then(|| "Some alternative block headers could not be loaded.".into()),
        blocks,
        total,
    }
}

async fn block_at_time(
    state: &AppState,
    time: u64,
    date_only: bool,
) -> Result<Option<SearchResult>, RpcError> {
    let info = state.rpc.get_info().await?;
    // Genesis has a zero timestamp. Miner timestamps can also go backwards,
    // so finish the bisection with a small scan of neighboring blocks.
    let tip = top_height(&info);
    if tip == 0 || time > now_unix() {
        return Ok(None);
    }
    let (mut lo, mut hi) = (1, tip);
    while hi - lo > 32 {
        let mid = lo + (hi - lo) / 2;
        if state.rpc.get_header_by_height(mid).await?.timestamp < time {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let headers = state
        .rpc
        .get_headers_range(lo.saturating_sub(8).max(1), hi.saturating_add(8).min(tip))
        .await?;
    let nearest = headers
        .iter()
        .filter(|h| h.timestamp > 0 && (!date_only || h.timestamp / 86400 == time / 86400))
        .min_by_key(|h| h.timestamp.abs_diff(time));
    Ok(nearest
        .filter(|h| h.timestamp.abs_diff(time) <= 86400)
        .map(|h| SearchResult {
            kind: "block".into(),
            id: h.height.to_string(),
        }))
}

pub async fn search(state: &AppState, query: &str) -> Result<Option<SearchResult>, RpcError> {
    let q = query.trim();
    if let Some(time) = crate::format::parse_utc(q) {
        return block_at_time(state, time, q.trim_end_matches('Z').len() == 10).await;
    }
    if q.is_empty() {
        return Ok(None);
    }
    if !valid_hash(q) && q.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(h) = q.parse::<u64>() {
            match state.rpc.get_header_by_height(h).await {
                Ok(_) => {
                    return Ok(Some(SearchResult {
                        kind: "block".into(),
                        id: h.to_string(),
                    }));
                }
                Err(RpcError::NotFound) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
        return Ok(None);
    }
    if valid_hash(q) {
        let lower = q.to_ascii_lowercase();
        match state.rpc.get_header_by_hash(&lower).await {
            Ok(_) => {
                return Ok(Some(SearchResult {
                    kind: "block".into(),
                    id: lower,
                }));
            }
            Err(RpcError::NotFound) => {}
            Err(e) => return Err(e),
        }
        match state.rpc.get_tx(&lower).await {
            Ok(_) => {
                return Ok(Some(SearchResult {
                    kind: "transaction".into(),
                    id: lower,
                }));
            }
            Err(RpcError::NotFound) => return Ok(None),
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}
