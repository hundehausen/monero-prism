use crate::chain;
use crate::config::VERSION;
use crate::format::{difficulty_value, format_hashrate, format_xmr, valid_hash};
use crate::rpc::{BlockRef, RpcError};
use crate::state::AppState;
use crate::stats::{Window, WindowError};
use crate::views::VersionView;
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use std::collections::HashMap;
mod spec;

impl From<WindowError> for ApiError {
    fn from(error: WindowError) -> Self {
        match error {
            WindowError::Invalid(msg) => Self::bad(msg),
            WindowError::Rpc(e) => Self::from_rpc(&e),
        }
    }
}

pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn bad(message: impl Into<String>) -> ApiError {
        ApiError {
            status: StatusCode::BAD_REQUEST,
            code: "bad_request",
            message: message.into(),
        }
    }
    pub fn not_found(message: impl Into<String>) -> ApiError {
        ApiError {
            status: StatusCode::NOT_FOUND,
            code: "not_found",
            message: message.into(),
        }
    }
    pub fn unsupported(message: impl Into<String>) -> ApiError {
        ApiError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code: "service_unavailable",
            message: message.into(),
        }
    }
    pub fn from_rpc(e: &RpcError) -> ApiError {
        match e {
            RpcError::Busy => ApiError::unsupported("the daemon is busy; try again shortly"),
            RpcError::NotFound => ApiError::not_found("not found on this node"),
            RpcError::Unsupported => ApiError::unsupported(
                "this endpoint is not supported by the connected RPC endpoint",
            ),
            RpcError::Http(401) => ApiError {
                status: StatusCode::BAD_GATEWAY,
                code: "daemon_auth_failed",
                message: "Monero daemon authentication failed".into(),
            },
            RpcError::Unreachable
            | RpcError::Timeout
            | RpcError::Http(_)
            | RpcError::ResponseTooLarge => ApiError {
                status: StatusCode::BAD_GATEWAY,
                code: "bad_gateway",
                message: "the Monero daemon could not be reached or returned unusable data".into(),
            },
            RpcError::Daemon { .. } | RpcError::InvalidData => ApiError {
                status: StatusCode::BAD_GATEWAY,
                code: "bad_gateway",
                message: "the Monero daemon returned an error".into(),
            },
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = json!({ "error": { "code": self.code, "message": self.message } });
        let mut resp = (self.status, Json(body)).into_response();
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        resp
    }
}

pub type ApiResult = Result<Response, ApiError>;

