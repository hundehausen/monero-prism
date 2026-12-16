use crate::chain;
use crate::crypto;
use crate::design;
use crate::design::theme;
use crate::design::{Recovery, RecoveryAction, ToolError, ToolField, ToolForm, ToolValues};
use crate::format::valid_hash;
use crate::rpc::{BlockRef, RpcError};
use crate::state::AppState;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;
use std::collections::HashMap;
use zeroize::Zeroize;

const STYLE_CSS: &str = include_str!("../static/style.css");
const ICON_SVG: &str = include_str!("../assets/icon.svg");

fn rpc_error_parts(state: &AppState, e: &RpcError) -> (StatusCode, &'static str, &'static str) {
    match e {
        RpcError::Busy => (
            StatusCode::SERVICE_UNAVAILABLE,
            "Daemon busy",
            "Try again shortly.",
        ),
        RpcError::NotFound => (
            StatusCode::NOT_FOUND,
            "Not found",
            "That block or transaction was not found on this node.",
        ),
        RpcError::Unsupported => (
            StatusCode::SERVICE_UNAVAILABLE,
            "Not available on this daemon",
            if state.cfg.public_mode {
                "This feature is not available on this instance."
            } else {
                "This page needs an RPC method that the connected daemon does not expose. If this node only exposes restricted RPC, configure MONEROD_UNRESTRICTED_URL to enable it."
            },
        ),
        RpcError::Unreachable
        | RpcError::Timeout
        | RpcError::Http(_)
        | RpcError::ResponseTooLarge => (
            StatusCode::BAD_GATEWAY,
            "Daemon unavailable",
            "The Monero daemon could not be reached or returned unusable data. Try again in a moment.",
        ),
        _ => (
            StatusCode::BAD_GATEWAY,
            "Daemon error",
            "The Monero daemon returned an error while answering this request.",
        ),
    }
}

fn rpc_error_page(state: &AppState, e: &RpcError) -> design::HtmlPage {
    let (status, title, message) = rpc_error_parts(state, e);
    design::error_page(status, title, message, None, !state.cfg.disable_tools)
}

fn bad_page(state: &AppState, title: &str, message: &str) -> design::HtmlPage {
    design::error_page(
        StatusCode::BAD_REQUEST,
        title,
        message,
        None,
        !state.cfg.disable_tools,
    )
}

fn home_action() -> RecoveryAction {
    RecoveryAction::link("← Back to blocks", theme::link("/"))
}

fn looks_like_date(input: &str) -> bool {
    let bytes = input.as_bytes();
    bytes.len() >= 5 && bytes[..4].iter().all(u8::is_ascii_digit) && matches!(bytes[4], b'-' | b'/')
}

fn looks_like_address(input: &str) -> bool {
    let len = input.chars().count();
    (80..=120).contains(&len)
        && matches!(
            input.chars().next(),
            Some('4' | '5' | '7' | '8' | '9' | 'A' | 'B')
        )
        && !input.chars().any(char::is_whitespace)
        && !input.chars().all(|c| c.is_ascii_hexdigit())
}

