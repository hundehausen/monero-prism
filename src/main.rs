#![forbid(unsafe_code)]

mod api;
mod cache;
mod chain;
mod config;
mod crypto;
mod design;
mod fees;
mod format;
mod handlers;
mod rpc;
mod state;
mod stats;
#[cfg(test)]
mod tests;
mod views;

use crate::config::{Config, VERSION, sanitize_url};
use crate::state::AppState;
use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

async fn guard(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if matches!(path, "/live" | "/health") {
        return apply_headers(next.run(req).await);
    }
    let api_request = path.starts_with("/api/");
    let timeout_d = state.cfg.request_timeout;
    let permit = match tokio::time::timeout(timeout_d, state.limit.clone().acquire_owned()).await {
        Ok(Ok(p)) => p,
        _ => {
            return apply_headers(busy_response(
                api_request,
                "The explorer is busy right now. Please try again in a moment.",
            ));
        }
    };
    let page = design::theme::Page::from_request(&req);
    let result = tokio::time::timeout(timeout_d, page.render(next.run(req))).await;
    drop(permit);
    match result {
        Ok(resp)
            if api_request
                && (resp.status().is_client_error() || resp.status().is_server_error())
                && !resp
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .is_some_and(|v| v == "application/json") =>
        {
            let status = resp.status();
            let code = match status {
                StatusCode::NOT_FOUND => "not_found",
                StatusCode::METHOD_NOT_ALLOWED => "method_not_allowed",
                StatusCode::PAYLOAD_TOO_LARGE => "payload_too_large",
                _ => "bad_request",
            };
            let mut response = resp;
            *response.body_mut() = axum::body::Body::from(serde_json::json!({"error":{"code":code,"message":status.canonical_reason().unwrap_or("Request failed")}}).to_string());
            response.headers_mut().remove(header::CONTENT_LENGTH);
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );
            apply_headers(response)
        }
        Ok(resp) => apply_headers(resp),
        Err(_) => apply_headers(busy_response(
            api_request,
            "This request took too long and was stopped. Please try again.",
        )),
    }
}

fn busy_response(api_request: bool, message: &str) -> Response {
    if api_request {
        return api::ApiError::unsupported(message).into_response();
    }
    let body = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Busy · monero-prism</title><link rel=\"stylesheet\" href=\"/static/style.css\"></head><body><main class=\"container\"><section class=\"panel error-panel\"><p class=\"eyebrow\">503</p><h1>Service busy</h1><p class=\"lede\">{message}</p><p><a class=\"btn btn-ghost\" href=\"/\">← Back to blocks</a></p></section></main></body></html>"
    );
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        body,
    )
        .into_response()
}

