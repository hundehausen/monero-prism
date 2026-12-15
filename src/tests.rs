use super::*;
use axum::Json;
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

async fn serve(app: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

fn state(url: String, disable_tools: bool) -> AppState {
    AppState::new(test_config(url, disable_tools)).unwrap()
}

fn test_config(url: String, disable_tools: bool) -> Config {
    Config {
        auth: config::RpcAuth::Anonymous,
        bind: "127.0.0.1:0".into(),
        restricted: Some(config::EndpointConfig { url }),
        unrestricted: None,
        proxy: None,
        cache_bytes: 1024 * 1024,
        disable_tools,
        max_concurrency: 2,
        max_rpc_inflight: 2,
        rpc_timeout: Duration::from_secs(2),
        request_timeout: Duration::from_secs(4),
        max_body_bytes: 1024,
        max_raw_tx_body_bytes: 4096,
    }
}

#[tokio::test]
async fn digest_retries_stale_challenge_once_and_preserves_rpc_body() {
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let daemon = serve(Router::new().route("/node/json_rpc", post(move |headers: axum::http::HeaderMap, Json(body): Json<Value>| {
        let n = calls.fetch_add(1, Ordering::SeqCst);
        async move {
            assert_eq!(body["method"], "get_info");
            if n == 0 {
                assert!(!headers.contains_key(header::AUTHORIZATION));
            } else {
                let auth = headers[header::AUTHORIZATION].to_str().unwrap();
                assert!(auth.starts_with("Digest "));
                assert!(auth.contains("uri=\"/node/json_rpc\""));
                assert!(auth.contains(&format!("nonce=\"{n}\"")));
                assert!(!auth.contains("local-test"));
            }
            if n == 2 {
                return Json(json!({"result":{"status":"OK","height":10,"restricted":true}})).into_response();
            }
            let challenge = format!("Digest realm=\"monero-rpc\", nonce=\"{}\", algorithm=SHA-256, qop=\"auth\", stale={}", n+1, n>0);
            (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, challenge)], "unauthorized").into_response()
        }
    }))).await;
    let mut cfg = test_config(format!("{daemon}/node"), false);
    cfg.auth =
        config::RpcAuth::parse("digest", Some("prism".into()), Some("local-test".into())).unwrap();
    let app = AppState::new(cfg).unwrap();
    assert_eq!(app.rpc.get_info().await.unwrap().height, 10);
    assert_eq!(count.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn basic_requires_opt_in_and_bad_credentials_stop_at_401() {
    let daemon = serve(Router::new().route(
        "/json_rpc",
        post(|headers: axum::http::HeaderMap| async move {
            if headers
                .get(header::AUTHORIZATION)
                .is_some_and(|h| h == "Basic dTpw")
            {
                return Json(json!({"result":{"status":"OK","height":10,"restricted":true}}))
                    .into_response();
            }
            (
                StatusCode::UNAUTHORIZED,
                [(header::WWW_AUTHENTICATE, "Basic realm=\"proxy\"")],
            )
                .into_response()
        }),
    ))
    .await;
    for (mode, password, success) in [
        ("digest", "p", false),
        ("basic", "p", true),
        ("basic", "wrong", false),
    ] {
        let mut cfg = test_config(daemon.clone(), false);
        cfg.auth = config::RpcAuth::parse(mode, Some("u".into()), Some(password.into())).unwrap();
        let result = AppState::new(cfg).unwrap().rpc.get_info().await;
        if success {
            assert!(result.is_ok());
        } else {
            assert!(matches!(result, Err(rpc::RpcError::Http(401))));
        }
    }
}

#[tokio::test]
#[ignore = "requires an authenticated monerod configured via MONEROD_*"]
async fn live_digest_concurrent_rpc() {
    let cfg = Config::from_env().unwrap();
    assert!(matches!(cfg.auth, config::RpcAuth::Digest { .. }));
    let app = AppState::new(cfg).unwrap();
    let (info, stats, hashes) = tokio::join!(
        app.rpc.get_info(),
        app.rpc.get_pool_stats(),
        app.rpc.get_pool_hashes()
    );
    info.unwrap();
    stats.unwrap();
    hashes.unwrap();
}

#[tokio::test]
async fn router_errors_health_and_form_limits() {
    let daemon = serve(Router::new().route(
        "/json_rpc",
        post(|| async { Json(json!({"error":{"code":-9,"message":"busy"}})) }),
    ))
    .await;
    let disabled = serve(build_router(state(daemon.clone(), true))).await;
    let client = rpc::http_client_builder().build().unwrap();
    for (path, status) in [
        ("/live", 200),
        ("/health", 503),
        ("/tools", 404),
        ("/api/v1/unknown", 404),
        ("/api/v1/tx/%FF", 400),
        ("/api/v1/networkinfo", 503),
        ("/api/v1/mempool?sort=no", 400),
        ("/api/v1/mempool?order=no", 400),
        ("/api/v1/mempool?q=xyz", 400),
    ] {
        let response = client
            .get(format!("{disabled}{path}"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status, "{path}");
        if path.starts_with("/api/") {
            assert!(response.json::<Value>().await.unwrap()["error"]["code"].is_string());
        }
    }
    let method = client
        .post(format!("{disabled}/api/v1/version"))
        .send()
        .await
        .unwrap();
    assert_eq!(method.status(), 405);
    assert_eq!(
        method.json::<Value>().await.unwrap()["error"]["code"],
        "method_not_allowed"
    );
    let enabled = serve(build_router(state(daemon, false))).await;
    for (url, tool, expected) in [
        (&disabled, "prove-payment", 404),
        (&enabled, "prove-payment", 413),
        (&enabled, "raw-tx", 400),
    ] {
        let response = client
            .post(format!("{url}/tools/{tool}"))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(format!("raw_tx={}", "z".repeat(1500)))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), expected);
    }
}

