use super::*;
use crate::cache::{Cache, CacheKey};
use std::hint::black_box;
use std::time::Instant;

fn measure<T>(name: &str, iterations: u32, mut run: impl FnMut() -> T) {
    for _ in 0..10 {
        black_box(run());
    }
    let start = Instant::now();
    for _ in 0..iterations {
        black_box(run());
    }
    println!(
        "{name}: {:?} per operation ({iterations} iterations)",
        start.elapsed() / iterations
    );
}

#[test]
#[ignore = "local benchmark; run optimized with --ignored --nocapture"]
fn benchmark_explorer() {
    let cache = Cache::new(128 * 1024 * 1024);
    let headers: Vec<_> = (0..720)
        .map(|height| rpc::BlockHeader {
            height,
            num_txes: height % 41,
            difficulty: 700_000_000_000 + height * 10_000,
            block_weight: height * 73,
            block_size: height * 70,
            reward: 600_000_000_000 + height,
            timestamp: 1_700_000_000 + height * 120 + height % 77,
            ..Default::default()
        })
        .collect();
    let window = stats::Window {
        info: Arc::new(rpc::GetInfo {
            height: 720,
            target: 120,
            ..Default::default()
        }),
        headers: Arc::new(headers),
        range: 720,
    };
    let node = design::Node {
        name: "mainnet".into(),
        restricted: true,
        extra: false,
        offline: false,
        synced: true,
        public_mode: false,
        degraded: false,
    };
    let key = CacheKey::HeadersRange { start: 0, end: 719 };
    cache.insert(
        key.clone(),
        window.headers.clone(),
        cache::json_size(window.headers.as_ref()),
        Duration::from_secs(300),
    );
    measure("cached header range", 100_000, || {
        cache.get::<Vec<rpc::BlockHeader>>(&key).unwrap()
    });
    measure("parse pruned transaction", 5_000, || {
        crypto::parse_tx_hex(black_box(include_str!("../../tests/fixtures/pruned.hex"))).unwrap()
    });
    measure("render 720-block chart page", 100, || {
        design::charts::page(black_box(&window), node.clone(), true)
    });
}
