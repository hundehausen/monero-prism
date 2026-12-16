use super::*;

pub fn api_docs_page(
    network: Option<Node>,
    tools_enabled: bool,
    public_mode: bool,
    hide_mempool_times: bool,
) -> HtmlPage {
    let content = html! {
        div class="page-head" {
            div {
                p class="eyebrow" { "Read-only JSON" }
                h1 { "API" }
            }
        }
        p class="lede" { "Read-only endpoints return JSON unless marked CSV. " a href="/api/v1/openapi.json" { "OpenAPI specification" } }
        section class="panel" {
            h2 class="panel-title" { "Conventions" }
            dl class="kv kv-wide" {
                dt { "Base path" }
                dd class="mono" { "/api/v1" }
                dt { "Errors" }
                dd class="mono" { r#"{"error": {"code": "...", "message": "..."}}"# }
                dt { "Status codes" }
                dd { "200 OK · 400 invalid argument · 404 not found · 502 daemon unreachable or unusable · 503 unsupported on this node" }
                dt { "Amounts" }
                dd { "Piconero amounts are integer strings; XMR amounts are decimal strings. 1 XMR = 1,000,000,000,000 Piconero." }
                @if !public_mode {
                    dt { "Deployment" }
                    dd {
                        @if let Some(net) = &network {
                            (net.name) " · " @if net.restricted { "restricted RPC" } @else { "unrestricted RPC" }
                            @if net.extra { " · unrestricted endpoint available" }
                        } @else {
                            "Node unavailable"
                        }
                    }
                }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Endpoints" }
            div class="table-wrap" {
                table class="records" {
                    thead {
                        tr {
                            th { "Method" }
                            th { "Path" }
                            th { "Description" }
                        }
                    }
                    tbody {
                        @for (path, description) in [
                            ("height","Top block height, hash and network."),
                            ("capabilities","Available explorer features and limits."),
                            ("stats","Transactions, throughput, empty blocks and difficulty change."),
                            ("emission","Mainnet supply estimate and available emission totals."),
                            ("charts","Chart series. Use blocks=25, 100 or 720 and optional end height."),
                            ("blocks.csv","CSV export with the same window as charts and stats."),
                            ("fees","Rounded fees by priority. Optional weight defaults to 1500."),
                        ] {
                            tr { td class="mono" { "GET" } td class="mono" { a href=(format!("/api/v1/{path}")) { "/api/v1/" (path) } } td { (description) } }
                        }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/tx/{hash}/status" } td { "Confirmations and mempool status without ring lookups." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/tx/{hash}/rings" } td { "Members for each input and ages at inclusion." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/networkinfo" } td { "Height, difficulty, hashrate, reward, mempool and node stats." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/feeestimate" } td { "Base fee and fee tiers in Piconero per byte and XMR per kB." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/blocks?page=&limit=" } td { "Recent block headers, newest first. limit defaults to 25, max 50." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/blocks/{start}/{end}" } td { "Inclusive block header range. At most 100 blocks." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/block/{height-or-hash}" } td { "One block header with transaction summaries." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/tx/{hash}" } td { "One transaction with inputs, outputs, extra fields and ring members." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/transactions?page=&limit=&offset=" } td { "Block at tip - page. Use height instead of page with next_offset to stay on one block. Limit max 50." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/rawblock/{height-or-hash}" } td { "Raw serialized block blob as hex." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/rawtransaction/{hash}" } td { "Raw serialized transaction as hex, when the node holds it." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/mempool?page=&sort=&order=&q=&limit=" } td { "Sort up to 2,000 matches before paging. sort=fee_rate|fee|size" @if !hide_mempool_times { "|time" } ", order=asc|desc, page size 1–250. Check has_more, truncated and warning." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/search/{query}" } td { "Resolve a UTC date, block height, block hash or transaction hash." } }
                        tr { td class="mono" { "GET" } td class="mono" { "/api/v1/version" } td { "Explorer and API version." } }
                    }
                }
            }
        }
        section class="panel" {
            h2 class="panel-title" { "Also" }
            p class="small muted" {
                "GET " a class="mono" href="/health" { "/health" }
                @if public_mode {
                    " reports readiness and network status. GET /live checks process liveness. Verification tools are HTML-only because they accept secrets."
                } @else {
                    " reports daemon readiness and cache counters. GET /live checks process liveness. Verification tools are HTML-only because they accept secrets."
                }
            }
        }
    };
    HtmlPage::ok(layout("API", network, "api", tools_enabled, content))
}