#[tokio::test]
async fn cold_info_requests_share_one_call_and_optional_failures_are_nullable() {
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let daemon = serve(Router::new().route("/json_rpc", post(move |Json(body): Json<Value>| {
        let calls = calls.clone();
        async move {
            Json(match body["method"].as_str().unwrap() {
                "get_info" => {
                    calls.fetch_add(1, Ordering::SeqCst);
                    json!({"result":{"status":"OK","restricted":true,"height":10,"tx_pool_size":3}})
                }
                "get_last_block_header" => json!({"result":{"status":"OK","block_header":{"height":9}}}),
                _ => json!({"error":{"code":-5,"message":"internal error"}}),
            })
        }
    }))).await;
    let app = state(daemon, false);
    let (a, b) = tokio::join!(app.rpc.get_info(), app.rpc.get_info());
    assert!(Arc::ptr_eq(&a.unwrap(), &b.unwrap()));
    assert_eq!(count.load(Ordering::SeqCst), 1);
    let view = chain::network_view(&app).await.unwrap();
    assert_eq!(view.mempool_txs, 3);
    assert!(view.fee_base_per_byte.is_none() && view.mempool_bytes.is_none());
}

#[tokio::test]
async fn dashboard_monitoring_uses_header_intervals_and_is_opt_in() {
    let daemon = serve(Router::new().route(
        "/json_rpc",
        post(|Json(body): Json<Value>| async move {
            Json(match body["method"].as_str().unwrap() {
                "get_info" => json!({"result":{"status":"OK","height":2}}),
                "get_last_block_header" => {
                    json!({"result":{"status":"OK","block_header":{"height":1}}})
                }
                "get_block_headers_range" => json!({"result":{"status":"OK","headers":[
                    {"height":0,"timestamp":100,"num_txes":2,"block_size":100},
                    {"height":1,"timestamp":221,"num_txes":5,"block_size":400}
                ]}}),
                _ => json!({"error":{"code":-5,"message":"unavailable"}}),
            })
        }),
    ))
    .await;
    let base = serve(build_router(state(daemon, false))).await;
    let client = rpc::http_client_builder().build().unwrap();
    let page = client.get(&base).send().await.unwrap();
    assert!(!page.headers().contains_key("refresh"));
    let page = client.get(format!("{base}/?live=1")).send().await.unwrap();
    assert_eq!(page.headers()["refresh"], "30");
    let html = page.text().await.unwrap();
    for value in ["121 s", "3.5", "250 B"] {
        assert!(html.contains(&format!("<dd>{value}</dd>")));
    }
}

