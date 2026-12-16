use crate::rpc::PoolStats;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct HeaderView {
    pub height: u64,
    pub hash: String,
    pub prev_hash: String,
    pub timestamp: u64,
    pub timestamp_utc: String,
    pub age_seconds: u64,
    pub age_display: String,
    pub num_txes: u64,
    pub block_size: u64,
    pub block_weight: u64,
    pub reward_atomic: String,
    pub reward_xmr: String,
    pub difficulty: String,
    pub major_version: u64,
    pub minor_version: u64,
    pub nonce: u64,
    pub cumulative_difficulty: String,
    pub depth: u64,
    pub orphan_status: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct FeeTierView {
    pub per_byte_atomic: String,
    pub xmr_per_kb: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct NetworkView {
    pub explorer_version: String,
    pub network: String,
    pub height: u64,
    pub top_hash: String,
    pub tip_timestamp: u64,
    pub tip_age_display: String,
    pub difficulty: String,
    pub hashrate_hps: String,
    pub hashrate_display: String,
    pub block_reward_atomic: String,
    pub block_reward_xmr: String,
    pub block_size: u64,
    pub block_weight: u64,
    pub target_block_time: u64,
    pub tx_count: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database_size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database_size_display: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synchronized: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy_syncing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restricted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unrestricted_available: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub incoming_connections: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outgoing_connections: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_version: Option<String>,
    pub mempool_txs: u64,
    pub mempool_bytes: Option<u64>,
    pub mempool_fee_atomic: Option<String>,
    pub mempool_fee_xmr: Option<String>,
    pub mempool_oldest_timestamp: Option<u64>,
    pub mempool_oldest_age: Option<String>,
    pub fee_base_per_byte: Option<String>,
    pub fee_base_xmr_per_kb: Option<String>,
    pub fee_tiers: Vec<FeeTierView>,
    #[serde(skip)]
    pub public_mode: bool,
    #[serde(skip)]
    pub service_degraded: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct TxSummary {
    pub hash: String,
    pub size: u64,
    pub fee_atomic: Option<String>,
    pub fee_xmr: Option<String>,
    pub inputs: Option<u32>,
    pub outputs: Option<u32>,
    pub ring_size: Option<u32>,
    pub coinbase: bool,
    pub version: u64,
    pub confirmations: Option<u64>,
    pub block_height: Option<u64>,
    pub timestamp: Option<u64>,
    pub in_pool: bool,
    pub double_spend_seen: bool,
    pub rct_type: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RingMemberView {
    pub index: u64,
    pub height: Option<u64>,
    pub age_blocks: Option<u64>,
    pub age_time: Option<String>,
    pub txid: Option<String>,
    pub key: Option<String>,
    pub unlocked: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TxInputView {
    pub coinbase: bool,
    pub height: Option<u64>,
    pub amount_atomic: String,
    pub key_image: Option<String>,
    pub key_offsets: Vec<u64>,
    pub ring_indices: Vec<u64>,
    pub ring_members: Vec<RingMemberView>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TxOutputView {
    pub index: u32,
    pub amount_atomic: Option<String>,
    pub amount_xmr: Option<String>,
    pub amount_known: bool,
    pub public_key: String,
    pub view_tag: Option<u8>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ExtraFieldView {
    pub kind: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct TxDetail {
    pub hash: String,
    pub block_height: Option<u64>,
    pub block_timestamp: Option<u64>,
    pub timestamp_utc: Option<String>,
    pub confirmations: Option<u64>,
    pub in_pool: bool,
    pub double_spend_seen: bool,
    pub size: u64,
    pub weight: Option<u64>,
    pub fee_atomic: Option<String>,
    pub fee_xmr: Option<String>,
    pub version: u64,
    pub unlock_time: u64,
    pub rct_type: Option<String>,
    pub rct_type_code: Option<u8>,
    pub coinbase: bool,
    pub inputs: Vec<TxInputView>,
    pub outputs: Vec<TxOutputView>,
    pub extra_hex: String,
    pub extra_fields: Vec<ExtraFieldView>,
    pub tx_pubkey: Option<String>,
    pub additional_pubkeys: Vec<String>,
    pub payment_id: Option<String>,
    pub encrypted_payment_id: Option<String>,
    pub pruned_partial: bool,
    pub raw_available: bool,
    #[serde(skip)]
    pub raw_hex: Option<String>,
    pub ring_lookup_available: bool,
    pub ring_lookup_note: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BlockView {
    pub header: HeaderView,
    pub prev_height: Option<u64>,
    pub next_height: Option<u64>,
    pub miner_tx_hash: Option<String>,
    pub txs: Vec<TxSummary>,
    pub tx_count: u64,
    pub raw_available: bool,
    pub raw_size_bytes: u64,
    pub unavailable_note: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct MempoolTxView {
    pub hash: String,
    pub fee_atomic: Option<String>,
    pub fee_xmr: Option<String>,
    pub fee_per_byte: Option<f64>,
    pub fee_per_kb_xmr: Option<String>,
    pub size: Option<u64>,
    pub inputs: Option<u32>,
    pub outputs: Option<u32>,
    pub ring_size: Option<u32>,
    pub received_timestamp: Option<u64>,
    pub age_seconds: Option<u64>,
    pub age_display: Option<String>,
    pub double_spend_seen: bool,
    pub in_pool: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct MempoolView {
    pub page: usize,
    pub matched_hashes: usize,
    pub loaded_hashes: usize,
    pub stats: PoolStats,
    pub total_hashes: usize,
    pub fetched_txs: usize,
    pub pages: usize,
    pub pending_txs: usize,
    pub sort: String,
    pub order: String,
    pub filter: String,
    pub received_time_available: bool,
    pub txs: Vec<MempoolTxView>,
    pub warning: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AltblocksView {
    pub available: bool,
    pub reason: Option<String>,
    pub blocks: Vec<HeaderView>,
    pub total: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct DecodedOutput {
    pub index: u32,
    pub public_key: String,
    pub matched: bool,
    pub amount_atomic: Option<String>,
    pub amount_xmr: Option<String>,
    pub amount_verified: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct DecodeResult {
    pub payment_id_matches: Option<bool>,
    pub tx_hash: String,
    pub address: String,
    pub address_type: String,
    pub network: String,
    pub tx_pubkey: Option<String>,
    pub outputs: Vec<DecodedOutput>,
    pub matched_count: usize,
    pub total_atomic: String,
    pub total_xmr: String,
    pub in_pool: bool,
    pub block_height: Option<u64>,
    pub confirmations: Option<u64>,
    pub double_spend_seen: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProveOutput {
    pub index: u32,
    pub public_key: String,
    pub amount_atomic: String,
    pub amount_xmr: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProveResult {
    pub payment_id_matches: Option<bool>,
    pub tx_hash: String,
    pub address: String,
    pub address_type: String,
    pub network: String,
    pub outputs: Vec<ProveOutput>,
    pub total_atomic: String,
    pub total_xmr: String,
    pub found: bool,
    pub in_pool: bool,
    pub block_height: Option<u64>,
    pub block_timestamp: Option<u64>,
    pub confirmations: Option<u64>,
    pub double_spend_seen: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct SearchResult {
    pub kind: String,
    pub id: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct VersionView {
    pub explorer: String,
    pub api: String,
}