async fn search_miss_page(
    state: &AppState,
    query: &str,
    network: Option<design::Node>,
    tools: bool,
) -> design::HtmlPage {
    let q = query.trim();
    let mut actions = vec![home_action()];
    if q.is_empty() {
        return design::recovery_page(Recovery {
            status: StatusCode::BAD_REQUEST,
            title: "Enter a search term",
            message: "Enter a block height, a 64-character block or transaction hash, or a UTC date like 2024-02-29.",
            network,
            tools_enabled: tools,
            search: Some(query),
            actions,
            tips: true,
        });
    }
    if let Some(time) = crate::format::parse_utc(q) {
        if time > crate::format::now_unix() {
            return design::recovery_page(Recovery {
                status: StatusCode::NOT_FOUND,
                title: "Date is in the future",
                message: "No block exists after the current time. Try today or an earlier UTC date.",
                network,
                tools_enabled: tools,
                search: Some(query),
                actions,
                tips: true,
            });
        }
        let date_only = q.trim_end_matches('Z').len() == 10;
        let message = if date_only {
            "No block was found on that UTC date on this node. The date may be before this chain started, or the node may still be syncing."
        } else {
            "No block was found within a day of that UTC time on this node. The time may be before this chain started, or the node may still be syncing."
        };
        return design::recovery_page(Recovery {
            status: StatusCode::NOT_FOUND,
            title: "No block near that date",
            message,
            network,
            tools_enabled: tools,
            search: Some(query),
            actions,
            tips: true,
        });
    }
    if looks_like_date(q) {
        return design::recovery_page(Recovery {
            status: StatusCode::BAD_REQUEST,
            title: "Invalid UTC date",
            message: "Use YYYY-MM-DD (for example 2024-02-29) or a UTC timestamp like 2024-02-29T12:30:00Z.",
            network,
            tools_enabled: tools,
            search: Some(query),
            actions,
            tips: true,
        });
    }
    if looks_like_address(q) {
        return match crypto::parse_address(q) {
            Ok(_) => {
                if tools {
                    actions.push(RecoveryAction::post(
                        "Inspect this address",
                        theme::link("/tools/address"),
                        "address",
                        q,
                    ));
                }
                design::recovery_page(Recovery {
                    status: StatusCode::BAD_REQUEST,
                    title: "That looks like a Monero address",
                    message: "Search finds blocks and transactions, not addresses. Use the address inspector to check its network, type, and checksum.",
                    network,
                    tools_enabled: tools,
                    search: Some(query),
                    actions,
                    tips: false,
                })
            }
            Err(message) => design::recovery_page(Recovery {
                status: StatusCode::BAD_REQUEST,
                title: "Invalid Monero address",
                message: &message,
                network,
                tools_enabled: tools,
                search: Some(query),
                actions,
                tips: false,
            }),
        };
    }
    if !valid_hash(q) && q.chars().all(|c| c.is_ascii_digit()) {
        let Ok(height) = q.parse::<u64>() else {
            return design::recovery_page(Recovery {
                status: StatusCode::BAD_REQUEST,
                title: "Invalid block height",
                message: "Block heights must be whole numbers within the chain range.",
                network,
                tools_enabled: tools,
                search: Some(query),
                actions,
                tips: true,
            });
        };
        if let Ok(info) = state.rpc.get_info().await {
            let tip = chain::top_height(&info);
            if height > tip {
                actions.insert(
                    0,
                    RecoveryAction::link("Latest block", theme::link(format!("/block/{tip}"))),
                );
                let message = format!(
                    "This node is at block #{tip}; height {height} has not been reached yet."
                );
                return design::recovery_page(Recovery {
                    status: StatusCode::NOT_FOUND,
                    title: "Block is above the current tip",
                    message: &message,
                    network,
                    tools_enabled: tools,
                    search: Some(query),
                    actions,
                    tips: true,
                });
            }
        }
        let message = format!("No block exists at height {height} on this node.");
        return design::recovery_page(Recovery {
            status: StatusCode::NOT_FOUND,
            title: "Block not found",
            message: &message,
            network,
            tools_enabled: tools,
            search: Some(query),
            actions,
            tips: true,
        });
    }
    if let Some(rest) = q.strip_prefix("0x").or_else(|| q.strip_prefix("0X"))
        && valid_hash(rest)
    {
        return design::recovery_page(Recovery {
            status: StatusCode::BAD_REQUEST,
            title: "Remove the 0x prefix",
            message: "Monero block and transaction hashes are 64 hexadecimal characters without a 0x prefix.",
            network,
            tools_enabled: tools,
            search: Some(query),
            actions,
            tips: true,
        });
    }
    if valid_hash(q) {
        let lower = q.to_ascii_lowercase();
        actions.push(RecoveryAction::link(
            "Open mempool",
            theme::link("/mempool"),
        ));
        if tools {
            actions.push(RecoveryAction::link(
                "Use TXID in verification tools",
                theme::link(format!("/tools?tx={lower}")),
            ));
        }
        return design::recovery_page(Recovery {
            status: StatusCode::NOT_FOUND,
            title: "No matching block or transaction",
            message: "No block or transaction with that hash exists in the chain or mempool on this node. Check the hash for typos, or wait a moment and search again if it was just broadcast.",
            network,
            tools_enabled: tools,
            search: Some(query),
            actions,
            tips: true,
        });
    }
    if q.chars().all(|c| c.is_ascii_hexdigit()) {
        let len = q.chars().count();
        let message = format!(
            "A block or transaction hash must be 64 hexadecimal characters (you entered {len})."
        );
        return design::recovery_page(Recovery {
            status: StatusCode::BAD_REQUEST,
            title: "Hash length is incorrect",
            message: &message,
            network,
            tools_enabled: tools,
            search: Some(query),
            actions,
            tips: true,
        });
    }
    let len = q.chars().count();
    let hex_chars = q.chars().filter(|c| c.is_ascii_hexdigit()).count();
    if (32..=80).contains(&len) && hex_chars * 2 >= len {
        return design::recovery_page(Recovery {
            status: StatusCode::BAD_REQUEST,
            title: "Invalid hash characters",
            message: "A block or transaction hash can only contain hexadecimal characters (0–9, a–f) and must be 64 characters long.",
            network,
            tools_enabled: tools,
            search: Some(query),
            actions,
            tips: true,
        });
    }
    design::recovery_page(Recovery {
        status: StatusCode::NOT_FOUND,
        title: "Nothing found",
        message: "That input is not a block height, block hash, transaction hash, or UTC date. Check the format below and try again.",
        network,
        tools_enabled: tools,
        search: Some(query),
        actions,
        tips: true,
    })
}

async fn node(state: &AppState, info: &crate::rpc::GetInfo) -> design::Node {
    let extra = !state.cfg.public_mode && state.rpc.probe_extra().await;
    node_status(state, info, extra)
}

fn node_status(state: &AppState, info: &crate::rpc::GetInfo, extra: bool) -> design::Node {
    let synced = info.synchronized && !info.busy_syncing;
    let public_mode = state.cfg.public_mode;
    design::Node {
        name: chain::network_name(info),
        restricted: info.restricted,
        extra,
        offline: info.offline,
        synced,
        public_mode,
        degraded: info.offline || !synced,
    }
}

