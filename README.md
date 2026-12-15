<img src="assets/icon.svg" width="64" height="64" alt="monero-prism logo">

# monero-prism

**A full Monero block explorer in a 1.65 MB download.**
One static Rust binary on `scratch`, UI included. Zero JavaScript, no database,
no keys, nothing stored on disk. It talks only to your `monerod` over RPC.

Built for self-hosters and Monero Suite deployments that want a hardened
explorer that is safe to expose publicly or as a Tor onion service.

![monero-prism dashboard showing Monero mainnet statistics, recent blocks, and pending transactions](assets/dashboard.png)

## Quick start

Docker (`linux/amd64`, `linux/arm64`):

```bash
docker run --rm -p 127.0.0.1:8082:8082 \
  --read-only --cap-drop ALL --security-opt no-new-privileges \
  -e MONEROD_RESTRICTED_URL=http://monerod.example:18089 \
  ghcr.io/hundehausen/monero-prism:latest
```

Or from source:

```bash
export MONEROD_RESTRICTED_URL=http://monerod.example:18089
export MONERO_PRISM_BIND=127.0.0.1:8082
cargo run --release
```

Open <http://127.0.0.1:8082/>. Optionally set `MONEROD_UNRESTRICTED_URL` to
enable peer counts, node version and alt blocks.

For a public instance, set `MONERO_PRISM_PUBLIC_MODE=1` and
`MONERO_PRISM_DISABLE_TOOLS=1`.

## Features

- **Blocks and transactions**: dashboard, paging, block detail, raw hex, inputs
  with resolved ring members, outputs, fees, RingCT type, payment IDs.
- **Mempool**: sortable and filterable by hash prefix, with optional
  auto-refresh (`/?live=1`, `/mempool?live=1`).
- **Network charts**: hashrate, tx count, block size and reward over 25, 100 or
  720 blocks, rendered as inline SVG with no history database.
- **Search**: block height, block hash or transaction hash.
- **Verification tools**: decode outputs, prove/check payment, inspect raw
  transactions. Server-side and POST-only. See [docs/tools.md](docs/tools.md).
- **JSON API** under `/api/v1`. See [docs/api.md](docs/api.md).
- **Privacy and security by default**: no JavaScript, cookies, access logs or
  external requests, plus strict CSP and bounded resources. See
  [docs/security.md](docs/security.md).
- **Node flexibility**: works with restricted RPC alone, supports pruned nodes
  and degrades gracefully instead of erroring.

## Docs

- [Configuration](docs/configuration.md): environment variables, RPC modes, public mode
- [Docker](docs/docker.md): running, building and release tags
- [JSON API](docs/api.md)
- [Verification tools](docs/tools.md)
- [Security](docs/security.md)

## Development

```bash
cargo test
cargo clippy -- -D warnings
```

## License

MIT, see [LICENSE](LICENSE).
