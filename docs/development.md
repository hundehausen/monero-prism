# Development

## Local checks

Run these commands from the repository root. They don't require a running daemon.

```bash
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Benchmark

The benchmark uses local fixtures to time cached header lookups, pruned
transaction decoding and 720-block chart rendering.

```bash
cargo test --release --locked benchmark_explorer -- --ignored --nocapture
```

## Live transaction verification

Set the [RPC environment variables](configuration.md), then run:

```bash
cargo test --locked live_rpc_transaction_identity -- --ignored
```

This optional test checks transaction IDs against the latest block on the
configured node. It writes no fixtures.
