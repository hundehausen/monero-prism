use crate::config::VERSION;
use serde_json::{Value, json};

pub fn document(hide_times: bool) -> Value {
    let mut paths = json!({});
    for (path, summary, query, fields) in [
        ("height", "Current top block", "", "height hash network"),
        (
            "networkinfo",
            "Network and available node statistics",
            "",
            "network height top_hash difficulty hashrate_hps",
        ),
        (
            "capabilities",
            "Enabled explorer features",
            "",
            "api version tools mempool_times mempool_page_size chart_windows private_search csv",
        ),
        ("version", "Explorer and API versions", "", "explorer api"),
        (
            "feeestimate",
            "Node rates per byte",
            "",
            "base_per_byte_atomic fees quantization_mask",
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
            "header txs tx_count",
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
            "hash inputs outputs in_pool confirmations",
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
            "txs block_height next_offset total",
        ),
        (
            "rawtransaction/{hash}",
            "Raw transaction hex",
            "",
            "tx_hash raw confirmations",
        ),
        (
            "mempool",
            "Sort all loaded matching pending transactions",
            "page q sort order limit",
            "page pages stats txs matched_hashes loaded_hashes truncated",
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
                    json!({"type":"integer","minimum":1,"maximum":if path=="mempool" {250}else{50}})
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
            if ty == "array" {
                properties[field]["items"] = match field {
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
                        "members":{"type":"array","items":{"type":"object"}},
                        "age_blocks_at_inclusion":{"type":"array","items":{"type":["integer","null"]}}
                    }}),
                    _ => json!({"type":"object"}),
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