async fn current_node(state: &AppState) -> Option<design::Node> {
    let info = state.rpc.get_info().await.ok()?;
    Some(node(state, &info).await)
}

fn text_response(
    status: StatusCode,
    content_type: &'static str,
    body: String,
    cache: &'static str,
) -> Response {
    let mut resp = (status, [(header::CONTENT_TYPE, content_type)], body).into_response();
    if let Ok(v) = HeaderValue::from_str(cache) {
        resp.headers_mut().insert(header::CACHE_CONTROL, v);
    }
    resp
}

pub async fn style_css() -> Response {
    text_response(
        StatusCode::OK,
        "text/css; charset=utf-8",
        STYLE_CSS.to_string(),
        "public, max-age=3600",
    )
}

pub async fn icon_svg() -> Response {
    text_response(
        StatusCode::OK,
        "image/svg+xml",
        ICON_SVG.to_string(),
        "public, max-age=86400",
    )
}

async fn home_impl(state: AppState, page: u64, live: bool) -> Response {
    let (net_res, blocks_res, hashes) = tokio::join!(
        chain::network_view(&state),
        chain::blocks_page(&state, page),
        state.rpc.get_pool_hashes()
    );
    let net = match net_res {
        Ok(n) => n,
        Err(e) => return rpc_error_page(&state, &e).into_response(),
    };
    let (blocks, _height, _end, prev_page, next_page) = match blocks_res {
        Ok(v) => v,
        Err(RpcError::NotFound) => {
            return design::error_page(
                StatusCode::NOT_FOUND,
                "No blocks here",
                "This page is beyond the oldest block on the chain.",
                Some(design::Node::from(&net)),
                !state.cfg.disable_tools,
            )
            .into_response();
        }
        Err(e) => return rpc_error_page(&state, &e).into_response(),
    };
    design::home_page(
        &net,
        &blocks,
        hashes.as_deref().map(Vec::as_slice).unwrap_or_default(),
        (page, prev_page, next_page),
        live,
        !state.cfg.disable_tools,
    )
    .into_response()
}

pub async fn page_home(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    home_impl(state, 0, q.get("live").is_some_and(|v| v == "1")).await
}

pub async fn page_home_number(State(state): State<AppState>, Path(page): Path<String>) -> Response {
    match page.parse::<u64>() {
        Ok(p) if p < 10_000_000 => home_impl(state, p, false).await,
        _ => bad_page(&state, "Invalid page", "Page must be a positive integer.").into_response(),
    }
}

fn parse_block_ref_input(id: &str) -> Result<BlockRef, String> {
    let t = id.trim();
    if t.is_empty() {
        return Err("block height or hash is required".into());
    }
    if !valid_hash(t) && t.chars().all(|c| c.is_ascii_digit()) {
        return t
            .parse::<u64>()
            .map(BlockRef::Height)
            .map_err(|_| "invalid block height".to_string());
    }
    if valid_hash(t) {
        return Ok(BlockRef::Hash(t.to_ascii_lowercase()));
    }
    Err("block id must be a decimal height or a 64-character block hash".into())
}

fn parse_64_hex_input(input: &str, label: &str) -> Result<String, String> {
    let t = input.trim();
    if t.is_empty() {
        return Err(format!("Enter a {label}."));
    }
    if !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "A {label} can only contain hexadecimal characters (0–9, a–f)."
        ));
    }
    if t.len() != 64 {
        return Err(format!(
            "A {label} must be 64 hexadecimal characters (you entered {}).",
            t.chars().count()
        ));
    }
    Ok(t.to_ascii_lowercase())
}

fn parse_tx_hash_input(hash: &str) -> Result<String, String> {
    parse_64_hex_input(hash, "transaction hash")
}

pub async fn page_block(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let tools = !state.cfg.disable_tools;
    let block_ref = match parse_block_ref_input(&id) {
        Ok(b) => b,
        Err(msg) => {
            let network = current_node(&state).await;
            return design::recovery_page(Recovery {
                status: StatusCode::BAD_REQUEST,
                title: "Invalid block identifier",
                message: &msg,
                network,
                tools_enabled: tools,
                search: Some(id.trim()),
                actions: vec![home_action()],
                tips: true,
            })
            .into_response();
        }
    };
    let info = match state.rpc.get_info().await {
        Ok(i) => i,
        Err(e) => return rpc_error_page(&state, &e).into_response(),
    };
    let network = node(&state, &info).await;
    let view = match chain::block_view(&state, block_ref.clone()).await {
        Ok(v) => v,
        Err(RpcError::NotFound) => {
            let mut actions = vec![home_action()];
            let (title, message) = match &block_ref {
                BlockRef::Height(height) => {
                    let tip = chain::top_height(&info);
                    if *height > tip {
                        actions.insert(
                            0,
                            RecoveryAction::link(
                                "Latest block",
                                theme::link(format!("/block/{tip}")),
                            ),
                        );
                        (
                            "Block height is above the tip".to_string(),
                            format!(
                                "This node is at block #{tip}; height {height} has not been reached yet."
                            ),
                        )
                    } else {
                        (
                            "Block not found".to_string(),
                            format!(
                                "No block exists at height {height} on this node. Try searching again or check that the node is fully synced."
                            ),
                        )
                    }
                }
                BlockRef::Hash(hash) => {
                    actions.insert(
                        0,
                        RecoveryAction::link(
                            "Try as a transaction",
                            theme::link(format!("/tx/{hash}")),
                        ),
                    );
                    (
                        "Block not found".to_string(),
                        "No block with that hash exists on this node. Check the hash for typos, or open it as a transaction if you pasted a TXID.".to_string(),
                    )
                }
            };
            return design::recovery_page(Recovery {
                status: StatusCode::NOT_FOUND,
                title: &title,
                message: &message,
                network: Some(network),
                tools_enabled: tools,
                search: Some(id.trim()),
                actions,
                tips: false,
            })
            .into_response();
        }
        Err(e) => return rpc_error_page(&state, &e).into_response(),
    };
    design::block_page(&view, Some(network), tools, false).into_response()
}