fn json_ok(value: Value) -> Response {
    let mut resp = (StatusCode::OK, Json(value)).into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

fn parse_u64(q: &HashMap<String, String>, key: &str) -> Result<Option<u64>, ApiError> {
    match q.get(key) {
        None => Ok(None),
        Some(v) => v
            .parse::<u64>()
            .map(Some)
            .map_err(|_| ApiError::bad(format!("{key} must be a non-negative integer"))),
    }
}

fn parse_limit(q: &HashMap<String, String>, default: u64, max: u64) -> Result<u64, ApiError> {
    match parse_u64(q, "limit")? {
        None => Ok(default),
        Some(0) => Err(ApiError::bad("limit must be at least 1")),
        Some(v) if v > max => Err(ApiError::bad(format!("limit must be at most {max}"))),
        Some(v) => Ok(v),
    }
}

pub async fn networkinfo(State(state): State<AppState>) -> ApiResult {
    let net = chain::network_view(&state)
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    Ok(json_ok(
        serde_json::to_value(net).unwrap_or_else(|_| json!({})),
    ))
}

pub async fn height(State(state): State<AppState>) -> ApiResult {
    let info = state
        .rpc
        .get_info()
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    Ok(json_ok(
        json!({"height":chain::top_height(&info),"hash":info.top_block_hash,"network":chain::network_name(&info)}),
    ))
}

pub async fn tx_status(State(state): State<AppState>, Path(hash): Path<String>) -> ApiResult {
    let hash = validate_tx_hash(&hash)?;
    let tx = state
        .rpc
        .get_tx(&hash)
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    let pool = tx.in_pool == Some(true);
    let height = tx.block_height.filter(|_| !pool);
    let confirmations = match (pool, tx.confirmations, height) {
        (true, _, _) => Some(0),
        (_, None, Some(h)) => state
            .rpc
            .get_info()
            .await
            .ok()
            .and_then(|i| i.height.checked_sub(h)),
        (_, count, _) => count,
    };
    Ok(json_ok(
        json!({"hash":hash,"in_pool":tx.in_pool,"block_height":height,"confirmations":confirmations,"double_spend_seen":tx.double_spend_seen}),
    ))
}

pub async fn rings(State(state): State<AppState>, Path(hash): Path<String>) -> ApiResult {
    let hash = validate_tx_hash(&hash)?;
    let tx = chain::tx_detail(&state, &hash)
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    let mined = tx.block_height.filter(|_| !tx.in_pool);
    let inputs: Vec<_> = tx.inputs.iter().enumerate().filter(|(_,i)| !i.coinbase).map(|(index,i)| {
        let ages: Vec<_> = i.ring_members.iter().map(|m| mined.and_then(|h|h.checked_sub(m.height?))).collect();
        json!({"input":index,"indices":i.ring_indices,"members":i.ring_members,"age_blocks_at_inclusion":ages})
    }).collect();
    Ok(json_ok(
        json!({"hash":hash,"block_height":mined,"available":tx.ring_lookup_available,"note":tx.ring_lookup_note,"inputs":inputs}),
    ))
}

pub async fn stats(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let w = Window::load(&state, &q).await?;
    Ok(json_ok(json!(w.summary())))
}

pub async fn charts(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let w = Window::load(&state, &q).await?;
    let points: Vec<_> = w.headers.iter().enumerate().map(|(i,h)| {
        let difficulty = difficulty_value(&h.wide_difficulty,h.difficulty);
        let target = match (h.major_version,w.info.target) { (1,_)=>60, (_,0)=>120, (_,s)=>s };
        let delta = i.checked_sub(1).map(|j| w.headers[j].timestamp)
            .filter(|&t| t > 0).and_then(|t|h.timestamp.checked_sub(t));
        json!({"height":h.height,"timestamp":h.timestamp,"interval_seconds":delta,"difficulty":difficulty.to_string(),
            "target_seconds":target,"hashrate_hps":(difficulty/u128::from(target)).to_string(),
            "transactions":h.num_txes,"size":h.block_size,"weight":h.block_weight,"reward_xmr":format_xmr(h.reward.into())})
    }).collect();
    Ok(json_ok(json!({"summary":w.summary(),"points":points})))
}

pub async fn csv(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    use std::fmt::Write;
    let w = Window::load(&state, &q).await?;
    let mut data = String::from(
        "height,timestamp,difficulty,transactions,block_size,block_weight,reward_xmr\r\n",
    );
    for h in w.headers.iter() {
        write!(
            data,
            "{},{},{},{},{},{},{}\r\n",
            h.height,
            h.timestamp,
            difficulty_value(&h.wide_difficulty, h.difficulty),
            h.num_txes,
            h.block_size,
            h.block_weight,
            format_xmr(h.reward.into())
        )
        .unwrap();
    }
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"blocks.csv\"",
            ),
        ],
        data,
    )
        .into_response())
}

pub async fn emission(State(state): State<AppState>) -> ApiResult {
    let info = state
        .rpc
        .get_info()
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    Ok(json_ok(json!(crate::stats::emission(&state, &info).await)))
}

pub async fn capabilities(State(state): State<AppState>) -> ApiResult {
    Ok(json_ok(
        json!({"api":"v1","version":VERSION,"tools":!state.cfg.disable_tools,
        "mempool_times":!state.cfg.hide_mempool_times,"mempool_page_size":chain::MAX_MEMPOOL_TXS,
        "chart_windows":crate::stats::RANGES,"private_search":true,"csv":true}),
    ))
}

