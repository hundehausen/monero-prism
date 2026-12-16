use super::*;
mod explorer;
mod performance;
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
        fallbacks: vec![],
        base_url: None,
        proxy: None,
        cache_bytes: 1024 * 1024,
        disable_tools,
        public_mode: false,
        hide_mempool_times: false,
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
#[ignore = "requires a monerod configured via MONEROD_*"]
async fn live_rpc_transaction_identity() {
    use monero::blockdata::transaction::TransactionPrefix;
    use monero::consensus::encode::deserialize_partial;
    use monero::cryptonote::hash::Hash;
    use monero::util::ringct::RctSigBase;

    let app = AppState::new(Config::from_env().unwrap()).unwrap();
    let info = app.rpc.get_info().await.unwrap();
    let block = app
        .rpc
        .get_block(rpc::BlockRef::Height(chain::top_height(&info)))
        .await
        .unwrap();
    let miner = block
        .miner_tx_hash
        .as_ref()
        .or(block.block_header.miner_tx_hash.as_ref())
        .unwrap();
    for hash in std::iter::once(miner).chain(block.tx_hashes.iter().take(3)) {
        let tx = app.rpc.get_tx(hash).await.unwrap();
        let parsed = crypto::verified_tx(&tx, hash).unwrap();
        if parsed.partial || parsed.prefix().version.0 != 2 || crypto::is_coinbase(parsed.prefix())
        {
            continue;
        }
        let bytes = hex::decode(crypto::raw_tx_hex(&tx).unwrap()).unwrap();
        let (prefix, offset) = deserialize_partial::<TransactionPrefix>(&bytes).unwrap();
        let mut proof = &bytes[offset..];
        RctSigBase::consensus_decode(&mut proof, prefix.inputs.len(), prefix.outputs.len())
            .unwrap();
        let mut pruned = rpc::TxRpc {
            pruned_as_hex: hex::encode(&bytes[..bytes.len() - proof.len()]),
            prunable_hash: hex::encode(Hash::new(proof).to_bytes()),
            ..Default::default()
        };
        assert!(crypto::verified_tx(&pruned, hash).unwrap().partial);
        pruned.prunable_hash = "0".repeat(64);
        assert!(crypto::verified_tx(&pruned, hash).is_err());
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
    assert!(
        view.peer_count.is_none()
            && view.incoming_connections.is_none()
            && view.outgoing_connections.is_none()
    );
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
                    let start = body["params"]["start_height"].as_u64().unwrap();
                    let end = body["params"]["end_height"].as_u64().unwrap();
                    assert!(matches!((start, end), (80, 799) | (55, 79) | (0, 3)));
                    let headers: Vec<_> = (start..=end)
                        .map(|height| {
                            json!({
                                "height":height, "num_txes":height, "difficulty":120000,
                                "timestamp":height * 120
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
    assert_eq!(html.matches("<svg ").count(), 7);
    assert_eq!(
        html.matches("<details class=\"small chart-data\">").count(),
        6
    );
    assert!(html.contains("<summary>View data · 720 blocks</summary>"));
    assert!(html.contains("<th class=\"num\">Estimated hashrate</th>"));
    assert!(html.contains("href=\"/block/799\">#799</a>"));
    assert!(html.contains("120–149s: 719"));
    assert!(html.contains("blocks=720&amp;end=79"));
    assert!(html.contains("1.00 kH/s") && html.contains("High 799"));
    assert!(!html.contains("Transactions / s") && !html.contains("Empty blocks"));
    let network = client
        .get(format!("{base}/stats?blocks=25&end=79"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(network.contains("Transactions / s") && network.contains("Empty blocks"));
    assert!(!html.contains("NaN") && !html.contains("<script"));
    let historical = client
        .get(format!("{base}/charts?blocks=25&end=79"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    for label in [
        "Blocks 55 to 79",
        "blocks=25&amp;end=54",
        "blocks=25&amp;end=104",
        "blocks=100&amp;end=79",
    ] {
        assert!(historical.contains(label), "{label}");
    }
    let genesis = client
        .get(format!("{base}/charts?blocks=25&end=3"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(genesis.contains("Blocks 0 to 3") && !genesis.contains("← Older"));
    for end in ["800", "-1", "18446744073709551615"] {
        let response = client
            .get(format!("{base}/charts?end={end}"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400);
    }
}

#[tokio::test]
async fn transaction_tracking_stops_at_maturity_and_uses_inclusion_ages() {
    let daemon = serve(
        Router::new()
            .route(
                "/json_rpc",
                post(|| async { Json(json!({"result":{"status":"OK","height":110}})) }),
            )
            .route(
                "/get_transactions",
                post(|Json(body): Json<Value>| async move {
                    let hash = body["txs_hashes"][0].as_str().unwrap();
                    let height = match hash.as_bytes()[0] {
                        b'a' => None,
                        b'b' => Some(104),
                        _ => Some(100),
                    };
                    Json(json!({"status":"OK", "txs":[{
                        "tx_hash":hash, "in_pool":height.is_none(), "block_height":height,
                        "pruned_as_hex":include_str!("../tests/fixtures/pruned.hex").trim()
                    }]}))
                }),
            )
            .route(
                "/get_outs",
                post(|Json(body): Json<Value>| async move {
                    let count = body["outputs"].as_array().unwrap().len();
                    Json(json!({"status":"OK","outs":vec![json!({"height":90}); count]}))
                }),
            ),
    )
    .await;
    let base = serve(build_router(state(daemon, false))).await;
    let client = rpc::http_client_builder().build().unwrap();
    let tx = |id: &str| format!("{base}/tx/{}", id.repeat(64));
    let page = client.get(tx("b")).send().await.unwrap();
    assert!(!page.headers().contains_key("refresh"));
    let html = page.text().await.unwrap();
    assert!(html.contains("Estimated unlock in ~8m"));
    assert!(html.contains("Ring member ages at inclusion"));
    assert!(html.contains("28m") && html.contains("38m"));
    assert!(html.contains("name=\"view_key\""));
    for id in ["a", "b", "c"] {
        let live = client
            .get(format!("{}?live=1", tx(id)))
            .send()
            .await
            .unwrap();
        assert_eq!(live.headers().contains_key("refresh"), id != "c");
        let html = live.text().await.unwrap();
        assert_eq!(html.contains("name=\"view_key\""), id == "c");
        assert_eq!(html.contains("Maturity reached"), id == "c");
        assert_eq!(html.contains("Ring member ages now"), id == "a");
    }
}

#[tokio::test]
async fn network_fees_follow_the_selected_window_and_end_height() {
    let daemon = serve(Router::new()
        .route("/json_rpc", post(|Json(body): Json<Value>| async move {
            let result = match body["method"].as_str().unwrap() {
                "get_info" => json!({"status":"OK","height":900}),
                "get_block_headers_range" => {
                    let start = body["params"]["start_height"].as_u64().unwrap();
                    let end = body["params"]["end_height"].as_u64().unwrap();
                    let headers: Vec<_> = (start..=end).map(|height| {
                        let n = match height {
                            100 => 300,
                            750 => 2,
                            795 | 798 | 801 => 1,
                            _ => 0,
                        };
                        json!({"height":height,"num_txes":n})
                    }).collect();
                    json!({"status":"OK","headers":headers})
                }
                "get_block" => {
                    let height = body["params"]["height"].as_u64().unwrap();
                    let n = match height { 100 => 300, 750 => 2, _ => 1 };
                    let hashes: Vec<_> = (0..n).map(|i|format!("{height:060x}{i:04x}")).collect();
                    json!({"status":"OK","block_header":{"height":height},"tx_hashes":hashes})
                }
                _ => unreachable!(),
            };
            Json(json!({"result":result}))
        }))
        .route("/get_transactions",post(|Json(body): Json<Value>| async move {
            let txs: Vec<_> = body["txs_hashes"].as_array().unwrap().iter().map(|hash| json!({
                "tx_hash":hash,"pruned_as_hex":include_str!("../tests/fixtures/pruned.hex").trim()
            })).collect();
            Json(json!({"status":"OK","txs":txs}))
        }))).await;
    let base = serve(build_router(state(daemon, false))).await;
    let client = rpc::http_client_builder().build().unwrap();
    for (range, fees) in [(25, "2 of 2"), (100, "4 of 4"), (720, "250 of 304")] {
        let page = client
            .get(format!("{base}/stats?blocks={range}&end=800"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(page.contains(&format!("{fees} transaction fees sampled")));
    }
}

#[tokio::test]
async fn fees_and_emission_require_complete_data() {
    let daemon = serve(Router::new()
        .route("/json_rpc", post(|Json(body): Json<Value>| async move {
            let result = match body["method"].as_str().unwrap() {
                "get_info" => json!({"status":"OK","height":500}),
                "get_fee_estimate" => json!({"status":"OK","fee":7777,"quantization_mask":10000}),
                "get_block" => {
                    let height = body["params"]["height"].as_u64().unwrap();
                    let hashes: Vec<_> = (0..height).map(|id|format!("{id:064x}")).collect();
                    json!({"status":"OK","block_header":{"height":height,"num_txes":height,"reward":600710080000u64},"tx_hashes":hashes})
                }
                _ => unreachable!(),
            };
            Json(json!({"result":result}))
        }))
        .route("/get_transactions",post(|| async {
            Json(json!({"status":"OK","txs":[{
                "tx_hash":"0".repeat(64),
                "pruned_as_hex":include_str!("../tests/fixtures/pruned.hex").trim()
            }]}))
        }))
    ).await;
    let base = serve(build_router(state(daemon, true))).await;
    let client = rpc::http_client_builder().build().unwrap();
    for weight in ["0", "-1", "1.5", "2000001"] {
        let resp = client
            .get(format!("{base}/fees?weight={weight}"))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 400);
    }
    let html = client
        .get(format!("{base}/fees?weight=3"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains("Base") && html.contains("0.00000003"));
    for h in 0..=2 {
        let html = client
            .get(format!("{base}/block/{h}"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        match h {
            0 => assert!(html.contains("Transaction fees <strong>0 XMR")),
            1 => assert!(html.contains("Newly emitted <strong>0.6 XMR")),
            _ => assert!(html.contains("complete, consistent") && !html.contains("Newly emitted")),
        }
    }
}

#[tokio::test]
async fn mempool_filters_hashes_before_loading_and_excludes_mined_transactions() {
    let fixture = include_str!("../tests/fixtures/pruned.hex").trim();
    let mined = format!("ab{}", "0".repeat(62));
    let mined_for_route = mined.clone();
    let daemon = serve(
        Router::new()
            .route(
                "/get_transaction_pool_stats",
                post(|| async { Json(json!({"status":"OK","pool_stats":{"txs_total":252}})) }),
            )
            .route(
                "/get_transaction_pool_hashes",
                post(|| async {
                    let mut hashes: Vec<_> = (0..250).map(|i| format!("{i:064x}")).collect();
                    hashes.extend(["a".repeat(64), format!("ab{}", "0".repeat(62))]);
                    Json(json!({"status":"OK","tx_hashes":hashes}))
                }),
            )
            .route(
                "/get_transactions",
                post(move |Json(body): Json<Value>| {
                    let mined = mined_for_route.clone();
                    async move {
                        let hashes = body["txs_hashes"].as_array().unwrap();
                        assert!(hashes.len() <= 50);
                        let txs: Vec<_> = hashes
                            .iter()
                            .map(|hash| {
                                let hash = hash.as_str().unwrap();
                                json!({
                                    "tx_hash": hash,
                                    "in_pool": hash != mined,
                                    "received_timestamp": 0,
                                    "pruned_as_hex": fixture
                                })
                            })
                            .collect();
                        Json(json!({"status":"OK","txs":txs}))
                    }
                }),
            ),
    )
    .await;
    let app = state(daemon, false);
    let later = chain::mempool_view(&app, "fee", "desc", "", 1, 250)
        .await
        .unwrap();
    assert_eq!(later.fetched_txs, 252);
    assert_eq!(later.loaded_hashes, 252);
    assert_eq!(later.pages, 2);
    assert_eq!(later.txs.len(), 1);
    assert_eq!(later.txs[0].hash, "a".repeat(64));
    let view = chain::mempool_view(&app, "time", "desc", "A", 0, 250)
        .await
        .unwrap();
    assert_eq!(
        (
            view.total_hashes,
            view.matched_hashes,
            view.loaded_hashes,
            view.txs.len()
        ),
        (252, 2, 2, 1)
    );
    assert_eq!(view.fetched_txs, 2);
    assert_eq!(view.pages, 1);
    assert!(!view.received_time_available);
    assert!(view.txs[0].age_seconds.is_none() && view.warning.is_some());
    let base = serve(build_router(app)).await;
    let client = rpc::http_client_builder().build().unwrap();
    let page = client
        .get(format!("{base}/mempool?live=1&q=a&sort=time&order=desc"))
        .send()
        .await
        .unwrap();
    assert_eq!(page.headers()["refresh"], "10");
    let html = page.text().await.unwrap();
    assert!(html.contains("sort=time&amp;order=desc&amp;q=a\""));
    assert!(html.contains("sort=fee&amp;order=desc&amp;q=a&amp;live=1"));
    assert!(html.contains(&format!("<option value=\"{}\"", "a".repeat(64))));
    let light = client
        .get(format!(
            "{base}/mempool?live=1&theme=light&q=a&sort=time&order=desc"
        ))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(light.contains("data-theme=\"light\""));
    assert!(light.contains("live=1&amp;theme=light\""));
    assert!(!light.contains("theme=light&amp;theme=light"));
}

#[tokio::test]
async fn mempool_sorts_all_loaded_transactions_before_paginating() {
    let fixture = include_str!("../tests/fixtures/pruned.hex").trim();
    let daemon = serve(
        Router::new()
            .route(
                "/get_transaction_pool_stats",
                post(|| async { Json(json!({"status":"OK","pool_stats":{"txs_total":252}})) }),
            )
            .route(
                "/get_transaction_pool_hashes",
                post(|| async {
                    let hashes: Vec<_> = (0..252).map(|i| format!("{i:064x}")).collect();
                    Json(json!({"status":"OK","tx_hashes":hashes}))
                }),
            )
            .route(
                "/get_transactions",
                post(move |Json(body): Json<Value>| async move {
                    let txs: Vec<_> = body["txs_hashes"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|hash| {
                            let hash = hash.as_str().unwrap();
                            let index = u64::from_str_radix(hash, 16).unwrap();
                            json!({
                                "tx_hash": hash,
                                "in_pool": true,
                                "received_timestamp": 1_700_000_000u64 + index,
                                "pruned_as_hex": fixture
                            })
                        })
                        .collect();
                    Json(json!({"status":"OK","txs":txs}))
                }),
            ),
    )
    .await;
    let app = state(daemon, false);
    let first = chain::mempool_view(&app, "time", "desc", "", 0, 250)
        .await
        .unwrap();
    assert_eq!(first.loaded_hashes, 252);
    assert_eq!(first.txs.len(), 250);
    assert_eq!(first.txs[0].hash, format!("{:064x}", 251));
    assert_eq!(first.txs[1].hash, format!("{:064x}", 250));
    assert!(first.received_time_available);
    let second = chain::mempool_view(&app, "time", "desc", "", 1, 250)
        .await
        .unwrap();
    assert_eq!(second.txs.len(), 2);
    assert_eq!(second.txs[0].hash, format!("{:064x}", 1));
    assert_eq!(second.txs[1].hash, format!("{:064x}", 0));

    let base = serve(build_router(app)).await;
    let client = rpc::http_client_builder().build().unwrap();
    let html = client
        .get(format!("{base}/mempool?sort=time&order=desc"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains("sorted across loaded transactions"));
    let page = explorer::get_json(&base, "mempool?limit=2&page=1&sort=time&order=desc").await;
    assert_eq!(page["pages"], 126);
    assert_eq!(page["has_more"], true);
    assert_eq!(page["truncated"], false);
    assert_eq!(page["txs"][0]["hash"], format!("{:064x}", 249));
    assert_eq!(page["txs"][1]["hash"], format!("{:064x}", 248));
    assert!(!html.contains("sorted within each group"));
    assert!(html.contains("Seen"));
    assert!(html.contains(&format!("/tx/{:064x}", 251)));
    assert!(html.contains("aria-sort=\"descending\""));
    assert_eq!(html.matches("aria-sort=").count(), 1);
    assert!(html.contains("aria-label=\"Sort by Seen, ascending\""));
    assert!(html.contains("aria-label=\"Sort by Fee (XMR), descending\""));
    assert!(html.contains("aria-current=\"page\" href=\"/mempool\">Mempool</a>"));
}

#[tokio::test]
async fn mempool_uses_unrestricted_endpoint_for_pool_timestamps() {
    let fixture = include_str!("../tests/fixtures/pruned.hex").trim();
    let restricted_calls = Arc::new(AtomicUsize::new(0));
    let restricted_for_route = restricted_calls.clone();
    let restricted = serve(Router::new()
        .route("/get_transaction_pool_stats",post(|| async {
            Json(json!({"status":"OK","pool_stats":{"txs_total":1,"oldest":1_700_000_000u64}}))
        }))
        .route("/get_transaction_pool_hashes",post(|| async {
            Json(json!({"status":"OK","tx_hashes":["b".repeat(64)]}))
        }))
        .route("/get_transactions",post(move |Json(body): Json<Value>| {
            let calls = restricted_for_route.clone();
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                let hash = body["txs_hashes"][0].clone();
                Json(json!({"status":"OK","txs":[{
                    "tx_hash":hash,"in_pool":true,"received_timestamp":0,
                    "pruned_as_hex":fixture
                }]}))
            }
        }))).await;
    let extra_calls = Arc::new(AtomicUsize::new(0));
    let extra_for_route = extra_calls.clone();
    let extra = serve(
        Router::new()
            .route(
                "/json_rpc",
                post(|Json(body): Json<Value>| async move {
                    assert_eq!(body["method"], "get_info");
                    Json(json!({"result":{"status":"OK","height":10,"restricted":false}}))
                }),
            )
            .route(
                "/get_transactions",
                post(move |Json(body): Json<Value>| {
                    let calls = extra_for_route.clone();
                    async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        let hash = body["txs_hashes"][0].clone();
                        Json(json!({"status":"OK","txs":[{
                            "tx_hash":hash,"in_pool":true,"received_timestamp":1_700_000_000u64,
                            "pruned_as_hex":fixture
                        }]}))
                    }
                }),
            ),
    )
    .await;
    let mut cfg = test_config(restricted, false);
    cfg.unrestricted = Some(config::EndpointConfig { url: extra });
    let app = AppState::new(cfg).unwrap();
    let cached = app.rpc.get_txs(&["b".repeat(64)]).await.unwrap();
    assert!(cached[0].received_timestamp.is_none());
    let view = chain::mempool_view(&app, "time", "desc", "", 0, 250)
        .await
        .unwrap();
    assert!(view.received_time_available);
    assert_eq!(view.txs[0].received_timestamp, Some(1_700_000_000));
    assert_eq!(restricted_calls.load(Ordering::SeqCst), 1);
    assert_eq!(extra_calls.load(Ordering::SeqCst), 1);
    let page = design::mempool_page(&view, None, false, false);
    assert!(page.body.contains("Seen"));
    assert!(page.body.contains("sort=time"));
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
    assert!(html.contains("aria-current=\"page\" href=\"/\">Blocks</a>"));
    assert!(html.contains("<p class=\"hash-line mono break\" title=\"Click to select\">"));
    assert!(html.contains("← Previous block"));
    assert!(html.contains("Next block →"));
    assert!(!html.contains(">← Prev</a>"));
    assert!(!html.contains(">Next →</a>"));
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
    let view = chain::mempool_view(&state(daemon, false), "fee", "desc", "", 0, 250)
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

#[tokio::test]
async fn public_mode_strips_node_metadata_and_health_telemetry() {
    let daemon = serve(
        Router::new()
            .route(
                "/json_rpc",
                post(|Json(body): Json<Value>| async move {
                    Json(match body["method"].as_str().unwrap() {
                        "get_info" => json!({"result":{
                            "status":"OK","restricted":false,"height":10,
                            "top_block_hash":"a".repeat(64),"tx_count":42,
                            "database_size":123456789,
                            "incoming_connections_count":5,
                            "outgoing_connections_count":7,
                            "version":"0.18.9.9-release",
                            "synchronized":true,"busy_syncing":false,"offline":false,
                            "difficulty":120000,"target":120
                        }}),
                        "get_last_block_header" => json!({"result":{"status":"OK","block_header":{
                            "height":9,"timestamp":1700000000,"reward":1000000000000u64,
                            "block_size":1234,"block_weight":1234,"difficulty":120000
                        }}}),
                        "get_fee_estimate" => {
                            json!({"result":{"status":"OK","fee":1000,"fees":[]}})
                        }
                        "get_block_headers_range" => json!({"result":{"status":"OK","headers":[]}}),
                        _ => json!({"error":{"code":-5,"message":"unavailable"}}),
                    })
                }),
            )
            .route(
                "/get_transaction_pool_stats",
                post(|| async { Json(json!({"status":"OK","pool_stats":{"txs_total":0}})) }),
            )
            .route(
                "/get_transaction_pool_hashes",
                post(|| async { Json(json!({"status":"OK","tx_hashes":[]})) }),
            ),
    )
    .await;
    let mut cfg = test_config(daemon, false);
    cfg.public_mode = true;
    let app = AppState::new(cfg).unwrap();
    let base = serve(build_router(app)).await;
    let client = rpc::http_client_builder().build().unwrap();

    let info = client
        .get(format!("{base}/api/v1/networkinfo"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(info["network"], "mainnet");
    assert_eq!(info["height"], 9);
    for key in [
        "database_size",
        "database_size_display",
        "synchronized",
        "busy_syncing",
        "offline",
        "restricted",
        "unrestricted_available",
        "incoming_connections",
        "outgoing_connections",
        "peer_count",
        "node_version",
    ] {
        assert!(info.get(key).is_none(), "{key} leaked in networkinfo");
    }

    let health = client
        .get(format!("{base}/health"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(health["status"], "ok");
    assert_eq!(health["daemon_ok"], true);
    assert_eq!(health["network"], "mainnet");
    assert_eq!(health.as_object().unwrap().len(), 3);
    for key in [
        "restricted",
        "unrestricted_available",
        "cache",
        "tools_enabled",
    ] {
        assert!(health.get(key).is_none(), "{key} leaked in health");
    }

    let home = client
        .get(format!("{base}/"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    for needle in [
        "Database",
        "Peers",
        "Node version",
        "0.18.9.9-release",
        "Restricted + unrestricted RPC",
        "Unrestricted RPC",
        "Synchronized",
    ] {
        assert!(!home.contains(needle), "{needle} leaked on home page");
    }
    assert!(home.contains("Total txs"));

    let docs = client
        .get(format!("{base}/api"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!docs.contains("Deployment"));
    assert!(!docs.contains("restricted RPC"));
    assert!(!docs.contains("unrestricted RPC"));
    assert!(!docs.contains("cache counters"));

    let altblocks = client
        .get(format!("{base}/altblocks"))
        .send()
        .await
        .unwrap();
    assert_eq!(altblocks.status(), 404);
}

#[tokio::test]
async fn hide_mempool_times_removes_timestamps_oldest_and_time_sorting() {
    let daemon = serve(
        Router::new()
            .route(
                "/get_transaction_pool_stats",
                post(|| async {
                    Json(json!({"status":"OK","pool_stats":{
                        "txs_total":1,"oldest":1700000000,
                        "bytes_total":123,"fee_total":456
                    }}))
                }),
            )
            .route(
                "/get_transaction_pool_hashes",
                post(|| async {
                    let hash = "a".repeat(64);
                    Json(json!({"status":"OK","tx_hashes":[hash]}))
                }),
            )
            .route(
                "/get_transactions",
                post(|Json(body): Json<Value>| async move {
                    let hash = body["txs_hashes"][0].clone();
                    Json(json!({"status":"OK","txs":[{
                        "tx_hash":hash,"in_pool":true,
                        "received_timestamp":1700000000,
                        "pruned_as_hex":include_str!("../tests/fixtures/pruned.hex").trim()
                    }]}))
                }),
            ),
    )
    .await;
    let mut cfg = test_config(daemon, false);
    cfg.hide_mempool_times = true;
    let app = AppState::new(cfg).unwrap();
    let view = chain::mempool_view(&app, "time", "desc", "", 0, 250)
        .await
        .unwrap();
    assert_eq!(view.sort, "fee_rate");
    assert_eq!(view.stats.oldest, 0);
    assert!(!view.received_time_available);
    assert_eq!(view.txs.len(), 1);
    assert!(view.txs[0].received_timestamp.is_none());
    assert!(view.txs[0].age_seconds.is_none());
    assert!(view.txs[0].age_display.is_none());

    let base = serve(build_router(app)).await;
    let client = rpc::http_client_builder().build().unwrap();
    let mempool = client
        .get(format!("{base}/api/v1/mempool?sort=fee_rate"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(mempool["received_time_available"], false);
    assert_eq!(mempool["stats"]["fee_atomic"], "456");
    assert_eq!(mempool["stats"]["fee_xmr"], "0.000000000456");
    assert!(mempool["stats"].get("oldest").is_none());
    let tx = &mempool["txs"][0];
    for key in ["received_timestamp", "age_seconds", "age_display"] {
        assert!(tx.get(key).is_none(), "{key} leaked in mempool API");
    }

    let rejected = client
        .get(format!("{base}/api/v1/mempool?sort=time"))
        .send()
        .await
        .unwrap();
    assert_eq!(rejected.status(), 400);
    assert_eq!(
        rejected.json::<Value>().await.unwrap()["error"]["code"],
        "bad_request"
    );

    let html = client
        .get(format!("{base}/mempool"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!html.contains("sort=time"));
    assert!(!html.contains("Seen"));
}

fn tool_form_body(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                format::percent_encode(key),
                format::percent_encode(value)
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn input_tag<'a>(html: &'a str, id: &str) -> &'a str {
    let needle = format!("id=\"{id}\"");
    html.split_once(&needle)
        .unwrap()
        .1
        .split_once('>')
        .unwrap()
        .0
}

#[tokio::test]
async fn verification_forms_show_precise_xmr_without_returning_secrets() {
    // Synthetic v1 miner output to the standard address from decode_and_prove_standard_ringct.
    let raw = concat!(
        "010001ff0001cb89ec8ff72302",
        "5395eb2d40386c68bf0b19ed1fc672c5c0c4051ce2ffec6b815c56ed61e7f6d8",
        "2101a47d1c5386f1e0ad6d1f4e059a58dae483430be3eafce41e879a3b791cac2ea7"
    );
    let hash = crypto::parse_tx_hex(raw).unwrap().hash_hex().unwrap();
    let address = "49EoGL99szpehtkKuWCuaFduM6dopUmCfbaUTo58YgNq2T3rS461w4Xh9EfW7bAiVShu9xkUZeexrQrqaMnWHD9543EykAz";
    let tx = json!({"tx_hash":hash,"as_hex":raw,"in_pool":false,"block_height":0});
    let daemon = serve(Router::new()
        .route("/json_rpc", post(|| async {Json(json!({"result":{"status":"OK","height":100,"synchronized":true,"restricted":true,"nettype":"mainnet"}}))}))
        .route("/get_transactions",post(move || {
            let tx = tx.clone();
            async move {Json(json!({"status":"OK","txs":[tx]}))}
        }))).await;
    let base = serve(build_router(state(daemon, false))).await;
    let client = rpc::http_client_builder().build().unwrap();
    for (path, field, key, heading) in [
        (
            "decode-outputs",
            "view_key",
            "05".repeat(32),
            "Total received",
        ),
        (
            "prove-payment",
            "tx_key",
            "03".repeat(32),
            "Payment verified",
        ),
    ] {
        let response = client
            .post(format!("{base}/tools/{path}"))
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(tool_form_body(&[
                ("tx_hash", &hash),
                ("address", address),
                (field, &key),
            ]))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let html = response.text().await.unwrap();
        assert!(html.contains(heading) && html.contains("1.234567890123 XMR"));
        assert!(html.contains(">1.234567890123<"));
        assert!(!html.contains(&key) && !html.contains("Piconero"));
    }
}

#[tokio::test]
async fn tool_forms_show_inline_errors_and_preserve_non_secret_fields() {
    let daemon = serve(Router::new().route(
        "/json_rpc",
        post(|| async { Json(json!({"result":{"status":"OK","height":10,"restricted":true}})) }),
    ))
    .await;
    let base = serve(build_router(state(daemon, false))).await;
    let client = rpc::http_client_builder().build().unwrap();
    let address = "4ADT1BtbxqEWeMKp9GgPr2NeyJXXtNxvoDawpyA4WpzFcGcoHUvXeijE66DNfohE9r1bQYaBiQjEtKE7CtkTdLwiDznFzra";
    let post = |path: &'static str, body: String| {
        let client = client.clone();
        let url = format!("{base}{path}");
        async move {
            let response = client
                .post(url)
                .header("Content-Type", "application/x-www-form-urlencoded")
                .body(body)
                .send()
                .await
                .unwrap();
            (response.status(), response.text().await.unwrap())
        }
    };

    let secret_view = "viewkey-secret-value";
    let (status, html) = post(
        "/tools/decode-outputs",
        tool_form_body(&[
            ("tx_hash", "abc"),
            ("address", address),
            ("view_key", secret_view),
        ]),
    )
    .await;
    assert_eq!(status, 400);
    assert!(html.contains("Decode outputs") && html.contains("Prove or check a payment"));
    assert!(html.contains("A transaction hash must be 64 hexadecimal characters (you entered 3)."));
    assert!(html.contains("value=\"abc\""));
    assert!(html.contains(&format!("value=\"{address}\"")));
    assert!(!html.contains(secret_view));
    assert!(html.contains("id=\"decode-tx-error\""));
    let tx_input = input_tag(&html, "decode-tx");
    assert!(tx_input.contains("autofocus"));
    assert!(tx_input.contains("aria-invalid=\"true\""));
    assert!(tx_input.contains("aria-describedby=\"decode-tx-error\""));
    let view_input = input_tag(&html, "decode-viewkey");
    assert!(!view_input.contains("autofocus") && !view_input.contains("value="));

    let tx_hash = "a".repeat(64);
    let (status, html) = post(
        "/tools/decode-outputs",
        tool_form_body(&[("tx_hash", &tx_hash), ("address", address)]),
    )
    .await;
    assert_eq!(status, 400);
    assert!(html.contains("Enter the private view key."));
    assert!(html.contains(&format!("value=\"{tx_hash}\"")));
    assert!(html.contains(&format!("value=\"{address}\"")));
    assert!(input_tag(&html, "decode-viewkey").contains("autofocus"));
    assert!(input_tag(&html, "decode-tx").contains("value="));

    let bad_address = format!("{}b", &address[..address.len() - 1]);
    let (status, html) = post(
        "/tools/address",
        tool_form_body(&[("address", &bad_address)]),
    )
    .await;
    assert_eq!(status, 400);
    assert!(html.contains("That address checksum is invalid."));
    assert!(html.contains("Decode outputs") && html.contains("Prove or check a payment"));
    assert!(html.contains(&format!("value=\"{bad_address}\"")));
    assert!(html.contains("id=\"tool-address-error\""));
    let address_input = input_tag(&html, "tool-address");
    assert!(address_input.contains("autofocus"));
    assert!(address_input.contains("aria-invalid=\"true\""));
    assert!(address_input.contains("aria-describedby=\"tool-address-error\""));

    let short_key_image = "a".repeat(63);
    let (status, html) = post(
        "/tools/key-image",
        tool_form_body(&[("key_image", &short_key_image)]),
    )
    .await;
    assert_eq!(status, 400);
    assert!(html.contains("A key image must be 64 hexadecimal characters (you entered 63)."));
    assert!(html.contains(&format!("value=\"{short_key_image}\"")));
    let key_image_input = input_tag(&html, "tool-key-image");
    assert!(key_image_input.contains("autofocus"));
    assert!(key_image_input.contains("aria-invalid=\"true\""));
    assert!(html.contains("id=\"tool-key-image-error\""));

    let secret_tx_key = "not-a-transaction-key";
    let (status, html) = post(
        "/tools/prove-payment",
        tool_form_body(&[
            ("tx_hash", &tx_hash),
            ("address", address),
            ("tx_key", secret_tx_key),
        ]),
    )
    .await;
    assert_eq!(status, 400);
    assert!(
        html.contains("The transaction key can only contain hexadecimal characters (0–9, a–f).")
    );
    assert!(!html.contains(secret_tx_key));
    assert!(html.contains(&format!("value=\"{tx_hash}\"")));
    assert!(html.contains(&format!("value=\"{address}\"")));
    assert!(html.contains("id=\"prove-txkey-error\""));
    let tx_key_input = input_tag(&html, "prove-txkey");
    assert!(tx_key_input.contains("autofocus"));
    assert!(tx_key_input.contains("aria-invalid=\"true\""));
    assert!(!tx_key_input.contains("value="));
}

#[tokio::test]
async fn raw_tx_tool_preserves_escaped_input_and_rejects_incomplete_data() {
    let base = serve(build_router(state("http://127.0.0.1:1".into(), false))).await;
    let client = rpc::http_client_builder().build().unwrap();

    let raw = "<script>alert(1)</script>";
    let response = client
        .post(format!("{base}/tools/raw-tx"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(tool_form_body(&[("raw_tx", raw)]))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let html = response.text().await.unwrap();
    assert!(html.contains("Raw transaction hex contains non-hexadecimal characters."));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!html.contains(raw));
    assert!(html.contains("id=\"raw-tx-error\""));
    let textarea = input_tag(&html, "raw-tx");
    assert!(textarea.contains("autofocus"));
    assert!(textarea.contains("aria-invalid=\"true\""));
    assert!(textarea.contains("aria-describedby=\"raw-tx-error\""));
    assert_eq!(
        html.matches("&lt;script&gt;alert(1)&lt;/script&gt;")
            .count(),
        1
    );

    let fixture = include_str!("../tests/fixtures/pruned.hex").trim();
    let response = client
        .post(format!("{base}/tools/raw-tx"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(tool_form_body(&[("raw_tx", fixture)]))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let html = response.text().await.unwrap();
    assert!(html.contains("looks like a pruned or incomplete transaction"));
    assert!(html.contains(fixture));
    assert!(input_tag(&html, "raw-tx").contains("autofocus"));
}

#[tokio::test]
async fn search_misses_preserve_query_and_offer_recovery() {
    let daemon = serve(
        Router::new()
            .route(
                "/json_rpc",
                post(|Json(body): Json<Value>| async move {
                    match body["method"].as_str().unwrap() {
                        "get_info" => {
                            Json(json!({"result":{"status":"OK","height":11,"restricted":true}}))
                        }
                        "get_block_header_by_height" => {
                            Json(json!({"error":{"code":-2,"message":"block not found"}}))
                        }
                        "get_block_header_by_hash" => Json(json!({
                            "error":{"code":-5,"message":"Internal error: can't get block by hash"}
                        })),
                        method => panic!("unexpected RPC method {method}"),
                    }
                }),
            )
            .route(
                "/get_transactions",
                post(|| async { Json(json!({"status":"OK","txs":[]})) }),
            ),
    )
    .await;
    let base = serve(build_router(state(daemon, false))).await;
    let client = rpc::http_client_builder().build().unwrap();
    let post_search = |path: &'static str, body: String| {
        let client = client.clone();
        let url = format!("{base}{path}");
        async move {
            let response = client
                .post(url)
                .header("Content-Type", "application/x-www-form-urlencoded")
                .body(body)
                .send()
                .await
                .unwrap();
            (response.status(), response.text().await.unwrap())
        }
    };

    let (status, html) = post_search("/search", tool_form_body(&[("q", "abc")])).await;
    assert_eq!(status, 400);
    assert!(html.contains("Hash length is incorrect"));
    assert!(html.contains("must be 64 hexadecimal characters (you entered 3)"));
    assert!(html.contains("placeholder=\"TXID, height, hash or date\""));
    assert!(html.contains("type=\"search\" name=\"q\" value=\"abc\""));
    assert_eq!(html.matches("role=\"search\"").count(), 1);
    assert!(html.contains("Search accepts:"));
    assert!(html.contains("href=\"/\">← Back to blocks"));

    let (status, html) = post_search("/search", tool_form_body(&[("q", "11")])).await;
    assert_eq!(status, 404);
    assert!(html.contains("Block is above the current tip"));
    assert!(html.contains("block #10"));
    assert!(html.contains("href=\"/block/10\""));
    assert!(html.contains("value=\"11\""));

    let hash = "a".repeat(64);
    let prefixed = format!("0x{hash}");
    let (status, html) = post_search("/search", tool_form_body(&[("q", prefixed.as_str())])).await;
    assert_eq!(status, 400);
    assert!(html.contains("Remove the 0x prefix"));
    assert!(html.contains("without a 0x prefix"));

    let (status, html) = post_search("/search", tool_form_body(&[("q", hash.as_str())])).await;
    assert_eq!(status, 404);
    assert!(html.contains("No matching block or transaction"));
    assert!(html.contains("href=\"/mempool\""));
    assert!(html.contains(&format!("href=\"/tools?tx={hash}\"")));
    assert!(html.matches(&format!("value=\"{hash}\"")).count() >= 2);

    let address = "4ADT1BtbxqEWeMKp9GgPr2NeyJXXtNxvoDawpyA4WpzFcGcoHUvXeijE66DNfohE9r1bQYaBiQjEtKE7CtkTdLwiDznFzra";
    let (status, html) =
        post_search("/search?theme=light", tool_form_body(&[("q", address)])).await;
    assert_eq!(status, 400);
    assert!(html.contains("data-theme=\"light\""));
    assert!(html.contains("That looks like a Monero address"));
    assert!(
        html.contains(
            "class=\"inline-action\" method=\"post\" action=\"/tools/address?theme=light\""
        )
    );
    assert!(html.contains(&format!("name=\"address\" value=\"{address}\"")));
    assert!(html.contains("action=\"/search?theme=light\""));
    assert!(html.contains("formaction=\"/search?theme=dark\""));

    let (status, html) = post_search("/search", tool_form_body(&[("q", "2024-02-30")])).await;
    assert_eq!(status, 400);
    assert!(html.contains("Invalid UTC date"));
    assert!(html.contains("YYYY-MM-DD"));

    let disabled_daemon = serve(Router::new().route(
        "/json_rpc",
        post(|| async { Json(json!({"result":{"status":"OK","height":11,"restricted":true}})) }),
    ))
    .await;
    let unavailable = serve(build_router(state(disabled_daemon, true))).await;
    let html = client
        .post(format!("{unavailable}/search"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(tool_form_body(&[("q", address)]))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains("That looks like a Monero address"));
    assert!(!html.contains("/tools/address"));
}

#[tokio::test]
async fn not_found_pages_offer_recovery_actions() {
    let daemon = serve(
        Router::new()
            .route(
                "/json_rpc",
                post(|Json(body): Json<Value>| async move {
                    match body["method"].as_str().unwrap() {
                        "get_info" => {
                            Json(json!({"result":{"status":"OK","height":11,"restricted":true}}))
                        }
                        "get_block_header_by_hash" => Json(json!({
                            "error":{"code":-5,"message":"Internal error: can't get block by hash"}
                        })),
                        method => panic!("unexpected RPC method {method}"),
                    }
                }),
            )
            .route(
                "/get_transactions",
                post(|| async { Json(json!({"status":"OK","txs":[]})) }),
            ),
    )
    .await;
    let base = serve(build_router(state(daemon, false))).await;
    let client = rpc::http_client_builder().build().unwrap();

    let hash = "b".repeat(64);
    let response = client
        .get(format!("{base}/tx/{hash}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
    let html = response.text().await.unwrap();
    assert!(html.contains("Transaction not found"));
    assert!(html.contains(&format!("type=\"search\" name=\"q\" value=\"{hash}\"")));
    assert_eq!(html.matches("role=\"search\"").count(), 1);
    assert!(html.contains("href=\"/mempool\""));
    assert!(html.contains(&format!("href=\"/block/{hash}\"")));
    assert!(html.contains("Back to blocks"));

    let response = client
        .get(format!("{base}/block/not-a-hash"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let html = response.text().await.unwrap();
    assert!(html.contains("Invalid block identifier"));
    assert!(html.contains("value=\"not-a-hash\""));
    assert!(html.contains("Search accepts:"));
    assert!(html.contains("block id must be a decimal height or a 64-character block hash"));

    let response = client.get(format!("{base}/tx/abc")).send().await.unwrap();
    assert_eq!(response.status(), 400);
    let html = response.text().await.unwrap();
    assert!(html.contains("Invalid transaction hash"));
    assert!(html.contains("(you entered 3)"));
    assert!(html.contains("value=\"abc\""));

    let response = client
        .get(format!("{base}/missing-page"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
    let html = response.text().await.unwrap();
    assert!(html.contains("Page not found"));
    assert!(html.contains("Open mempool"));
    assert!(html.contains("Verification tools"));
    assert!(html.contains("href=\"/tools\""));
    assert_eq!(html.matches("role=\"search\"").count(), 1);
}