pub async fn page_block_raw(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let block_ref = match parse_block_ref_input(&id) {
        Ok(b) => b,
        Err(msg) => return bad_page(&state, "Invalid block", &msg).into_response(),
    };
    match state.rpc.get_block(block_ref).await {
        Ok(block) => {
            if block.blob.trim().is_empty() {
                design::error_page(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Raw block unavailable",
                    "The daemon did not return raw block data.",
                    None,
                    !state.cfg.disable_tools,
                )
                .into_response()
            } else {
                text_response(
                    StatusCode::OK,
                    "text/plain; charset=utf-8",
                    format!("{}\n", block.blob),
                    "no-store",
                )
            }
        }
        Err(e) => rpc_error_page(&state, &e).into_response(),
    }
}

pub async fn page_tx(
    State(state): State<AppState>,
    Path(hash): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let h = match parse_tx_hash_input(&hash) {
        Ok(h) => h,
        Err(msg) => {
            let network = current_node(&state).await;
            return design::recovery_page(Recovery {
                status: StatusCode::BAD_REQUEST,
                title: "Invalid transaction hash",
                message: &msg,
                network,
                tools_enabled: !state.cfg.disable_tools,
                search: Some(hash.trim()),
                actions: vec![home_action()],
                tips: true,
            })
            .into_response();
        }
    };
    let network = current_node(&state).await;
    render_tx(
        &state,
        &h,
        network,
        q.get("live").is_some_and(|v| v == "1"),
        false,
    )
    .await
    .into_response()
}

async fn render_tx(
    state: &AppState,
    hash: &str,
    network: Option<design::Node>,
    live: bool,
    private: bool,
) -> design::HtmlPage {
    match chain::tx_detail(state, hash).await {
        Ok(detail) => {
            let neighbors = if let Some(height) = detail.block_height.filter(|_| !detail.in_pool) {
                state.rpc.get_block(BlockRef::Height(height)).await.ok()
            } else {
                None
            };
            design::tx_page(
                &detail,
                network,
                !state.cfg.disable_tools,
                live,
                neighbors.as_deref(),
                private,
            )
        }
        Err(e) => {
            if matches!(e, RpcError::NotFound) {
                let tools = !state.cfg.disable_tools;
                let actions = vec![
                    home_action(),
                    RecoveryAction::link("Open mempool", theme::link("/mempool")),
                    RecoveryAction::link("Try as a block", theme::link(format!("/block/{hash}"))),
                ];
                design::recovery_page(Recovery {
                    status: StatusCode::NOT_FOUND,
                    title: "Transaction not found",
                    message: "No transaction with that hash was found in the chain or mempool on this node. Check the hash for typos, or wait a moment and search again if it was just broadcast.",
                    network,
                    tools_enabled: tools,
                    search: Some(hash),
                    actions,
                    tips: false,
                })
            } else {
                rpc_error_page(state, &e)
            }
        }
    }
}

pub async fn page_tx_raw(State(state): State<AppState>, Path(hash): Path<String>) -> Response {
    let h = match parse_tx_hash_input(&hash) {
        Ok(h) => h,
        Err(msg) => return bad_page(&state, "Invalid transaction", &msg).into_response(),
    };
    match state.rpc.get_tx(&h).await {
        Ok(tx) => match crypto::raw_tx_hex(&tx) {
            Some(hex) => text_response(
                StatusCode::OK,
                "text/plain; charset=utf-8",
                format!("{hex}\n"),
                "no-store",
            ),
            None => design::error_page(
                StatusCode::SERVICE_UNAVAILABLE,
                "Raw transaction unavailable",
                "This node does not hold the full raw transaction data (it may be pruned).",
                None,
                !state.cfg.disable_tools,
            )
            .into_response(),
        },
        Err(e) => rpc_error_page(&state, &e).into_response(),
    }
}