pub async fn fees(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let weight = crate::fees::weight(q.get("weight")).map_err(ApiError::bad)?;
    let fee = state
        .rpc
        .get_fee_estimate()
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    let tiers:Vec<_> = crate::fees::quotes(&fee,weight).into_iter().map(|(name,rate,total)| {
        json!({"priority":name,"rate_atomic":rate.to_string(),"fee_atomic":total.to_string(),"fee_xmr":format_xmr(total)})
    }).collect();
    Ok(json_ok(
        json!({"weight":weight,"quantization_mask":fee.quantization_mask.to_string(),"tiers":tiers}),
    ))
}

pub async fn openapi(State(state): State<AppState>) -> ApiResult {
    Ok(json_ok(spec::document(state.cfg.hide_mempool_times)))
}

pub async fn feeestimate(State(state): State<AppState>) -> ApiResult {
    let fee = state
        .rpc
        .get_fee_estimate()
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    let tiers: Vec<Value> = fee
        .fees
        .iter()
        .map(|f| {
            json!({
                "per_byte_atomic": f.to_string(),
                "xmr_per_kb": format_xmr((*f as u128) * 1000),
            })
        })
        .collect();
    Ok(json_ok(json!({
        "base_per_byte_atomic": fee.fee.to_string(),
        "base_xmr_per_kb": format_xmr((fee.fee as u128) * 1000),
        "fees": tiers,
        "quantization_mask": fee.quantization_mask.to_string(),
    })))
}

pub async fn blocks(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let page = parse_u64(&q, "page")?.unwrap_or(0);
    let limit = parse_limit(&q, 25, 50)?;
    let info = state
        .rpc
        .get_info()
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    let height = chain::top_height(&info);
    let offset = page.saturating_mul(limit);
    if offset > height {
        return Err(ApiError::not_found("no blocks at this page"));
    }
    let end = height.saturating_sub(offset);
    let start = end.saturating_sub(limit - 1);
    let headers = state
        .rpc
        .get_headers_range(start, end)
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    let now = crate::format::now_unix();
    let mut views: Vec<_> = headers.iter().map(|h| chain::header_view(h, now)).collect();
    views.reverse();
    Ok(json_ok(json!({
        "network": chain::network_name(&info),
        "height": height,
        "page": page,
        "limit": limit,
        "blocks": views,
    })))
}

pub async fn blocks_range(
    State(state): State<AppState>,
    Path((start_s, end_s)): Path<(String, String)>,
) -> ApiResult {
    let start = start_s
        .parse::<u64>()
        .map_err(|_| ApiError::bad("start must be a non-negative integer"))?;
    let end = end_s
        .parse::<u64>()
        .map_err(|_| ApiError::bad("end must be a non-negative integer"))?;
    if start > end {
        return Err(ApiError::bad("start must not be greater than end"));
    }
    if end.saturating_sub(start) >= 100 {
        return Err(ApiError::bad("block range is limited to 100 blocks"));
    }
    let info = state
        .rpc
        .get_info()
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    if start > chain::top_height(&info) {
        return Err(ApiError::not_found("start height is above the chain tip"));
    }
    if end > chain::top_height(&info) {
        return Err(ApiError::bad("end height is above the chain tip"));
    }
    let headers = state
        .rpc
        .get_headers_range(start, end)
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    let now = crate::format::now_unix();
    let views: Vec<_> = headers.iter().map(|h| chain::header_view(h, now)).collect();
    Ok(json_ok(json!({
        "network": chain::network_name(&info),
        "start": start,
        "end": end,
        "blocks": views,
    })))
}

fn parse_block_ref(id: &str) -> Result<BlockRef, ApiError> {
    let t = id.trim();
    if !valid_hash(t) && !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
        let h = t
            .parse::<u64>()
            .map_err(|_| ApiError::bad("invalid block height"))?;
        return Ok(BlockRef::Height(h));
    }
    if valid_hash(t) {
        return Ok(BlockRef::Hash(t.to_ascii_lowercase()));
    }
    Err(ApiError::bad(
        "block id must be a decimal height or a 64-character hex hash",
    ))
}