fn apply_headers(mut resp: Response) -> Response {
    let headers = resp.headers_mut();
    let static_headers: &[(HeaderName, &str)] = &[
        (
            HeaderName::from_static("content-security-policy"),
            "default-src 'none'; style-src 'self'; img-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'",
        ),
        (HeaderName::from_static("x-content-type-options"), "nosniff"),
        (HeaderName::from_static("referrer-policy"), "no-referrer"),
        (HeaderName::from_static("x-frame-options"), "DENY"),
        (
            HeaderName::from_static("permissions-policy"),
            "camera=(), microphone=(), geolocation=(), payment=(), usb=()",
        ),
        (
            HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
        (
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
    ];
    for (name, value) in static_headers {
        if let Ok(v) = HeaderValue::from_str(value) {
            headers.insert(name.clone(), v);
        }
    }
    if !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    resp
}

fn build_router(state: AppState) -> Router {
    let tools = if state.cfg.disable_tools {
        Router::new()
    } else {
        Router::new()
            .route("/tools/raw-tx", post(handlers::post_raw_tx))
            .layer(DefaultBodyLimit::max(state.cfg.max_raw_tx_body_bytes))
            .route("/tools", get(handlers::page_tools))
            .route("/tools/address", post(handlers::post_address))
            .route("/tools/key-image", post(handlers::post_image))
            .route("/tools/decode-outputs", post(handlers::post_decode_outputs))
            .route("/tools/prove-payment", post(handlers::post_prove_payment))
    };

    let mut app = Router::new()
        .route("/", get(handlers::page_home))
        .route("/page/{page}", get(handlers::page_home_number))
        .route("/block/{id}", get(handlers::page_block))
        .route("/block/{id}/raw", get(handlers::page_block_raw))
        .route("/tx/{hash}", get(handlers::page_tx))
        .route("/tx/{hash}/raw", get(handlers::page_tx_raw))
        .route("/mempool", get(handlers::page_mempool))
        .route("/charts", get(handlers::page_charts))
        .route("/stats", get(handlers::page_stats))
        .route("/mining", get(handlers::page_mining))
        .route("/fees", get(handlers::page_fees))
        .route(
            "/search",
            get(handlers::page_search).post(handlers::private_search),
        )
        .route("/monero", get(handlers::monero))
        .route("/instance", get(handlers::instance))
        .route("/share/{kind}/{id}", get(handlers::share))
        .merge(tools)
        .route("/api", get(handlers::page_api_docs))
        .route("/api/v1/networkinfo", get(api::networkinfo))
        .route("/api/v1/height", get(api::height))
        .route("/api/v1/stats", get(api::stats))
        .route("/api/v1/charts", get(api::charts))
        .route("/api/v1/blocks.csv", get(api::csv))
        .route("/api/v1/emission", get(api::emission))
        .route("/api/v1/capabilities", get(api::capabilities))
        .route("/api/v1/fees", get(api::fees))
        .route("/api/v1/openapi.json", get(api::openapi))
        .route("/api/v1/feeestimate", get(api::feeestimate))
        .route("/api/v1/blocks", get(api::blocks))
        .route("/api/v1/blocks/{start}/{end}", get(api::blocks_range))
        .route("/api/v1/block/{id}", get(api::block))
        .route("/api/v1/tx/{hash}", get(api::tx))
        .route("/api/v1/tx/{hash}/status", get(api::tx_status))
        .route("/api/v1/tx/{hash}/rings", get(api::rings))
        .route("/api/v1/transactions", get(api::transactions))
        .route("/api/v1/mempool", get(api::mempool))
        .route("/api/v1/rawblock/{id}", get(api::rawblock))
        .route("/api/v1/rawtransaction/{hash}", get(api::rawtransaction))
        .route("/api/v1/search/{query}", get(api::search))
        .route("/api/v1/version", get(api::version))
        .route("/health", get(api::health))
        .route("/live", get(|| async { StatusCode::OK }))
        .route("/static/style.css", get(handlers::style_css))
        .route("/assets/icon.svg", get(handlers::icon_svg));
    if !state.cfg.public_mode {
        app = app.route("/altblocks", get(handlers::page_altblocks));
    }
    app.fallback(handlers::not_found)
        .layer(DefaultBodyLimit::max(state.cfg.max_body_bytes))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

fn healthcheck() -> i32 {
    let bind = std::env::var("MONERO_PRISM_BIND").unwrap_or_else(|_| "127.0.0.1:8082".to_string());
    let addr: SocketAddr = match bind.parse() {
        Ok(a) => a,
        Err(_) => return 1,
    };
    let ip = match addr.ip() {
        IpAddr::V4(v) if v.is_unspecified() => IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        IpAddr::V6(v) if v.is_unspecified() => IpAddr::V6(std::net::Ipv6Addr::LOCALHOST),
        other => other,
    };
    let target = SocketAddr::new(ip, addr.port());
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(_) => return 1,
    };
    runtime.block_on(async move {
        let stream =
            match tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(target)).await {
                Ok(Ok(s)) => s,
                _ => return 1,
            };
        let mut stream = stream;
        let req = "GET /live HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n".to_string();
        if stream.write_all(req.as_bytes()).await.is_err() {
            return 1;
        }
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            match tokio::time::timeout(Duration::from_secs(3), stream.read(&mut chunk)).await {
                Ok(Ok(0)) => break,
                Ok(Ok(n)) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if buf.len() > 16384 {
                        break;
                    }
                }
                _ => return 1,
            }
        }
        let text = String::from_utf8_lossy(&buf);
        let first = text.lines().next().unwrap_or("");
        if first.contains(" 200 ") { 0 } else { 1 }
    })
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        std::process::exit(healthcheck());
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("monero-prism: runtime error: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = runtime.block_on(run_server()) {
        eprintln!("monero-prism: {e}");
        std::process::exit(1);
    }
}

async fn run_server() -> Result<(), String> {
    let cfg = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("monero-prism: configuration error: {e}");
            std::process::exit(2);
        }
    };

    println!(
        "monero-prism {} · primary RPC {} ({})",
        VERSION,
        sanitize_url(&cfg.primary_endpoint().url),
        if cfg.primary_is_unrestricted() || cfg.restricted.is_none() {
            "unrestricted"
        } else {
            "restricted"
        }
    );
    if let Some(extra) = cfg.unrestricted_endpoint()
        && cfg.restricted.is_some()
    {
        println!(
            "monero-prism · extra unrestricted RPC {}",
            sanitize_url(&extra.url)
        );
    }
    if cfg.proxy.is_some() {
        println!("monero-prism · RPC proxy enabled");
    }
    if cfg.disable_tools {
        println!("monero-prism · verification tools disabled");
    }
    if cfg.public_mode {
        println!("monero-prism · public mode enabled");
    }
    if cfg.hide_mempool_times {
        println!("monero-prism · mempool receive times hidden");
    }
    println!(
        "monero-prism · cache budget {} MiB",
        cfg.cache_bytes / (1024 * 1024)
    );

    let state = match AppState::new(cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("monero-prism: startup error: {e}");
            std::process::exit(2);
        }
    };

    match tokio::time::timeout(Duration::from_secs(6), state.rpc.get_info()).await {
        Ok(Ok(info)) => {
            println!(
                "monero-prism · daemon reachable · network {} · height {} · restricted={}",
                chain::network_name(&info),
                chain::top_height(&info),
                info.restricted
            );
        }
        Ok(Err(rpc::RpcError::Http(401))) => {
            eprintln!(
                "monero-prism · daemon authentication failed (HTTP 401); check MONEROD_RPC_AUTH, MONEROD_RPC_USER and MONEROD_RPC_PASSWORD"
            );
        }
        _ => println!("monero-prism · daemon probe failed; will retry on requests"),
    }
    if state.rpc.extra_configured() {
        let ok = tokio::time::timeout(Duration::from_secs(6), state.rpc.probe_extra())
            .await
            .ok()
            .unwrap_or(false);
        println!("monero-prism · unrestricted extra endpoint reachable={ok}");
    }

    let bind = state.cfg.bind.clone();
    let app = build_router(state);
    let listener = match TcpListener::bind(&bind).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("monero-prism: could not bind {bind}: {e}");
            std::process::exit(1);
        }
    };
    println!("monero-prism · listening on http://{bind}");

    if let Err(e) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        return Err(format!("server error: {e}"));
    }
    Ok(())
}
