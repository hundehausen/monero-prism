use crate::chain;
use crate::crypto;
use crate::design;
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

fn rpc_error_page(state: &AppState, e: &RpcError) -> design::HtmlPage {
    let tools = !state.cfg.disable_tools;
    match e {
        RpcError::Busy => design::error_page(
            StatusCode::SERVICE_UNAVAILABLE,
            "Daemon busy",
            "Try again shortly.",
            None,
            tools,
        ),
        RpcError::NotFound => design::error_page(
            StatusCode::NOT_FOUND,
            "Not found",
            "That block or transaction was not found on this node.",
            None,
            tools,
        ),
        RpcError::Unsupported => design::error_page(
            StatusCode::SERVICE_UNAVAILABLE,
            "Not available on this daemon",
            if state.cfg.public_mode {
                "This feature is not available on this instance."
            } else {
                "This page needs an RPC method that the connected daemon does not expose. If this node only exposes restricted RPC, configure MONEROD_UNRESTRICTED_URL to enable it."
            },
            None,
            tools,
        ),
        RpcError::Unreachable
        | RpcError::Timeout
        | RpcError::Http(_)
        | RpcError::ResponseTooLarge => design::error_page(
            StatusCode::BAD_GATEWAY,
            "Daemon unavailable",
            "The Monero daemon could not be reached or returned unusable data. Try again in a moment.",
            None,
            tools,
        ),
        _ => design::error_page(
            StatusCode::BAD_GATEWAY,
            "Daemon error",
            "The Monero daemon returned an error while answering this request.",
            None,
            tools,
        ),
    }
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

async fn node(state: &AppState, info: &crate::rpc::GetInfo) -> design::Node {
    let synced = info.synchronized && !info.busy_syncing;
    let public_mode = state.cfg.public_mode;
    design::Node {
        name: chain::network_name(info),
        restricted: info.restricted,
        extra: if public_mode {
            false
        } else {
            state.rpc.probe_extra().await
        },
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

fn parse_tx_hash_input(hash: &str) -> Result<String, String> {
    let t = hash.trim();
    if valid_hash(t) {
        Ok(t.to_ascii_lowercase())
    } else {
        Err("transaction hash must be 64 hexadecimal characters".into())
    }
}

pub async fn page_block(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let block_ref = match parse_block_ref_input(&id) {
        Ok(b) => b,
        Err(msg) => return bad_page(&state, "Invalid block", &msg).into_response(),
    };
    let info = match state.rpc.get_info().await {
        Ok(i) => i,
        Err(e) => return rpc_error_page(&state, &e).into_response(),
    };
    let network = node(&state, &info).await;
    let view = match chain::block_view(&state, block_ref).await {
        Ok(v) => v,
        Err(e) => {
            let mut page = rpc_error_page(&state, &e);
            if matches!(e, RpcError::NotFound) {
                page = design::error_page(
                    StatusCode::NOT_FOUND,
                    "Block not found",
                    "No block with that height or hash exists on this node.",
                    Some(network),
                    !state.cfg.disable_tools,
                );
            }
            return page.into_response();
        }
    };
    design::block_page(&view, Some(network), !state.cfg.disable_tools).into_response()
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

pub async fn page_tx(State(state): State<AppState>, Path(hash): Path<String>) -> Response {
    let h = match parse_tx_hash_input(&hash) {
        Ok(h) => h,
        Err(msg) => return bad_page(&state, "Invalid transaction", &msg).into_response(),
    };
    let network = current_node(&state).await;
    match chain::tx_detail(&state, &h).await {
        Ok(detail) => design::tx_page(&detail, network, !state.cfg.disable_tools).into_response(),
        Err(e) => {
            if matches!(e, RpcError::NotFound) {
                design::error_page(
                    StatusCode::NOT_FOUND,
                    "Transaction not found",
                    "No transaction with that hash was found in the chain or mempool on this node.",
                    network,
                    !state.cfg.disable_tools,
                )
                .into_response()
            } else {
                rpc_error_page(&state, &e).into_response()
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

pub async fn page_charts(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> design::HtmlPage {
    let range = match q.get("blocks") {
        None => 100,
        Some(value) => match value.parse::<u64>() {
            Ok(n) if design::charts::RANGES.contains(&n) => n,
            _ => return bad_page(&state, "Invalid range", "Choose 25, 100 or 720 blocks."),
        },
    };
    let info = match state.rpc.get_info().await {
        Ok(info) => info,
        Err(e) => return rpc_error_page(&state, &e),
    };
    let start = info.height.saturating_sub(range);
    let headers = if info.height == 0 {
        Default::default()
    } else {
        match state.rpc.get_headers_range(start, info.height - 1).await {
            Ok(headers)
                if headers.len() as u64 == info.height - start
                    && headers
                        .iter()
                        .zip(start..)
                        .all(|(h, height)| h.height == height) =>
            {
                headers
            }
            Ok(_) => {
                return design::error_page(
                    StatusCode::BAD_GATEWAY,
                    "Incomplete block history",
                    "The node returned an incomplete or unordered block range. Try refreshing the charts.",
                    None,
                    !state.cfg.disable_tools,
                );
            }
            Err(e) => return rpc_error_page(&state, &e),
        }
    };
    design::charts::page(
        &headers,
        range,
        if info.target == 0 { 120 } else { info.target },
        node(&state, &info).await,
        !state.cfg.disable_tools,
    )
}

pub async fn page_mempool(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let sort = q.get("sort").map(|s| s.as_str()).unwrap_or("fee_rate");
    let order = q.get("order").map(|s| s.as_str()).unwrap_or("desc");
    let filter = q.get("q").map(|s| s.as_str()).unwrap_or("");
    let network = current_node(&state).await;
    match chain::mempool_view(&state, sort, order, filter).await {
        Ok(view) => design::mempool_page(
            &view,
            network,
            !state.cfg.disable_tools,
            q.get("live").is_some_and(|v| v == "1"),
        )
        .into_response(),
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
        return Redirect::to("/").into_response();
    }
    match chain::search(&state, query).await {
        Ok(Some(result)) => {
            let target = if result.kind == "block" {
                format!("/block/{}", result.id)
            } else {
                format!("/tx/{}", result.id)
            };
            Redirect::to(&target).into_response()
        }
        Ok(None) => design::error_page(
            StatusCode::NOT_FOUND,
            "Nothing found",
            "No block or transaction matches that query. Search accepts a block height, a 64-character block hash, or a 64-character transaction hash.",
            None,
            !state.cfg.disable_tools,
        )
        .into_response(),
        Err(e) => rpc_error_page(&state, &e).into_response(),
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
    design::error_page(
        StatusCode::NOT_FOUND,
        "Page not found",
        "There is nothing at this address.",
        None,
        !state.cfg.disable_tools,
    )
}

#[derive(Deserialize)]
pub struct DecodeForm {
    tx_hash: String,
    address: String,
    view_key: String,
}

#[derive(Deserialize)]
pub struct ProveForm {
    tx_hash: String,
    address: String,
    tx_key: String,
}

#[derive(Deserialize)]
pub struct RawTxForm {
    raw_tx: String,
}

fn form_rejection_page(state: &AppState, status: StatusCode, message: &str) -> design::HtmlPage {
    design::error_page(
        if status.is_client_error() {
            status
        } else {
            StatusCode::BAD_REQUEST
        },
        "Could not read form",
        message,
        None,
        !state.cfg.disable_tools,
    )
}

async fn decode_outputs_inner(
    state: &AppState,
    form: &DecodeForm,
    view_key_input: &str,
) -> Result<design::HtmlPage, design::HtmlPage> {
    let tx_hash = parse_tx_hash_input(&form.tx_hash)
        .map_err(|m| bad_page(state, "Could not decode outputs", &m))?;
    let address = crypto::parse_address(&form.address)
        .map_err(|m| bad_page(state, "Could not decode outputs", &m))?;
    let view_key = crypto::parse_private_key(view_key_input)
        .map_err(|m| bad_page(state, "Could not decode outputs", &m))?;
    let info = state
        .rpc
        .get_info()
        .await
        .map_err(|e| rpc_error_page(state, &e))?;
    let expected = chain::daemon_network(&info);
    let network = node(state, &info).await;
    let rpc_tx = state
        .rpc
        .get_tx(&tx_hash)
        .await
        .map_err(|e| rpc_error_page(state, &e))?;
    let parsed = crypto::parse_tx_rpc(&rpc_tx).map_err(|m| {
        design::error_page(
            StatusCode::SERVICE_UNAVAILABLE,
            "Could not decode outputs",
            &m,
            Some(network.clone()),
            !state.cfg.disable_tools,
        )
    })?;
    let mut result = crypto::decode_outputs(&parsed, &tx_hash, &address, &view_key.0, expected)
        .map_err(|m| bad_page(state, "Could not decode outputs", &m))?;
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
            let status = rej.status();
            return form_rejection_page(
                &state,
                status,
                "The form could not be read. Check that all fields are present and fit within the request size limit.",
            )
            .into_response();
        }
    };
    let view_key_input = zeroize::Zeroizing::new(std::mem::take(&mut form.view_key));
    let outcome = decode_outputs_inner(&state, &form, &view_key_input).await;
    match outcome {
        Ok(page) => page.into_response(),
        Err(page) => page.into_response(),
    }
}

async fn prove_payment_inner(
    state: &AppState,
    form: &ProveForm,
    tx_key_input: &str,
) -> Result<design::HtmlPage, design::HtmlPage> {
    let tx_hash = parse_tx_hash_input(&form.tx_hash)
        .map_err(|m| bad_page(state, "Could not check payment", &m))?;
    let address = crypto::parse_address(&form.address)
        .map_err(|m| bad_page(state, "Could not check payment", &m))?;
    let info = state
        .rpc
        .get_info()
        .await
        .map_err(|e| rpc_error_page(state, &e))?;
    let expected = chain::daemon_network(&info);
    let network = node(state, &info).await;
    let rpc_tx = state
        .rpc
        .get_tx(&tx_hash)
        .await
        .map_err(|e| rpc_error_page(state, &e))?;
    let parsed = crypto::parse_tx_rpc(&rpc_tx).map_err(|m| {
        design::error_page(
            StatusCode::SERVICE_UNAVAILABLE,
            "Could not check payment",
            &m,
            Some(network.clone()),
            !state.cfg.disable_tools,
        )
    })?;
    let mut result = crypto::prove_payment(&parsed, &tx_hash, &address, tx_key_input, expected)
        .map_err(|m| bad_page(state, "Could not check payment", &m))?;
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
            let status = rej.status();
            return form_rejection_page(
                &state,
                status,
                "The form could not be read. Check that all fields are present and fit within the request size limit.",
            )
            .into_response();
        }
    };
    let tx_key_input = zeroize::Zeroizing::new(std::mem::take(&mut form.tx_key));
    let outcome = prove_payment_inner(&state, &form, &tx_key_input).await;
    match outcome {
        Ok(page) => page.into_response(),
        Err(page) => page.into_response(),
    }
}

pub async fn post_raw_tx(
    State(state): State<AppState>,
    payload: Result<Form<RawTxForm>, FormRejection>,
) -> Response {
    let Form(mut form) = match payload {
        Ok(f) => f,
        Err(rej) => {
            let status = rej.status();
            let msg = if status == StatusCode::PAYLOAD_TOO_LARGE {
                "Raw transaction data is too large for this tool."
            } else {
                "The form could not be read. Paste the raw transaction hex and try again."
            };
            return form_rejection_page(&state, status, msg).into_response();
        }
    };
    let raw = std::mem::take(&mut form.raw_tx);
    let outcome = crypto::inspect_raw_tx(&raw);
    let mut raw = raw;
    raw.zeroize();
    match outcome {
        Ok(detail) => {
            design::raw_tx_result_page(&detail, current_node(&state).await).into_response()
        }
        Err(m) => bad_page(&state, "Could not inspect transaction", &m).into_response(),
    }
}
