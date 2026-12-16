use super::*;
use crate::cache::CacheKey;

pub(super) async fn get_json(base: &str, path: &str) -> Value {
    let response = rpc::http_client_builder()
        .build()
        .unwrap()
        .get(format!("{base}/api/v1/{path}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "{path}");
    response.json().await.unwrap()
}

#[tokio::test]
async fn private_date_search_stays_on_requested_day_and_keeps_url_clean() {
    let daemon = serve(Router::new().route("/json_rpc",post(|Json(body):Json<Value>| async move {
        let result = match body["method"].as_str().unwrap() {
            "get_info" => json!({"status":"OK","height":3,"restricted":true}),
            "get_block_headers_range" => json!({"status":"OK","headers":[
                {"height":1,"timestamp":1709164799},{"height":2,"timestamp":1709164860}
            ]}),
            "get_block" => {
                assert_eq!(body["params"]["height"],2);
                json!({"status":"OK","block_header":{"height":2,"timestamp":1709164860,"hash":"a".repeat(64)}})
            }
            _ => unreachable!(),
        };
        Json(json!({"result":result}))
    }))).await;
    let base = serve(build_router(state(daemon, true))).await;
    let client = rpc::http_client_builder().build().unwrap();
    let url = format!("{base}/search");
    let response = client
        .post(&url)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body("q=2024-02-29")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.url().as_str(), url);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert!(!response.headers().contains_key(header::LOCATION));
    let page = response.text().await.unwrap();
    assert!(page.contains("<title>Search result") && page.contains("<h1>#2</h1>"));
    assert!(page.contains("Permalink") && page.contains("formaction=\"/search?theme=light\""));
    assert!(!page.contains("/share/block/"));
    assert_eq!(get_json(&base, "search/2024-02-29").await["id"], "2");
    assert_eq!(
        get_json(&base, "search/2024-02-29T00:00:00Z").await["id"],
        "1"
    );
}

#[tokio::test]
async fn theme_survives_navigation_forms_and_post_search_without_cookies() {
    let daemon = serve(Router::new()
        .route("/json_rpc",post(|Json(body):Json<Value>| async move {
            Json(match body["method"].as_str().unwrap() {
                "get_info" => json!({"result":{"status":"OK","height":110,"restricted":true}}),
                "get_block_header_by_hash" => json!({"error":{"code":-5,"message":"Internal error: can't get block by hash"}}),
                "get_block" => json!({"result":{"status":"OK","block_header":{"height":107},"tx_hashes":["b".repeat(64),"c".repeat(64)]}}),
                "get_fee_estimate" => json!({"result":{"status":"OK","fee":5}}),
                _ => unreachable!(),
            })
        }))
        .route("/get_transactions",post(|| async {
            Json(json!({"status":"OK","txs":[{
                "tx_hash":"b".repeat(64),"in_pool":false,"block_height":107,
                "pruned_as_hex":include_str!("../../tests/fixtures/pruned.hex").trim()
            }]}))
        }))).await;
    let base = serve(build_router(state(daemon, false))).await;
    let client = rpc::http_client_builder().build().unwrap();
    let response = client
        .get(format!("{base}/fees?weight=2200&theme=light"))
        .send()
        .await
        .unwrap();
    assert!(!response.headers().contains_key(header::SET_COOKIE));
    let page = response.text().await.unwrap();
    assert!(page.contains("data-theme=\"light\""));
    assert!(page.contains("href=\"?weight=2200&amp;theme=dark\""));
    assert!(page.contains("href=\"?weight=2200\">Auto"));
    assert!(page.contains("name=\"theme\" value=\"light\""));
    assert!(page.contains("href=\"/charts?theme=light\""));
    assert!(page.contains("placeholder=\"TXID, height, hash or date\""));
    assert!(page.contains(
        "title=\"Search by transaction ID (TXID), block height, block hash or UTC date (YYYY-MM-DD)\""
    ));
    assert!(!page.contains("TXID / block height"));
    assert!(page.contains(
        "class=\"nav-link active\" aria-current=\"page\" href=\"/fees?theme=light\">Fees</a>"
    ));
    assert_eq!(page.matches("aria-current=\"page\"").count(), 1);
    assert!(page.contains("class=\"search\" method=\"post\" action=\"/search?theme=light\""));
    assert!(!page.contains("Private search"));

    let hash = "b".repeat(64);
    let url = format!("{base}/search?theme=light");
    let result = client
        .post(&url)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(format!("q={hash}"))
        .send()
        .await
        .unwrap();
    assert_eq!(result.url().as_str(), url);
    assert_eq!(result.status(), 200);
    assert!(!result.headers().contains_key("refresh"));
    let page = result.text().await.unwrap();
    assert!(page.contains("data-theme=\"light\""));
    assert!(page.contains("Next transaction") && page.contains("Permalink"));
    assert!(page.contains(&format!(
        "<h1 class=\"hash-title mono break\" title=\"Click to select\">{hash}</h1>"
    )));
    assert!(page.contains("aria-current=\"page\" href=\"/?theme=light\">Blocks</a>"));
    assert!(page.contains(&format!("href=\"/tx/{hash}?live=1&amp;theme=light\"")));
    assert!(page.contains("action=\"/tools/prove-payment?theme=light\""));

    let legacy = client
        .get(format!("{base}/search?q={hash}&theme=dark"))
        .send()
        .await
        .unwrap();
    assert_eq!(
        legacy.url().as_str(),
        format!("{base}/tx/{hash}?theme=dark")
    );
    assert!(legacy.text().await.unwrap().contains("data-theme=\"dark\""));
}

#[tokio::test]
async fn series_stats_and_csv_share_a_window_and_handle_backwards_time() {
    let daemon = serve(Router::new().route(
        "/json_rpc",
        post(|Json(body): Json<Value>| async move {
            let result = match body["method"].as_str().unwrap() {
                "get_info" => json!({"status":"OK","height":4,"target":120,"restricted":true}),
                "get_block_headers_range" => json!({"status":"OK","headers":[
                    {"height":0,"timestamp":100,"difficulty":100,"num_txes":20},
                    {"height":1,"timestamp":80,"difficulty":110,"num_txes":0},
                    {"height":2,"timestamp":200,"difficulty":125,"num_txes":5}
                ]}),
                _ => unreachable!(),
            };
            Json(json!({"result":result}))
        }),
    ))
    .await;
    let base = serve(build_router(state(daemon, true))).await;
    let stats = get_json(&base, "stats?blocks=25&end=2").await;
    let charts = get_json(&base, "charts?blocks=25&end=2").await;
    assert_eq!(stats, charts["summary"]);
    assert_eq!(stats["empty_blocks"], 1);
    assert_eq!(stats["transactions_per_second"], 0.05);
    assert_eq!(stats["difficulty_change_percent"], 25.0);
    assert!(charts["points"][1]["interval_seconds"].is_null());
    assert_eq!(charts["points"][2]["interval_seconds"], 120);
    let client = rpc::http_client_builder().build().unwrap();
    let csv = client
        .get(format!("{base}/api/v1/blocks.csv?blocks=25&end=2"))
        .send()
        .await
        .unwrap();
    assert_eq!(
        csv.headers()[header::CONTENT_TYPE],
        "text/csv; charset=utf-8"
    );
    let text = csv.text().await.unwrap();
    assert_eq!(text.lines().count(), 4);
    assert!(text.ends_with("2,200,125,5,0,0,0\r\n"));
    for path in [
        "stats?blocks=999",
        "charts?end=4",
        "fees?weight=0",
        "blocks.csv?blocks=10",
        "tx/xyz/status",
    ] {
        let response = client
            .get(format!("{base}/api/v1/{path}"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400, "{path}");
    }
}

#[tokio::test]
async fn instance_attributes_chain_data_to_the_fallback_only_in_private_mode() {
    let primary = serve(Router::new().route(
        "/json_rpc",
        post(|| async { StatusCode::SERVICE_UNAVAILABLE }),
    ))
    .await;
    let fallback = serve(Router::new().route(
        "/secret-path/json_rpc",
        post(|| async { Json(json!({"result":{"status":"OK","height":42,"nettype":"mainnet","synchronized":true,"restricted":true,"version":"test-daemon"}})) }),
    )).await;
    let client = rpc::http_client_builder().build().unwrap();
    for public in [false, true] {
        let mut cfg = test_config(primary.clone(), true);
        cfg.public_mode = public;
        cfg.fallbacks.push(config::EndpointConfig {
            url: format!("{fallback}/secret-path"),
        });
        let base = serve(build_router(AppState::new(cfg).unwrap())).await;
        let html = client
            .get(format!("{base}/instance"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(html.contains("View on GitHub") && html.contains(config::VERSION));
        assert!(
            !html.contains("secret-path") && !html.contains("How to read a Monero transaction")
        );
        for value in [
            primary.as_str(),
            fallback.as_str(),
            "Using fallback",
            "Fallback 1",
            "test-daemon",
            "Connected · synced",
            "#41",
        ] {
            assert_eq!(html.contains(value), !public, "{value}");
        }
    }
}

#[tokio::test]
async fn fallback_skips_wrong_network_and_does_not_retry_auth_failures() {
    let primary = serve(Router::new().route(
        "/json_rpc",
        post(|Json(body): Json<Value>| async move {
            match body["method"].as_str().unwrap() {
                "get_info" => {
                    Json(json!({"result":{"status":"OK","height":40,"nettype":"mainnet"}}))
                        .into_response()
                }
                "get_block" => StatusCode::UNAUTHORIZED.into_response(),
                _ => StatusCode::SERVICE_UNAVAILABLE.into_response(),
            }
        }),
    ))
    .await;
    let mut cfg = test_config(primary, false);
    for (net, rate) in [("testnet", 111), ("mainnet", 222)] {
        let url = serve(Router::new().route(
            "/json_rpc",
            post(move |Json(body): Json<Value>| async move {
                let result = match body["method"].as_str().unwrap() {
                    "get_info" => json!({"status":"OK","height":40,"nettype":net}),
                    "get_fee_estimate" => json!({"status":"OK","fee":rate}),
                    _ => unreachable!(),
                };
                Json(json!({"result":result}))
            }),
        ))
        .await;
        cfg.fallbacks.push(config::EndpointConfig { url });
    }
    let app = AppState::new(cfg).unwrap();
    app.rpc.get_info().await.unwrap();
    assert!(matches!(
        app.rpc.get_block(rpc::BlockRef::Height(1)).await,
        Err(rpc::RpcError::Http(401))
    ));
    assert_eq!(app.rpc.get_fee_estimate().await.unwrap().fee, 222);
}

#[tokio::test]
async fn tip_change_during_pool_load_prevents_stale_snapshot() {
    let cache = Arc::new(std::sync::OnceLock::<Arc<crate::cache::Cache>>::new());
    let shared = cache.clone();
    let daemon = serve(
        Router::new()
            .route(
                "/get_transaction_pool_stats",
                post(|| async { Json(json!({"status":"OK","pool_stats":{"txs_total":0}})) }),
            )
            .route(
                "/get_transaction_pool_hashes",
                post(move || {
                    shared.get().unwrap().invalidate_chain(false);
                    async { Json(json!({"status":"OK","tx_hashes":[]})) }
                }),
            ),
    )
    .await;
    let app = state(daemon, false);
    assert!(cache.set(app.cache.clone()).is_ok());
    let snapshot = chain::mempool_base(&app, "").await.unwrap();
    assert!(snapshot.warning.is_none());
    assert!(
        app.cache
            .get::<chain::MempoolBase>(&CacheKey::MempoolBase)
            .is_none()
    );
}

#[tokio::test]
async fn unavailable_pool_fees_are_null_and_sort_last() {
    let daemon = serve(Router::new()
        .route("/get_transaction_pool_stats",post(|| async {
            Json(json!({"status":"OK","pool_stats":{"txs_total":2}}))
        }))
        .route("/get_transaction_pool_hashes",post(|| async {
            Json(json!({"status":"OK","tx_hashes":["a".repeat(64),"b".repeat(64)]}))
        }))
        .route("/get_transactions",post(|| async {
            Json(json!({"status":"OK","txs":[
                {"tx_hash":"a".repeat(64),"in_pool":true},
                {"tx_hash":"b".repeat(64),"in_pool":true,"as_hex":format!("010001ff00010102{}00", "01".repeat(32))}
            ]}))
        }))).await;
    let base = serve(build_router(state(daemon, false))).await;
    for sort in ["fee", "fee_rate", "size"] {
        for order in ["asc", "desc"] {
            let result = get_json(&base, &format!("mempool?sort={sort}&order={order}")).await;
            assert!(result["warning"].is_string());
            assert_eq!(result["txs"][0]["fee_atomic"], "0");
            for key in [
                "fee_atomic",
                "fee_xmr",
                "fee_per_byte",
                "fee_per_kb_xmr",
                "size",
            ] {
                assert_eq!(result["txs"][1].get(key), Some(&Value::Null));
            }
        }
    }
}

#[tokio::test]
async fn cached_confirmations_advance_and_same_height_reorg_evicts_history() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let daemon = serve(Router::new()
        .route("/json_rpc",post({
            let reads = AtomicUsize::new(0);
            let reads = Arc::new(reads);
            move || {
                let i = reads.fetch_add(1,Ordering::SeqCst);
                async move {
                    Json(json!({"result":{"status":"OK","height":if i==0 {100} else {101},"top_block_hash":format!("{i:064x}")}}))
                }
            }
        }))
        .route("/get_transactions",post(move || {
            let i = count.fetch_add(1,Ordering::SeqCst);
            async move {Json(json!({"status":"OK","txs":[{"tx_hash":"a".repeat(64),"in_pool":false,"block_height":10+i}]}))}
        }))).await;
    let app = state(daemon, false);
    let base = serve(build_router(app.clone())).await;
    let path = format!("tx/{}/status", "a".repeat(64));
    for (confirmations, expected_calls) in [(90, 1), (91, 1), (90, 2)] {
        // Force just the tip read to miss without waiting for the five-second TTL.
        app.cache
            .insert(CacheKey::Info, Arc::new(()), 128, Duration::from_secs(1));
        let status = get_json(&base, &path).await;
        assert_eq!(status["confirmations"], confirmations);
        assert_eq!(calls.load(Ordering::SeqCst), expected_calls);
    }
}

#[tokio::test]
async fn emission_counts_only_the_last_25_blocks_and_skips_public_nodes() {
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let url = serve(Router::new().route("/json_rpc",post(move |Json(body):Json<Value>| {
        let calls = calls.clone();
        async move {
            let result = match body["method"].as_str().unwrap() {
                "get_info" => json!({"status":"OK","height":3000000,"restricted":false,"nettype":"mainnet"}),
                "get_coinbase_tx_sum" => {
                    calls.fetch_add(1,Ordering::SeqCst);
                    assert_eq!(body["params"],json!({"height":2999975,"count":25}));
                    json!({"status":"OK","emission_amount":15000000000000u64,"fee_amount":30000000000u64})
                }
                _ => unreachable!(),
            };
            Json(json!({"result":result}))
        }
    }))).await;
    for public in [false, true] {
        let mut cfg = test_config(url.clone(), true);
        cfg.public_mode = public;
        cfg.hide_mempool_times = public;
        let base = serve(build_router(AppState::new(cfg).unwrap())).await;
        let result = get_json(&base, "emission").await;
        assert_eq!(result["target_daily_xmr"], "432");
        assert_eq!(result["recent_emission_xmr"].is_null(), public);
        if !public {
            assert_eq!(result["recent_fees_xmr"], "0.03");
        }
        let spec = get_json(&base, "openapi.json").await;
        assert_eq!(spec["info"]["version"], VERSION);
        assert!(spec["paths"]["/api/v1/tx/{hash}/status"]["get"].is_object());
        let pool = &spec["paths"]["/api/v1/mempool"]["get"]["responses"]["200"]["content"]["application/json"]
            ["schema"]["properties"];
        assert_eq!(
            pool["txs"]["items"]["properties"]
                .get("received_timestamp")
                .is_none(),
            public
        );
        assert_eq!(pool["stats"]["properties"].get("oldest").is_none(), public);
        assert_eq!(pool["stats"]["properties"]["fee_atomic"]["type"], "string");
        assert!(!spec["paths"].to_string().contains("/tools/"));
        let features = get_json(&base, "capabilities").await;
        assert_eq!(features["mempool_times"], !public);
        assert_eq!(features["tools"], false);
    }
    assert_eq!(count.load(Ordering::SeqCst), 1);
}