pub async fn page_fees(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> design::HtmlPage {
    let weight = match crate::fees::weight(q.get("weight")) {
        Ok(n) => n,
        Err(msg) => return bad_page(&state, "Invalid weight", msg),
    };
    match state.rpc.get_fee_estimate().await {
        Ok(fees) => design::fees::page(
            &fees,
            weight,
            current_node(&state).await,
            !state.cfg.disable_tools,
        ),
        Err(e) => rpc_error_page(&state, &e),
    }
}

pub async fn page_charts(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> design::HtmlPage {
    match crate::stats::Window::load(&state, &q).await {
        Ok(w) => design::charts::page(&w, node(&state, &w.info).await, !state.cfg.disable_tools),
        Err(e) => window_error(&state, e),
    }
}

fn window_error(state: &AppState, e: crate::stats::WindowError) -> design::HtmlPage {
    match e {
        crate::stats::WindowError::Invalid(message) => bad_page(state, "Invalid window", message),
        crate::stats::WindowError::Rpc(e) => rpc_error_page(state, &e),
    }
}

pub async fn page_stats(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> design::HtmlPage {
    let w = match crate::stats::Window::load(&state, &q).await {
        Ok(w) => w,
        Err(e) => return window_error(&state, e),
    };
    let (emission, fees, network) = tokio::join!(
        crate::stats::emission(&state, &w.info),
        tokio::time::timeout(state.cfg.request_timeout / 2, w.fee_sample(&state)),
        node(&state, &w.info)
    );
    design::network::page(
        &w,
        &emission,
        fees.ok().flatten(),
        network,
        !state.cfg.disable_tools,
    )
}

pub async fn page_mining(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> design::HtmlPage {
    let rate = match q.get("hashrate").map_or(Ok(10000u64), |v| v.parse()) {
        Ok(n @ 1..=1_000_000_000_000) => n,
        _ => {
            return bad_page(
                &state,
                "Invalid hashrate",
                "Enter 1 to 1,000,000,000,000 hashes per second.",
            );
        }
    };
    match crate::stats::Window::load(&state, &HashMap::new()).await {
        Ok(w) => design::network::mining(
            &w,
            rate,
            node(&state, &w.info).await,
            !state.cfg.disable_tools,
        ),
        Err(e) => window_error(&state, e),
    }
}

pub async fn page_mempool(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let sort = q.get("sort").map(|s| s.as_str()).unwrap_or("fee_rate");
    let order = q.get("order").map(|s| s.as_str()).unwrap_or("desc");
    let filter = q.get("q").map(|s| s.as_str()).unwrap_or("");
    let network = current_node(&state).await;
    let Ok(page) = q.get("page").map_or(Ok(0usize), |s| s.parse()) else {
        return bad_page(
            &state,
            "Invalid page",
            "Use a non-negative mempool page number.",
        )
        .into_response();
    };
    if filter.len() > 64 || !filter.bytes().all(|b| b.is_ascii_hexdigit()) {
        return bad_page(&state, "Invalid filter", "Enter a hexadecimal hash prefix.")
            .into_response();
    }
    match chain::mempool_view(&state, sort, order, filter, page, chain::MAX_MEMPOOL_TXS).await {
        Ok(view) => design::mempool_page(
            &view,
            network,
            !state.cfg.disable_tools,
            q.get("live").is_some_and(|v| v == "1"),
        )
        .into_response(),
        Err(RpcError::NotFound) if page > 0 => {
            let mut target = String::from("/mempool");
            let mut separator = '?';
            for (key, value) in [("sort", sort), ("order", order), ("q", filter)] {
                if !value.is_empty() {
                    target.push(separator);
                    separator = '&';
                    target.push_str(key);
                    target.push('=');
                    target.push_str(&crate::format::percent_encode(value));
                }
            }
            if q.get("live").is_some_and(|v| v == "1") {
                target.push(separator);
                target.push_str("live=1");
            }
            Redirect::to(&theme::link(target)).into_response()
        }
        Err(e) => rpc_error_page(&state, &e).into_response(),
    }
}

pub async fn page_altblocks(State(state): State<AppState>) -> Response {
    if state.cfg.public_mode {
        return not_found(State(state)).await.into_response();
    }
    let network = current_node(&state).await;
    let view = chain::altblocks_view(&state).await;
    design::altblocks_page(&view, network, !state.cfg.disable_tools).into_response()
}

pub async fn page_search(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let query = q.get("q").map(|s| s.trim()).unwrap_or("");
    if query.is_empty() {
        return Redirect::to(&theme::link("/")).into_response();
    }
    match chain::search(&state, query).await {
        Ok(Some(result)) => {
            let target = if result.kind == "block" {
                format!("/block/{}", result.id)
            } else {
                format!("/tx/{}", result.id)
            };
            Redirect::to(&theme::link(target)).into_response()
        }
        Ok(None) => {
            let network = current_node(&state).await;
            search_miss_page(&state, query, network, !state.cfg.disable_tools)
                .await
                .into_response()
        }
        Err(e) => rpc_error_page(&state, &e).into_response(),
    }
}

pub async fn private_search(
    State(state): State<AppState>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let query = form.get("q").map_or("", |s| s.trim());
    let tools = !state.cfg.disable_tools;
    let network = current_node(&state).await;
    match chain::search(&state, query).await {
        Ok(Some(result)) if result.kind == "block" => {
            let Ok(reference) = parse_block_ref_input(&result.id) else {
                return bad_page(&state, "Invalid block", "Check the height or hash.")
                    .into_response();
            };
            match chain::block_view(&state, reference).await {
                Ok(view) => design::block_page(&view, network, tools, true),
                Err(e) => rpc_error_page(&state, &e),
            }
        }
        Ok(Some(result)) => render_tx(&state, &result.id, network, false, true).await,
        Ok(None) => search_miss_page(&state, query, network, tools).await,
        Err(e) => rpc_error_page(&state, &e),
    }
    .into_response()
}

pub async fn monero(State(state): State<AppState>) -> design::HtmlPage {
    design::monero_page(current_node(&state).await, !state.cfg.disable_tools)
}

pub async fn instance(State(state): State<AppState>) -> design::HtmlPage {
    let info = state.rpc.get_info().await.ok();
    let separate_rpc = state.cfg.unrestricted.is_some() && state.cfg.restricted.is_some();
    let extra = if !state.cfg.public_mode && separate_rpc {
        state.rpc.get_info_extra().await
    } else {
        None
    };
    let network = info.as_ref().map(|i| {
        let available = if separate_rpc {
            extra.is_some()
        } else {
            !i.restricted
        };
        node_status(&state, i, !state.cfg.public_mode && available)
    });
    design::explore::instance(network, &state.cfg, info.as_deref(), extra.as_deref())
}

pub async fn share(
    State(state): State<AppState>,
    Path((kind, id)): Path<(String, String)>,
    headers: axum::http::HeaderMap,
) -> design::HtmlPage {
    if !matches!(kind.as_str(), "block" | "tx") || !valid_hash(&id) {
        return bad_page(
            &state,
            "Invalid link",
            "Choose a block or transaction hash.",
        );
    }
    let origin = state.cfg.base_url.clone().or_else(|| {
        let host = headers.get(header::HOST)?.to_str().ok()?;
        if host.len() > 255
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b))
        {
            return None;
        }
        let url = format!("http://{host}");
        reqwest::Url::parse(&url).ok().map(|_| url)
    });
    let Some(origin) = origin else {
        return bad_page(&state, "Unknown site address", "Set an explorer base URL.");
    };
    let path = format!("/{kind}/{id}");
    design::explore::share(
        &format!("{origin}{path}"),
        &path,
        current_node(&state).await,
        !state.cfg.disable_tools,
    )
}

pub async fn post_address(
    State(state): State<AppState>,
    payload: Result<Form<HashMap<String, String>>, FormRejection>,
) -> Response {
    let Form(form) = match payload {
        Ok(form) => form,
        Err(rej) => {
            let failure = ToolFailure::on_form(
                form_status(rej.status()),
                "The form could not be read. Check that the field is present and fits within the request size limit.",
            );
            return tool_failure_response(
                &state,
                ToolForm::Address,
                ToolValues::default(),
                failure,
            )
            .await;
        }
    };
    let address = form.get("address").cloned().unwrap_or_default();
    match crypto::parse_address(&address) {
        Ok(addr) => design::explore::address(&addr, current_node(&state).await).into_response(),
        Err(message) => {
            let values = ToolValues {
                address,
                ..Default::default()
            };
            tool_failure_response(
                &state,
                ToolForm::Address,
                values,
                ToolFailure::at_field(ToolField::AddressInput, message),
            )
            .await
        }
    }
}

pub async fn post_image(
    State(state): State<AppState>,
    payload: Result<Form<HashMap<String, String>>, FormRejection>,
) -> Response {
    let Form(form) = match payload {
        Ok(form) => form,
        Err(rej) => {
            let failure = ToolFailure::on_form(
                form_status(rej.status()),
                "The form could not be read. Check that the field is present and fits within the request size limit.",
            );
            return tool_failure_response(
                &state,
                ToolForm::KeyImage,
                ToolValues::default(),
                failure,
            )
            .await;
        }
    };
    let key_image = form.get("key_image").cloned().unwrap_or_default();
    let image = match parse_64_hex_input(&key_image, "key image") {
        Ok(image) => image,
        Err(message) => {
            let values = ToolValues {
                key_image,
                ..Default::default()
            };
            return tool_failure_response(
                &state,
                ToolForm::KeyImage,
                values,
                ToolFailure::at_field(ToolField::KeyImage, message),
            )
            .await;
        }
    };
    match state.rpc.key_image_status(&image).await {
        Ok(status) => {
            design::explore::image(&image, status, current_node(&state).await).into_response()
        }
        Err(e) => {
            let values = ToolValues {
                key_image,
                ..Default::default()
            };
            let failure = rpc_failure(&state, &e);
            tool_failure_response(&state, ToolForm::KeyImage, values, failure).await
        }
    }
}

pub async fn page_tools(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let network = current_node(&state).await;
    let prefill = q
        .get("tx")
        .map(|s| s.trim())
        .filter(|s| valid_hash(s))
        .map(|s| s.to_ascii_lowercase());
    design::tools_page(network, prefill.as_deref()).into_response()
}

pub async fn page_api_docs(State(state): State<AppState>) -> Response {
    design::api_docs_page(
        current_node(&state).await,
        !state.cfg.disable_tools,
        state.cfg.public_mode,
        state.cfg.hide_mempool_times,
    )
    .into_response()
}

pub async fn not_found(State(state): State<AppState>) -> design::HtmlPage {
    let tools = !state.cfg.disable_tools;
    let mut actions = vec![
        home_action(),
        RecoveryAction::link("Open mempool", theme::link("/mempool")),
    ];
    if tools {
        actions.push(RecoveryAction::link(
            "Verification tools",
            theme::link("/tools"),
        ));
    }
    design::recovery_page(Recovery {
        status: StatusCode::NOT_FOUND,
        title: "Page not found",
        message: "There is nothing at this address. Try the search bar, or use one of these links.",
        network: current_node(&state).await,
        tools_enabled: tools,
        search: None,
        actions,
        tips: false,
    })
}

#[derive(Deserialize)]
pub struct DecodeForm {
    #[serde(default)]
    tx_hash: String,
    #[serde(default)]
    address: String,
    #[serde(default)]
    view_key: String,
}

#[derive(Deserialize)]
pub struct ProveForm {
    #[serde(default)]
    tx_hash: String,
    #[serde(default)]
    address: String,
    #[serde(default)]
    tx_key: String,
}

#[derive(Deserialize)]
pub struct RawTxForm {
    #[serde(default)]
    raw_tx: String,
}

enum ToolFailure {
    Field {
        status: StatusCode,
        field: ToolField,
        message: String,
    },
    Form {
        status: StatusCode,
        message: String,
    },
}

impl ToolFailure {
    fn at_field(field: ToolField, message: impl Into<String>) -> Self {
        Self::at_field_with_status(StatusCode::BAD_REQUEST, field, message)
    }

    fn at_field_with_status(
        status: StatusCode,
        field: ToolField,
        message: impl Into<String>,
    ) -> Self {
        Self::Field {
            status,
            field,
            message: message.into(),
        }
    }

    fn on_form(status: StatusCode, message: impl Into<String>) -> Self {
        Self::Form {
            status,
            message: message.into(),
        }
    }
}

fn form_status(status: StatusCode) -> StatusCode {
    if status.is_client_error() {
        status
    } else {
        StatusCode::BAD_REQUEST
    }
}

fn rpc_failure(state: &AppState, error: &RpcError) -> ToolFailure {
    let (status, title, message) = rpc_error_parts(state, error);
    ToolFailure::on_form(status, format!("{title}: {message}"))
}

async fn tool_failure_response(
    state: &AppState,
    form: ToolForm,
    values: ToolValues,
    failure: ToolFailure,
) -> Response {
    let (status, error) = match failure {
        ToolFailure::Field {
            status,
            field,
            message,
        } => (status, ToolError::at_field(form, field, message)),
        ToolFailure::Form { status, message } => (status, ToolError::on_form(form, message)),
    };
    let network = current_node(state).await;
    design::tools_error_page(status, network, &values, &error).into_response()
}

async fn decode_outputs_inner(
    state: &AppState,
    form: &DecodeForm,
    view_key_input: &str,
) -> Result<design::HtmlPage, ToolFailure> {
    let tx_hash = parse_tx_hash_input(&form.tx_hash)
        .map_err(|message| ToolFailure::at_field(ToolField::DecodeTx, message))?;
    let address = crypto::parse_address(&form.address)
        .map_err(|message| ToolFailure::at_field(ToolField::DecodeAddress, message))?;
    let view_key = crypto::parse_private_key(view_key_input)
        .map_err(|message| ToolFailure::at_field(ToolField::DecodeViewKey, message))?;
    let info = state
        .rpc
        .get_info()
        .await
        .map_err(|e| rpc_failure(state, &e))?;
    let expected = chain::daemon_network(&info);
    let network = node(state, &info).await;
    let rpc_tx = state.rpc.get_tx(&tx_hash).await.map_err(|e| match e {
        RpcError::NotFound => ToolFailure::at_field(
            ToolField::DecodeTx,
            "No transaction with this hash was found on this node.",
        ),
        e => rpc_failure(state, &e),
    })?;
    let parsed = crypto::verified_tx(&rpc_tx, &tx_hash).map_err(|message| {
        ToolFailure::on_form(
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Could not verify the node's transaction data: {message}."),
        )
    })?;
    let mut result = crypto::decode_outputs(&parsed, &tx_hash, &address, &view_key.0, expected)
        .map_err(|error| match error {
            crypto::DecodeOutputsError::Address(message) => {
                ToolFailure::at_field(ToolField::DecodeAddress, message)
            }
            crypto::DecodeOutputsError::ViewKey(message) => {
                ToolFailure::at_field(ToolField::DecodeViewKey, message)
            }
            crypto::DecodeOutputsError::Transaction(message) => {
                ToolFailure::on_form(StatusCode::BAD_REQUEST, message)
            }
        })?;
    result.in_pool = rpc_tx.in_pool.unwrap_or(false);
    result.block_height = rpc_tx.block_height;
    result.confirmations = rpc_tx.confirmations;
    result.double_spend_seen = rpc_tx.double_spend_seen.unwrap_or(false);
    Ok(design::decode_result_page(&result, Some(network)))
}

pub async fn post_decode_outputs(
    State(state): State<AppState>,
    payload: Result<Form<DecodeForm>, FormRejection>,
) -> Response {
    let Form(mut form) = match payload {
        Ok(f) => f,
        Err(rej) => {
            let failure = ToolFailure::on_form(
                form_status(rej.status()),
                "The form could not be read. Check that all fields are present and fit within the request size limit.",
            );
            return tool_failure_response(&state, ToolForm::Decode, ToolValues::default(), failure)
                .await;
        }
    };
    let view_key_input = zeroize::Zeroizing::new(std::mem::take(&mut form.view_key));
    match decode_outputs_inner(&state, &form, &view_key_input).await {
        Ok(page) => page.into_response(),
        Err(failure) => {
            let values = ToolValues {
                decode_tx: form.tx_hash.clone(),
                decode_address: form.address.clone(),
                ..Default::default()
            };
            tool_failure_response(&state, ToolForm::Decode, values, failure).await
        }
    }
}

async fn prove_payment_inner(
    state: &AppState,
    form: &ProveForm,
    tx_key_input: &str,
) -> Result<design::HtmlPage, ToolFailure> {
    let tx_hash = parse_tx_hash_input(&form.tx_hash)
        .map_err(|message| ToolFailure::at_field(ToolField::ProveTx, message))?;
    let address = crypto::parse_address(&form.address)
        .map_err(|message| ToolFailure::at_field(ToolField::ProveAddress, message))?;
    crypto::validate_tx_key_format(tx_key_input)
        .map_err(|message| ToolFailure::at_field(ToolField::ProveTxKey, message))?;
    let info = state
        .rpc
        .get_info()
        .await
        .map_err(|e| rpc_failure(state, &e))?;
    let expected = chain::daemon_network(&info);
    let network = node(state, &info).await;
    let rpc_tx = state.rpc.get_tx(&tx_hash).await.map_err(|e| match e {
        RpcError::NotFound => ToolFailure::at_field(
            ToolField::ProveTx,
            "No transaction with this hash was found on this node.",
        ),
        e => rpc_failure(state, &e),
    })?;
    let parsed = crypto::verified_tx(&rpc_tx, &tx_hash).map_err(|message| {
        ToolFailure::on_form(
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Could not verify the node's transaction data: {message}."),
        )
    })?;
    let mut result = crypto::prove_payment(&parsed, &tx_hash, &address, tx_key_input, expected)
        .map_err(|error| match error {
            crypto::ProvePaymentError::Address(message) => {
                ToolFailure::at_field(ToolField::ProveAddress, message)
            }
            crypto::ProvePaymentError::TxKey(message) => {
                ToolFailure::at_field(ToolField::ProveTxKey, message)
            }
            crypto::ProvePaymentError::Transaction(message) => {
                ToolFailure::on_form(StatusCode::BAD_REQUEST, message)
            }
        })?;
    result.in_pool = rpc_tx.in_pool.unwrap_or(false);
    result.block_height = rpc_tx.block_height;
    result.block_timestamp = rpc_tx.block_timestamp;
    result.confirmations = rpc_tx.confirmations;
    result.double_spend_seen = rpc_tx.double_spend_seen.unwrap_or(false);
    Ok(design::prove_result_page(&result, Some(network)))
}

pub async fn post_prove_payment(
    State(state): State<AppState>,
    payload: Result<Form<ProveForm>, FormRejection>,
) -> Response {
    let Form(mut form) = match payload {
        Ok(f) => f,
        Err(rej) => {
            let failure = ToolFailure::on_form(
                form_status(rej.status()),
                "The form could not be read. Check that all fields are present and fit within the request size limit.",
            );
            return tool_failure_response(&state, ToolForm::Prove, ToolValues::default(), failure)
                .await;
        }
    };
    let tx_key_input = zeroize::Zeroizing::new(std::mem::take(&mut form.tx_key));
    match prove_payment_inner(&state, &form, &tx_key_input).await {
        Ok(page) => page.into_response(),
        Err(failure) => {
            let values = ToolValues {
                prove_tx: form.tx_hash.clone(),
                prove_address: form.address.clone(),
                ..Default::default()
            };
            tool_failure_response(&state, ToolForm::Prove, values, failure).await
        }
    }
}

pub async fn post_raw_tx(
    State(state): State<AppState>,
    payload: Result<Form<RawTxForm>, FormRejection>,
) -> Response {
    let Form(mut form) = match payload {
        Ok(f) => f,
        Err(rej) => {
            let status = form_status(rej.status());
            let failure = if status == StatusCode::PAYLOAD_TOO_LARGE {
                ToolFailure::at_field_with_status(
                    status,
                    ToolField::RawTx,
                    "Raw transaction data is too large for this tool.",
                )
            } else {
                ToolFailure::on_form(
                    status,
                    "The form could not be read. Paste the raw transaction hex and try again.",
                )
            };
            return tool_failure_response(&state, ToolForm::Raw, ToolValues::default(), failure)
                .await;
        }
    };
    let raw = std::mem::take(&mut form.raw_tx);
    match crypto::inspect_raw_tx(&raw) {
        Ok(detail) => {
            let mut raw = raw;
            raw.zeroize();
            design::raw_tx_result_page(&detail, current_node(&state).await).into_response()
        }
        Err(message) => {
            let values = ToolValues {
                raw_tx: raw,
                ..Default::default()
            };
            tool_failure_response(
                &state,
                ToolForm::Raw,
                values,
                ToolFailure::at_field(ToolField::RawTx, message),
            )
            .await
        }
    }
}