pub async fn block(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult {
    let block_ref = parse_block_ref(&id)?;
    let view = chain::block_view(&state, block_ref)
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    Ok(json_ok(
        serde_json::to_value(view).unwrap_or_else(|_| json!({})),
    ))
}

fn validate_tx_hash(hash: &str) -> Result<String, ApiError> {
    let t = hash.trim();
    if !valid_hash(t) {
        return Err(ApiError::bad("transaction hash must be 64 hex characters"));
    }
    Ok(t.to_ascii_lowercase())
}

pub async fn tx(State(state): State<AppState>, Path(hash): Path<String>) -> ApiResult {
    let h = validate_tx_hash(&hash)?;
    let detail = chain::tx_detail(&state, &h)
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    Ok(json_ok(
        serde_json::to_value(detail).unwrap_or_else(|_| json!({})),
    ))
}

pub async fn transactions(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let page = parse_u64(&q, "page")?.unwrap_or(0);
    let limit = parse_limit(&q, 25, 50)? as usize;
    let height = parse_u64(&q, "height")?;
    if height.is_some() && q.contains_key("page") {
        return Err(ApiError::bad("specify height or page, not both"));
    }
    let offset = usize::try_from(parse_u64(&q, "offset")?.unwrap_or(0))
        .map_err(|_| ApiError::bad("invalid offset"))?;
    let info = state
        .rpc
        .get_info()
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    let top = chain::top_height(&info);
    if page > top || height.is_some_and(|h| h > top) {
        return Err(ApiError::not_found("no block at this page"));
    }
    let target_height = height.unwrap_or(top - page);
    let block_view = chain::block_view(&state, BlockRef::Height(target_height))
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    let total = block_view.txs.len();
    let txs: Vec<_> = block_view
        .txs
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect();
    let next = offset.saturating_add(txs.len());
    Ok(json_ok(json!({
        "network": chain::network_name(&info),
        "block_height": target_height,
        "block_hash": block_view.header.hash,
        "offset": offset,
        "total": total,
        "next_offset": (next < total).then_some(next),
        "page": top - target_height,
        "limit": limit,
        "txs": txs,
    })))
}

pub async fn mempool(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let limit = parse_limit(&q, 250, 250)? as usize;
    let sort = q.get("sort").map(|s| s.as_str()).unwrap_or("fee_rate");
    let order = q.get("order").map(|s| s.as_str()).unwrap_or("desc");
    let filter = q.get("q").map(|s| s.as_str()).unwrap_or("");
    let hide_times = state.cfg.hide_mempool_times;
    if hide_times && sort == "time" {
        return Err(ApiError::bad(
            "time sorting is unavailable on this instance",
        ));
    }
    if !matches!(sort, "fee_rate" | "fee" | "size" | "time")
        || !matches!(order, "asc" | "desc")
        || filter.len() > 64
        || !filter.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(ApiError::bad(
            "invalid sort, order or hexadecimal hash prefix",
        ));
    }
    let page = usize::try_from(parse_u64(&q, "page")?.unwrap_or_default())
        .map_err(|_| ApiError::bad("invalid page"))?;
    let view = chain::mempool_view(&state, sort, order, filter, page)
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    let txs: Vec<Value> = view
        .txs
        .into_iter()
        .take(limit)
        .map(|tx| {
            let mut value = serde_json::to_value(tx).unwrap_or_else(|_| json!({}));
            if hide_times && let Some(object) = value.as_object_mut() {
                object.remove("received_timestamp");
                object.remove("age_seconds");
                object.remove("age_display");
            }
            value
        })
        .collect();
    let mut stats = serde_json::to_value(&view.stats).unwrap_or_else(|_| json!({}));
    if hide_times && let Some(object) = stats.as_object_mut() {
        object.remove("oldest");
    }
    Ok(json_ok(json!({
        "stats": stats,
        "page": page,
        "pages": view.loaded_hashes.div_ceil(chain::MAX_MEMPOOL_TXS),
        "total_hashes": view.total_hashes,
        "matched_hashes": view.matched_hashes,
        "loaded_hashes": view.loaded_hashes,
        "fetched_txs": view.fetched_txs,
        "returned_txs": txs.len(),
        "truncated": view.truncated,
        "sort": view.sort,
        "order": view.order,
        "filter": view.filter,
        "received_time_available": view.received_time_available,
        "warning": view.warning,
        "txs": txs,
    })))
}