#[tokio::test]
async fn charts_bound_the_rpc_range_and_render_flat_and_varying_series() {
    let daemon = serve(Router::new().route(
        "/json_rpc",
        post(|Json(body): Json<Value>| async move {
            Json(match body["method"].as_str().unwrap() {
                "get_info" => json!({"result":{"status":"OK","height":800,"target":120}}),
                "get_block_headers_range" => {
                    assert_eq!(body["params"]["start_height"], 80);
                    assert_eq!(body["params"]["end_height"], 799);
                    let headers: Vec<_> = (80..800)
                        .map(|height| {
                            json!({
                                "height":height, "num_txes":height, "difficulty":120000
                            })
                        })
                        .collect();
                    json!({"result":{"status":"OK","headers":headers}})
                }
                _ => json!({"error":{"code":-5,"message":"unavailable"}}),
            })
        }),
    ))
    .await;
    let base = serve(build_router(state(daemon, false))).await;
    let client = rpc::http_client_builder().build().unwrap();
    let invalid = client
        .get(format!("{base}/charts?blocks=721"))
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), 400);
    let page = client
        .get(format!("{base}/charts?blocks=720"))
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), 200);
    let html = page.text().await.unwrap();
    assert_eq!(html.matches("<svg ").count(), 4);
    assert!(html.contains("1.00 kH/s") && html.contains("High 799"));
    assert!(!html.contains("NaN") && !html.contains("<script"));
}

#[tokio::test]
async fn mempool_filters_all_hashes_before_loading_and_excludes_mined_transactions() {
    let daemon = serve(Router::new()
        .route("/get_transaction_pool_stats",post(|| async {Json(json!({"status":"OK","pool_stats":{"txs_total":252}}))}))
        .route("/get_transaction_pool_hashes",post(|| async {
            let mut hashes: Vec<_> = (0..250).map(|i|format!("{i:064x}")).collect();
            hashes.extend(["a".repeat(64),format!("ab{}", "0".repeat(62))]);
            Json(json!({"status":"OK","tx_hashes":hashes}))
        }))
        .route("/get_transactions",post(|Json(body): Json<Value>| async move {
            let hashes = body["txs_hashes"].as_array().unwrap();
            assert_eq!(hashes.len(),2);
            Json(json!({"status":"OK","txs":[
                {"tx_hash":hashes[0],"in_pool":true,"received_timestamp":0,"pruned_as_hex":include_str!("../tests/fixtures/pruned.hex").trim()},
                {"tx_hash":hashes[1],"in_pool":false}
            ]}))
        }))).await;
    let app = state(daemon, false);
    let view = chain::mempool_view(&app, "time", "desc", "A")
        .await
        .unwrap();
    assert_eq!(
        (view.total_hashes, view.matched_hashes, view.txs.len()),
        (252, 2, 1)
    );
    assert_eq!(view.fetched_txs, 2);
    assert!(!view.truncated && !view.received_time_available);
    assert!(view.txs[0].age_seconds.is_none() && view.warning.is_some());
    let base = serve(build_router(app)).await;
    let page = rpc::http_client_builder()
        .build()
        .unwrap()
        .get(format!("{base}/mempool?live=1&q=a&sort=time&order=desc"))
        .send()
        .await
        .unwrap();
    assert_eq!(page.headers()["refresh"], "10");
    let html = page.text().await.unwrap();
    assert!(html.contains("sort=time&amp;order=desc&amp;q=a\""));
    assert!(html.contains("sort=fee&amp;order=desc&amp;q=a&amp;live=1"));
    assert!(html.contains(&format!("<option value=\"{}\"", "a".repeat(64))));
}

#[test]
fn cache_replacement_and_eviction_charge_only_live_entries() {
    let cache = cache::Cache::new(512);
    let ttl = Duration::from_secs(60);
    let keys = [
        cache::CacheKey::HeaderHeight(1),
        cache::CacheKey::HeaderHeight(2),
        cache::CacheKey::HeaderHeight(3),
    ];
    for key in &keys {
        cache.insert(key.clone(), Arc::new(1u8), 128, ttl);
    }
    cache.insert(keys[0].clone(), Arc::new(2u8), 256, ttl);
    cache.insert(cache::CacheKey::HeaderHeight(4), Arc::new(3u8), 128, ttl);
    assert!(cache.get::<u8>(&keys[1]).is_none());
    assert_eq!(*cache.get::<u8>(&keys[0]).unwrap(), 2);
    assert_eq!((cache.stats().bytes, cache.stats().evictions), (512, 1));
}

