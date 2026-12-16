use crate::config::VERSION;
use serde_json::{Value, json};

fn object(fields: &[(&str, &str)]) -> Value {
    let mut properties = json!({});
    for &(kind, names) in fields {
        for name in names.split_whitespace() {
            properties[name] = match kind.strip_suffix('?') {
                Some(ty) => json!({"type":[ty,"null"]}),
                None => json!({"type":kind}),
            };
        }
    }
    json!({"type":"object","properties":properties})
}

fn array(items: Value) -> Value {
    json!({"type":"array","items":items})
}

pub fn document(hide_times: bool) -> Value {
    let header = object(&[
        (
            "integer",
            "height timestamp age_seconds num_txes block_size block_weight major_version minor_version nonce depth",
        ),
        (
            "string",
            "hash prev_hash timestamp_utc age_display reward_atomic reward_xmr difficulty cumulative_difficulty",
        ),
        ("boolean", "orphan_status"),
    ]);
    let tx_summary = object(&[
        ("string", "hash"),
        ("integer", "version size"),
        (
            "integer?",
            "inputs outputs ring_size confirmations block_height timestamp",
        ),
        ("string?", "fee_atomic fee_xmr rct_type"),
        ("boolean", "coinbase in_pool double_spend_seen"),
    ]);
    let member = object(&[
        ("integer", "index"),
        ("integer?", "height age_blocks"),
        ("string?", "age_time txid key"),
        ("boolean?", "unlocked"),
    ]);
    let mut input = object(&[
        ("boolean", "coinbase"),
        ("integer?", "height"),
        ("string", "amount_atomic"),
        ("string?", "key_image"),
    ]);
    for key in ["key_offsets", "ring_indices"] {
        input["properties"][key] = array(json!({"type":"integer"}));
    }
    input["properties"]["ring_members"] = array(member.clone());
    let mut pending = object(&[
        ("string", "hash"),
        ("string?", "fee_atomic fee_xmr fee_per_kb_xmr"),
        ("number?", "fee_per_byte"),
        ("integer?", "size inputs outputs ring_size"),
        ("boolean", "double_spend_seen in_pool"),
    ]);
    let mut pool = object(&[
        (
            "integer",
            "bytes_max bytes_med bytes_min bytes_total histo_98pc num_10m num_double_spends num_failing num_not_relayed txs_total",
        ),
        ("string", "fee_atomic fee_xmr"),
    ]);
    pool["properties"]["histo"] = array(object(&[("integer", "bytes txs")]));
    if !hide_times {
        pool["properties"]["oldest"] = json!({"type":"integer"});
        for key in ["received_timestamp", "age_seconds"] {
            pending["properties"][key] = json!({"type":["integer","null"]});
        }
        pending["properties"]["age_display"] = json!({"type":["string","null"]});
    }
    let mut paths = json!({});
    for (path, summary, query, fields) in [
        ("height", "Current top block", "", "height hash network"),
        (
            "networkinfo",
            "Network and available node statistics",
            "",
            "network height top_hash difficulty hashrate_hps explorer_version tip_timestamp tip_age_display hashrate_display block_reward_atomic block_reward_xmr block_size block_weight target_block_time tx_count database_size database_size_display synchronized busy_syncing offline restricted unrestricted_available incoming_connections outgoing_connections peer_count node_version mempool_txs mempool_bytes mempool_fee_atomic mempool_fee_xmr mempool_oldest_timestamp mempool_oldest_age fee_base_per_byte fee_base_xmr_per_kb fee_tiers",
        ),
        (
            "capabilities",
            "Enabled explorer features",
            "",
            "api version tools mempool_times mempool_page_size mempool_max_fetch chart_windows private_search csv",
        ),
        ("version", "Explorer and API versions", "", "explorer api"),
        (
            "feeestimate",
            "Node rates per byte",
            "",
            "base_per_byte_atomic base_xmr_per_kb fees quantization_mask",
        ),
        (
            "fees",
            "Rounded priority estimates",
            "weight",
            "weight tiers quantization_mask",
        ),
        (
            "stats",
            "Block window statistics",
            "blocks end",
            "network blocks start end transactions transactions_per_second empty_blocks empty_percent difficulty_change_percent rewards_xmr current_weight_limit",
        ),
        (
            "charts",
            "Chart series in ascending height order",
            "blocks end",
            "summary points",
        ),
        ("blocks.csv", "CSV block window", "blocks end", ""),
        (
            "emission",
            "Estimated supply and optional recent totals",
            "",
            "height network tail_active estimated_supply_xmr target_daily_xmr recent_blocks recent_fees_xmr recent_emission_xmr",
        ),
        (
            "blocks",
            "Newest headers first",
            "page limit",
            "network height page limit blocks",
        ),
        (
            "blocks/{start}/{end}",
            "Inclusive header range, up to 100 blocks",
            "",
            "network start end blocks",
        ),
        (
            "block/{id}",
            "Block by height or hash",
            "",
            "header txs tx_count prev_height next_height miner_tx_hash raw_available raw_size_bytes unavailable_note",
        ),
        (
            "rawblock/{id}",
            "Raw block by height or hash",
            "",
            "height hash raw",
        ),
        (
            "tx/{hash}",
            "Transaction details",
            "",
            "hash inputs outputs in_pool confirmations block_height block_timestamp timestamp_utc double_spend_seen size weight fee_atomic fee_xmr version unlock_time rct_type rct_type_code coinbase extra_hex extra_fields tx_pubkey additional_pubkeys payment_id encrypted_payment_id pruned_partial raw_available ring_lookup_available ring_lookup_note",
        ),
        (
            "tx/{hash}/status",
            "Confirmation status without ring lookup",
            "",
            "hash in_pool block_height confirmations double_spend_seen",
        ),
        (
            "tx/{hash}/rings",
            "Ring members and ages at inclusion",
            "",
            "hash block_height inputs available note",
        ),
        (
            "transactions",
            "One block, by height or tip-relative page",
            "height page offset limit",
            "txs network block_hash block_height next_offset total page offset limit",
        ),
        (
            "rawtransaction/{hash}",
            "Raw transaction hex",
            "",
            "tx_hash raw confirmations in_pool block_height",
        ),
        (
            "mempool",
            "Sort all loaded matching pending transactions",
            "page q sort order limit",
            "page pages limit has_more stats txs total_hashes matched_hashes loaded_hashes fetched_txs pending_txs returned_txs truncated sort order filter received_time_available warning",
        ),
        (
            "search/{query}",
            "Resolve a UTC date, height or hash",
            "",
            "kind id",
        ),
    ] {
        let mut params = Vec::new();
        for key in path
            .split('/')
            .filter_map(|s| s.strip_prefix('{')?.strip_suffix('}'))
        {
            let schema = match key {
                "start" | "end" => json!({"type":"integer","minimum":0}),
                "hash" => json!({"type":"string","pattern":"^[a-fA-F0-9]{64}$"}),
                _ => json!({"type":"string"}),
            };
            params.push(json!({"name":key,"in":"path","required":true,"schema":schema}));
        }
        for key in query.split_whitespace() {
            let schema = match key {
                "blocks" => json!({"type":"integer","enum":crate::stats::RANGES,"default":100}),
                "weight" => {
                    json!({"type":"integer","minimum":1,"maximum":crate::fees::MAX_WEIGHT,"default":1500})
                }
                "limit" => {
                    json!({"type":"integer","minimum":1,"maximum":if path=="mempool" {crate::chain::MAX_MEMPOOL_TXS}else{50},"default":if path=="mempool" {crate::chain::MAX_MEMPOOL_TXS}else{25}})
                }
                "q" => json!({"type":"string","pattern":"^[a-fA-F0-9]{0,64}$"}),
                "order" => json!({"type":"string","enum":["asc","desc"]}),
                "sort" => {
                    json!({"type":"string","enum":if hide_times {vec!["fee","size","fee_rate"]}else{vec!["fee","size","fee_rate","time"]}})
                }
                _ => json!({"type":"integer","minimum":0}),
            };
            params.push(json!({"name":key,"in":"query","schema":schema}));
        }
        let mut properties = json!({});
        for field in fields.split_whitespace() {
            let ty = match field {
                "version" if path == "tx/{hash}" => "integer",
                "tip_timestamp"
                | "block_size"
                | "block_weight"
                | "target_block_time"
                | "database_size"
                | "incoming_connections"
                | "outgoing_connections"
                | "peer_count"
                | "mempool_txs"
                | "mempool_bytes"
                | "mempool_oldest_timestamp"
                | "mempool_max_fetch"
                | "prev_height"
                | "next_height"
                | "raw_size_bytes"
                | "block_timestamp"
                | "size"
                | "unlock_time"
                | "rct_type_code"
                | "offset"
                | "total_hashes"
                | "fetched_txs"
                | "pending_txs"
                | "returned_txs" => "integer",
                "synchronized"
                | "busy_syncing"
                | "offline"
                | "restricted"
                | "unrestricted_available"
                | "raw_available"
                | "coinbase"
                | "pruned_partial"
                | "ring_lookup_available"
                | "has_more"
                | "received_time_available" => "boolean",
                "fee_tiers" | "extra_fields" | "additional_pubkeys" => "array",
                "blocks" if path != "stats" => "array",
                "mempool_page_size"
                | "empty_blocks"
                | "current_weight_limit"
                | "height"
                | "page"
                | "pages"
                | "start"
                | "end"
                | "weight"
                | "limit"
                | "total"
                | "confirmations"
                | "block_height"
                | "blocks"
                | "tx_count"
                | "next_offset"
                | "matched_hashes"
                | "loaded_hashes"
                | "recent_blocks" => "integer",
                "private_search" | "csv" | "tools" | "mempool_times" | "tail_active"
                | "available" | "in_pool" | "double_spend_seen" | "truncated" => "boolean",
                "inputs" | "outputs" | "txs" | "fees" | "tiers" | "points" | "chart_windows" => {
                    "array"
                }
                "stats" | "header" | "summary" => "object",
                "transactions_per_second" | "empty_percent" | "difficulty_change_percent" => {
                    "number"
                }
                _ => "string",
            };
            properties[field] = json!({"type":[ty,"null"]});
            match field {
                "header" => properties[field] = header.clone(),
                "stats" => properties[field] = pool.clone(),
                "summary" => {
                    properties[field] = object(&[
                        ("string", "network transactions rewards_xmr"),
                        ("integer", "blocks empty_blocks current_weight_limit"),
                        ("integer?", "start end"),
                        (
                            "number?",
                            "transactions_per_second empty_percent difficulty_change_percent",
                        ),
                    ])
                }
                _ => {}
            }
            if ty == "array" {
                properties[field]["items"] = match field {
                    "blocks" => header.clone(),
                    "txs" if path == "mempool" => pending.clone(),
                    "txs" => tx_summary.clone(),
                    "additional_pubkeys" => json!({"type":"string"}),
                    "extra_fields" => object(&[("string", "kind value")]),
                    "outputs" => object(&[
                        ("integer", "index"),
                        ("integer?", "view_tag"),
                        ("string?", "amount_atomic amount_xmr"),
                        ("boolean", "amount_known"),
                        ("string", "public_key"),
                    ]),
                    "fees" | "fee_tiers" => object(&[("string", "per_byte_atomic xmr_per_kb")]),
                    "chart_windows" => json!({"type":"integer"}),
                    "points" => json!({"type":"object","properties":{
                        "height":{"type":"integer"},"timestamp":{"type":"integer"},"interval_seconds":{"type":["integer","null"]},
                        "difficulty":{"type":"string"},"target_seconds":{"type":"integer"},"hashrate_hps":{"type":"string"},
                        "transactions":{"type":"integer"},"size":{"type":"integer"},"weight":{"type":"integer"},"reward_xmr":{"type":"string"}
                    }}),
                    "tiers" => json!({"type":"object","properties":{
                        "priority":{"type":"string"},"rate_atomic":{"type":"string"},"fee_atomic":{"type":"string"},"fee_xmr":{"type":"string"}
                    }}),
                    "inputs" if path.ends_with("/rings") => json!({"type":"object","properties":{
                        "input":{"type":"integer"},"indices":{"type":"array","items":{"type":"integer"}},
                        "members":{"type":"array","items":member},
                        "age_blocks_at_inclusion":{"type":"array","items":{"type":["integer","null"]}}
                    }}),
                    "inputs" => input.clone(),
                    _ => unreachable!("missing array schema for {field}"),
                };
            }
        }
        let content = if path.ends_with(".csv") {
            json!({"text/csv":{"schema":{"type":"string"}}})
        } else {
            json!({"application/json":{"schema":{"type":"object","properties":properties}}})
        };
        paths[format!("/api/v1/{path}")] = json!({"get":{"summary":summary,"parameters":params,
            "responses":{"200":{"description":"Success","content":content},"default":{"$ref":"#/components/responses/Error"}}}});
    }
    json!({"openapi":"3.1.0","info":{"title":"monero-prism","version":VERSION},"paths":paths,
    "components":{"responses":{"Error":{"description":"Request or daemon error","content":{"application/json":{"schema":{
        "type":"object","properties":{"error":{"type":"object","properties":{"code":{"type":"string"},"message":{"type":"string"}}}}
    }}}}}}})
}