pub async fn rawblock(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult {
    let block_ref = parse_block_ref(&id)?;
    let block = state
        .rpc
        .get_block(block_ref)
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    if block.blob.trim().is_empty() {
        return Err(ApiError::unsupported(
            "raw block data is not available on this node",
        ));
    }
    Ok(json_ok(json!({
        "height": block.block_header.height,
        "hash": block.block_header.hash.to_ascii_lowercase(),
        "raw": block.blob,
    })))
}

pub async fn rawtransaction(State(state): State<AppState>, Path(hash): Path<String>) -> ApiResult {
    let h = validate_tx_hash(&hash)?;
    let tx = state
        .rpc
        .get_tx(&h)
        .await
        .map_err(|e| ApiError::from_rpc(&e))?;
    let Some(raw) = crate::crypto::raw_tx_hex(&tx) else {
        return Err(ApiError::unsupported(
            "raw transaction data is not available on this node (it may be pruned)",
        ));
    };
    Ok(json_ok(json!({
        "tx_hash": tx.tx_hash.to_ascii_lowercase(),
        "in_pool": tx.in_pool.unwrap_or(false),
        "block_height": tx.block_height,
        "confirmations": tx.confirmations,
        "raw": raw,
    })))
}

pub async fn search(State(state): State<AppState>, Path(query): Path<String>) -> ApiResult {
    match chain::search(&state, &query)
        .await
        .map_err(|e| ApiError::from_rpc(&e))?
    {
        Some(result) => Ok(json_ok(
            serde_json::to_value(result).unwrap_or_else(|_| json!({})),
        )),
        None => Err(ApiError::not_found(
            "no matching UTC date, block height, block hash, or transaction hash",
        )),
    }
}

pub async fn version() -> ApiResult {
    Ok(json_ok(
        serde_json::to_value(VersionView {
            explorer: VERSION.to_string(),
            api: "v1".to_string(),
        })
        .unwrap_or_else(|_| json!({})),
    ))
}

pub async fn health(State(state): State<AppState>) -> ApiResult {
    let info = tokio::time::timeout(std::time::Duration::from_secs(2), state.rpc.get_info())
        .await
        .ok()
        .and_then(Result::ok);
    let (daemon_ok, height, network, restricted, network_difficulty) = match info {
        Some(i) => {
            let net = chain::network_name(&i);
            let diff = difficulty_value(&i.wide_difficulty, i.difficulty);
            let target = if i.target > 0 { i.target } else { 120 };
            (
                true,
                Some(chain::top_height(&i)),
                Some(net),
                Some(i.restricted),
                Some(format_hashrate(diff / target as u128)),
            )
        }
        None => (false, None, None, None, None),
    };
    if state.cfg.public_mode {
        let mut response = json_ok(json!({
            "status": if daemon_ok { "ok" } else { "unavailable" },
            "version": VERSION,
            "daemon_ok": daemon_ok,
            "network": network,
            "height": height,
            "hashrate": network_difficulty,
        }));
        if !daemon_ok {
            *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
        }
        return Ok(response);
    }
    let extra = restricted == Some(false) || (daemon_ok && state.rpc.probe_extra().await);
    let mut response = json_ok(json!({
        "status": if daemon_ok { "ok" } else { "unavailable" },
        "version": VERSION,
        "daemon_ok": daemon_ok,
        "network": network,
        "height": height,
        "restricted": restricted,
        "unrestricted_available": extra,
        "hashrate": network_difficulty,
        "cache": state.cache.stats(),
        "tools_enabled": !state.cfg.disable_tools,
    }));
    if !daemon_ok {
        *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
    }
    Ok(response)
}