#[test]
fn cache_expiry_prunes_without_lookup_or_full_scan() {
    let cache = cache::Cache::new(1024);
    let short = Duration::from_millis(20);
    let long = Duration::from_secs(60);
    cache.insert(cache::CacheKey::Info, Arc::new(1u8), 128, short);
    cache.insert(cache::CacheKey::Fee, Arc::new(2u8), 256, long);
    std::thread::sleep(Duration::from_millis(40));
    assert!(cache.get::<u8>(&cache::CacheKey::Info).is_none());
    assert_eq!(cache.stats().entries, 1);

    cache.insert(cache::CacheKey::Info, Arc::new(3u8), 128, short);
    std::thread::sleep(Duration::from_millis(40));
    cache.insert(cache::CacheKey::Fee, Arc::new(4u8), 256, long);
    assert_eq!((cache.stats().entries, cache.stats().bytes), (1, 256));
}

#[test]
fn cache_shards_keep_global_budget_bounded() {
    let max = 32 * 1024 * 1024;
    let cache = cache::Cache::new(max);
    for height in 0..64u64 {
        cache.insert(
            cache::CacheKey::HeaderHeight(height),
            Arc::new(height),
            1024 * 1024,
            Duration::from_secs(60),
        );
    }
    let stats = cache.stats();
    assert!(stats.bytes <= max);
    assert!(stats.entries <= 32);
    assert!(stats.evictions > 0);
    assert_eq!(stats.max_bytes, max);
}

#[tokio::test]
async fn cache_coalesces_concurrent_misses() {
    let cache = Arc::new(cache::Cache::new(1024 * 1024));
    let calls = Arc::new(AtomicUsize::new(0));
    let mut tasks = Vec::new();
    for _ in 0..8 {
        let cache = cache.clone();
        let calls = calls.clone();
        tasks.push(tokio::spawn(async move {
            let value = cache
                .get_or_load::<u64, (), _, _>(
                    cache::CacheKey::Info,
                    Duration::from_secs(5),
                    || async {
                        calls.fetch_add(1, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(30)).await;
                        Ok((Arc::new(42u64), 128))
                    },
                )
                .await
                .unwrap();
            *value
        }));
    }
    for task in tasks {
        assert_eq!(task.await.unwrap(), 42);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn non_ascii_hash_display_and_template_escaping() {
    let text = "123456789€123456789<script>";
    let page = design::error_page(
        StatusCode::BAD_REQUEST,
        "error",
        &format::short_hash(text),
        None,
        false,
    );
    assert!(page.body.contains("&lt;script&gt;"));
    assert!(!page.body.contains("<script>"));
}

#[tokio::test]
async fn numeric_hash_and_nonempty_alt_block_response() {
    let hash = "1".repeat(64);
    let daemon = serve(Router::new()
        .route("/get_alt_blocks_hashes",post(|| async {Json(json!({"status":"OK","blks_hashes":["1".repeat(64)]}))}))
        .route("/json_rpc",post(|Json(body): Json<Value>| async move {
            Json(match body["method"].as_str().unwrap() {
                "get_info" => json!({"result":{"status":"OK","height":10,"restricted":false}}),
                "get_block_header_by_hash" => json!({"result":{"status":"OK","block_header":{"height":8,"hash":body["params"]["hash"]}}}),
                "get_block" => json!({"result":{"status":"OK","block_header":{"height":8,"hash":body["params"]["hash"]},"blob":"aa"}}),
                _ => panic!("unexpected RPC call"),
            })
        }))).await;
    let app = state(daemon, false);
    app.rpc.get_info().await.unwrap();
    let alt = chain::altblocks_view(&app).await;
    assert_eq!(alt.blocks[0].hash, hash);
    assert_eq!(chain::search(&app, &hash).await.unwrap().unwrap().id, hash);
    let base = serve(build_router(app)).await;
    let client = rpc::http_client_builder().build().unwrap();
    let html = client
        .get(format!("{base}/block/{hash}"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains(&format!("/block/{hash}/raw")));
    let result = client
        .get(format!("{base}/api/v1/block/{hash}"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(result["header"]["hash"], hash);
}

#[tokio::test]
async fn missing_hash_list_is_not_an_empty_pool() {
    let daemon = serve(Router::new().route(
        "/get_transaction_pool_stats",
        post(|| async { Json(json!({"status":"OK","pool_stats":{"txs_total":4}})) }),
    ))
    .await;
    let view = chain::mempool_view(&state(daemon, false), "fee", "desc", "")
        .await
        .unwrap();
    assert_eq!(view.stats.txs_total, 4);
    assert!(view.warning.is_some());
    assert!(
        !design::mempool_page(&view, None, false, false)
            .body
            .contains("The mempool is empty.")
    );
}
