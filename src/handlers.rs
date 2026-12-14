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
            "This page needs an RPC method that the connected daemon does not expose. If this node only exposes restricted RPC, configure MONEROD_UNRESTRICTED_URL to enable it.",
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

fn network_name_opt(state: &AppState) -> Option<String> {
    state
        .cache
        .get::<crate::rpc::GetInfo>("info")
        .map(|info| chain::network_name(&info))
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

async fn home_impl(state: AppState, page: u64) -> Response {
    let (net_res, blocks_res) = tokio::join!(
        chain::network_view(&state),
        chain::blocks_page(&state, page)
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
                Some(&net.network),
                !state.cfg.disable_tools,
            )
            .into_response();
        }
        Err(e) => return rpc_error_page(&state, &e).into_response(),
    };
    design::home_page(
        &net,
        &blocks,
        page,
        prev_page,
        next_page,
        !state.cfg.disable_tools,
    )
    .into_response()
}

pub async fn page_home(State(state): State<AppState>) -> Response {
    home_impl(state, 0).await
}

pub async fn page_home_number(State(state): State<AppState>, Path(page): Path<String>) -> Response {
    match page.parse::<u64>() {
        Ok(p) if p < 10_000_000 => home_impl(state, p).await,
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
    let network = chain::network_name(&info);
    let view = match chain::block_view(&state, block_ref).await {
        Ok(v) => v,
        Err(e) => {
            let mut page = rpc_error_page(&state, &e);
            if matches!(e, RpcError::NotFound) {
                page = design::error_page(
                    StatusCode::NOT_FOUND,
                    "Block not found",
                    "No block with that height or hash exists on this node.",
                    Some(&network),
                    !state.cfg.disable_tools,
                );
            }
            return page.into_response();
        }
    };
    design::block_page(&view, Some(&network), !state.cfg.disable_tools).into_response()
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
    let info = state.rpc.get_info().await.ok();
    let network = info.as_ref().map(|i| chain::network_name(i));
    match chain::tx_detail(&state, &h).await {
        Ok(detail) => {
            design::tx_page(&detail, network.as_deref(), !state.cfg.disable_tools).into_response()
        }
        Err(e) => {
            if matches!(e, RpcError::NotFound) {
                design::error_page(
                    StatusCode::NOT_FOUND,
                    "Transaction not found",
                    "No transaction with that hash was found in the chain or mempool on this node.",
                    network.as_deref(),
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

pub async fn page_mempool(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let sort = q.get("sort").map(|s| s.as_str()).unwrap_or("fee_rate");
    let order = q.get("order").map(|s| s.as_str()).unwrap_or("desc");
    let filter = q.get("q").map(|s| s.as_str()).unwrap_or("");
    let info = state.rpc.get_info().await.ok();
    let network = info.as_ref().map(|i| chain::network_name(i));
    match chain::mempool_view(&state, sort, order, filter).await {
        Ok(view) => design::mempool_page(&view, network.as_deref(), !state.cfg.disable_tools)
            .into_response(),
        Err(e) => rpc_error_page(&state, &e).into_response(),
    }
}

pub async fn page_altblocks(State(state): State<AppState>) -> Response {
    let info = state.rpc.get_info().await.ok();
    let network = info.as_ref().map(|i| chain::network_name(i));
    let view = chain::altblocks_view(&state).await;
    design::altblocks_page(&view, network.as_deref(), !state.cfg.disable_tools).into_response()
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
    let info = state.rpc.get_info().await.ok();
    let network = info.as_ref().map(|i| chain::network_name(i));
    let prefill = q
        .get("tx")
        .map(|s| s.trim())
        .filter(|s| valid_hash(s))
        .map(|s| s.to_ascii_lowercase());
    design::tools_page(network.as_deref(), prefill.as_deref()).into_response()
}

pub async fn page_api_docs(State(state): State<AppState>) -> Response {
    let info = state.rpc.get_info().await.ok();
    let network = info.as_ref().map(|i| chain::network_name(i));
    let restricted = info.as_ref().map(|i| i.restricted);
    let extra = state.rpc.probe_extra().await;
    design::api_docs_page(
        network.as_deref(),
        restricted,
        extra,
        !state.cfg.disable_tools,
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
        network_name_opt(state).as_deref(),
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
    let network = chain::network_name(&info);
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
            Some(&network),
            !state.cfg.disable_tools,
        )
    })?;
    let mut result = crypto::decode_outputs(&parsed, &tx_hash, &address, &view_key.0, expected)
        .map_err(|m| bad_page(state, "Could not decode outputs", &m))?;
    result.in_pool = rpc_tx.in_pool.unwrap_or(false);
    result.block_height = rpc_tx.block_height;
    result.confirmations = rpc_tx.confirmations;
    result.double_spend_seen = rpc_tx.double_spend_seen.unwrap_or(false);
    Ok(design::decode_result_page(&result, Some(&network)))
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
    let network = chain::network_name(&info);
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
            Some(&network),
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
    Ok(design::prove_result_page(&result, Some(&network)))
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
            let info = state.rpc.get_info().await.ok();
            let network = info.as_ref().map(|i| chain::network_name(i));
            design::raw_tx_result_page(&detail, network.as_deref()).into_response()
        }
        Err(m) => bad_page(&state, "Could not inspect transaction", &m).into_response(),
    }
}
