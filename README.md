<img src="assets/icon.svg" width="64" height="64" alt="monero-prism logo">

# monero-prism

**A full Monero block explorer in a 1.65 MB download.**
The entire image is one static Rust binary (~3.1 MiB) on `scratch`, including the UI.

Prism serves **zero JavaScript** and needs no database of its own. It talks
only to your `monerod` over RPC, never reads LMDB, holds no keys, and stores
nothing on disk.

Built for self-hosters and Monero Suite deployments that want a hardened
explorer which is also safe to expose publicly or as a Tor onion service.

![monero-prism dashboard showing Monero mainnet statistics, recent blocks, and pending transactions](assets/dashboard.png)

[Run the published Docker image](#docker) on `linux/amd64` or `linux/arm64`:

```bash
docker pull ghcr.io/hundehausen/monero-prism:latest
```

## What it does

- **Blocks** — dashboard with network stats, latest blocks, paging, block detail
  with transaction summaries, raw block hex. Expand Network averages for block
  time, transactions per block and block size over the latest 25 blocks.
- **Network charts** — `/charts` plots estimated hashrate, transaction count,
  block size and reward over the latest 25, 100 or 720 blocks. Each chart
  shows the median and average for the selected range. Prism renders
  inline SVG from daemon headers on demand, with no history database.
- **Transactions** — inputs with key images and resolved ring members (global
  index, block height, age in blocks, txid, public key, unlock status), outputs
  with view tags, fee, version, RingCT type, extra field and payment IDs, raw
  transaction hex.
- **Mempool** — fee, size, fee rate, ring size, in/out counts, receive age;
  sortable and filterable by hash prefix using plain links and forms. Browsers
  can suggest visible transaction hashes as you type. Submit to filter the full pool.
- **Auto-refresh** — opt in with `/?live=1` (30 seconds) or `/mempool?live=1`
  (10 seconds). The browser reloads the page, preserving submitted filters and
  sorting. Select Pause to stop reloads while editing a search.
- **Alt blocks** — shown when an unrestricted RPC endpoint is configured.
- **Search** — block height, block hash or transaction hash.
- **Verification tools** (HTML only, POST-only):
  - Decode outputs: address + private view key → owned outputs and amounts.
  - Prove / check payment: recipient address + transaction key → verified
    amount, payment ID match for integrated addresses, and confirmation status.
  - Inspect raw transaction hex: decode any signed raw transaction locally on
    the server without checking it against the chain.
- **Read-only JSON API** under `/api/v1/...` with strict validation, real HTTP
  status codes, capped ranges and no wrapper envelope. Documentation lives at
  `/api`.
- **Zero JavaScript**: no `<script>` tags, no cookies, no external requests, no
  fonts or images fetched from third parties. One inline-compiled stylesheet,
  automatic light/dark via `prefers-color-scheme`, a single orange accent.
- **Privacy/security defaults**: no access logs at all (startup lines only),
  strict CSP, `nosniff`, `no-referrer`, `X-Frame-Options: DENY`, global
  concurrency/RPC caps, timeouts, request body limits, bounded in-memory cache
  (default 128 MiB), no per-IP tracking or rate limiting in-app, read-only
  unless you count the tool endpoints (which never write to the chain).
- **Node flexibility**: restricted RPC alone works for browsing, mempool,
  search, tx/block pages and tools. Adding an unrestricted RPC endpoint enables
  peer counts, node version and alt blocks. Pruned nodes are supported with
  explicit degraded states instead of hard errors.

## Quick start

Use the [published Docker image](#docker) or run from source with Cargo.

Set the RPC URL before starting the explorer. Replace the example hostname
and port with the restricted RPC endpoint of your `monerod`.

```bash
export MONEROD_RESTRICTED_URL=http://monerod.example:RESTRICTED_PORT
export MONERO_PRISM_BIND=127.0.0.1:8082
cargo run --release
```

Open <http://127.0.0.1:8082/>.

To enable optional features, also set this variable before starting the explorer:

```bash
export MONEROD_UNRESTRICTED_URL=http://monerod.example:UNRESTRICTED_PORT
```

If both are set, restricted is used for ordinary browsing and the unrestricted
endpoint only for features restricted RPC cannot serve (`/altblocks`, peer
counts, node version). If only one URL is set it is used as the primary
endpoint (an unrestricted URL alone works fine; a restricted one gives
degraded network/altblock pages).

## Docker

Use `:latest` for the latest stable release from GitHub Container Registry,
or pin `:0.2.1` as shown below. Prereleases never update `:latest`.

Replace the example URL with a restricted RPC endpoint reachable from the
container. If your node uses `--rpc-login`, export `MONEROD_RPC_USER` and
`MONEROD_RPC_PASSWORD` before starting Prism. See [Configuration](#configuration).

```bash
export MONEROD_RESTRICTED_URL=http://monerod.example:18089

docker run --rm -p 127.0.0.1:8082:8082 \
  --read-only --cap-drop ALL --security-opt no-new-privileges \
  --memory 256m --pids-limit 64 \
  -e MONEROD_RESTRICTED_URL \
  -e MONEROD_RPC_USER -e MONEROD_RPC_PASSWORD -e MONEROD_RPC_AUTH \
  ghcr.io/hundehausen/monero-prism:0.2.1
```

Open <http://127.0.0.1:8082/>.

For a daemon on the Docker host, either use `--network host` and bind
`127.0.0.1:8082`, or point at the host/LAN address from inside the container.
The image is `scratch` with a single static binary, runs as
UID/GID `65532`, needs no writable filesystem, and has a built-in `HEALTHCHECK`
implemented by the binary itself (`monero-prism healthcheck`). Docker checks
process liveness at `/live`. Use `/health` for daemon readiness.

### Build from source

For a local build, run `docker build -t monero-prism .` and use `monero-prism`
in place of the registry image in `docker run` above.

Multi-arch build:

```bash
docker buildx build --platform linux/amd64,linux/arm64 -t monero-prism .
```

### Release tags

Pushing a SemVer tag with or without a leading `v` publishes both architectures
under one image tag. Prerelease tags keep their suffix. For build metadata,
`1.2.3-rc.1+build.5` becomes `1.2.3-rc.1_build.5` in the image tag. The OCI
version label keeps the full SemVer string.

## Configuration

If `monerod` uses `--rpc-login`, pass the matching username and password to
Prism at runtime. Both RPC endpoints use the same credentials. Leave both
variables unset for anonymous access.

Prism defaults to HTTP Digest and never falls back to Basic. If your proxy
requires Basic, set `MONEROD_RPC_AUTH=basic` when upgrading. Move any credentials
embedded in RPC URLs to the variables below. Use the final endpoint URL because
Prism does not follow RPC redirects. Neither authentication method encrypts
RPC traffic, so use HTTPS on untrusted networks.

| Variable | Default | Purpose |
| --- | --- | --- |
| `MONEROD_RESTRICTED_URL` | — | Primary restricted RPC URL. |
| `MONEROD_RPC_URL` | — | Fallback name for the primary URL when `MONEROD_RESTRICTED_URL` is unset. |
| `MONEROD_UNRESTRICTED_URL` | — | Optional unrestricted RPC URL for alt blocks, peers and version. |
| `MONEROD_RPC_USER` | — | RPC username. Requires a password. |
| `MONEROD_RPC_PASSWORD` | — | RPC password. Requires a username. |
| `MONEROD_RPC_AUTH` | `digest` | `digest` for native monerod or `basic` for a Basic-auth proxy. |
| `MONEROD_PROXY` | — | Optional proxy for reaching the daemon: `socks5://`, `socks5h://`, `http://` or `https://` (for example Tor `socks5://127.0.0.1:9050`). |
| `MONERO_PRISM_BIND` | `127.0.0.1:8082` | Listen address (`ip:port`). Docker image overrides to `0.0.0.0:8082`. |
| `MONERO_PRISM_CACHE_MIB` | `128` | Bounded in-memory cache budget in MiB. |
| `MONERO_PRISM_DISABLE_TOOLS` | `false` | Set to `1`/`true` to disable all verification tool pages and routes. |
| `MONERO_PRISM_PUBLIC_MODE` | `false` | Set to `1`/`true` for public deployments: hide local node and deployment metadata, remove alt blocks, trim `/health`, and hide mempool receive times. |
| `MONERO_PRISM_HIDE_MEMPOOL_TIMES` | `false` | Set to `1`/`true` to hide per-transaction receive timestamps/ages, the pool oldest timestamp, and time sorting. Implied by public mode. |
| `MONERO_PRISM_MAX_CONCURRENCY` | `64` | Maximum in-flight HTTP requests handled at once. |
| `MONERO_PRISM_MAX_RPC_INFLIGHT` | `8` | Maximum concurrent RPC calls to monerod. Lower this for remote/public nodes with strict connection caps. |
| `MONERO_PRISM_RPC_TIMEOUT_SECS` | `20` | Per-RPC-call timeout. |
| `MONERO_PRISM_REQUEST_TIMEOUT_SECS` | `25` | Per-inbound-request deadline. |
| `MONERO_PRISM_MAX_BODY_KIB` | `16` | Request body cap for ordinary routes. Raw tx inspection has its own 2 MiB cap. |

For an internet-facing deployment, set `MONERO_PRISM_PUBLIC_MODE=1` and, unless
you deliberately offer server-side key tools, `MONERO_PRISM_DISABLE_TOOLS=1`.
Public mode omits the daemon version, peer/connection counts, database size, RPC
mode and sync/offline detail from pages and JSON, removes the alt-block route,
trims `/health` to readiness and network status, and hides mempool receive
times. Set
`MONERO_PRISM_HIDE_MEMPOOL_TIMES=1` separately if you want to hide mempool
timing on a non-public instance. Prism's own explorer version remains available
through `/api/v1/version`.

URLs without a scheme are treated as `http://...`. HTTPS remote nodes are
verified against compiled-in Mozilla roots (`webpki-roots`).

## Modes and graceful degradation

- **Restricted RPC only**:
  browsing, block/tx pages, raw hex, search, mempool (hashes + stats +
  transaction details via `/get_transaction_pool_hashes` and
  `/get_transactions`), ring member lookup via `/get_outs`, and all verification
  tools work. Peer counts and node version show as hidden, alt blocks shows a
  clear explanation. `get_info.height` is treated as the next height; the top
  block height is `height - 1`.
- **Restricted + unrestricted**: adds peer counts, node version and alt blocks.
- **Pruned node**: if transaction data is unavailable the tx page says so and
  keeps block metadata; ring member lookup is attempted from the node's output
  table; raw transaction API returns `503` when full data is unavailable.

## Verification tools: how secrets are handled

Because monero-prism ships zero JavaScript, the verification tools run in Rust
on the explorer server. Consequently:

- Keys are accepted only via **POST form bodies**, never URL query parameters.
- Tool responses are `Cache-Control: no-store`; submitted keys are never
  logged, cached, stored or echoed back into the page.
- The explorer wipes the submitted key strings, normalized hex, decoded bytes
  and parsed secret-key storage on drop, including cancelled requests. HTTP
  and form parser buffers, temporary copies and library internals may remain
  in memory.
- `MONERO_PRISM_DISABLE_TOOLS=1` removes the tools entirely (nav link and
  routes). Combine it with `MONERO_PRISM_PUBLIC_MODE=1` on public instances
  unless you deliberately want to accept users' keys.
- Only a private view key or a transaction private key is ever requested.
  Never enter a seed, mnemonic, or private spend key.

**Decode outputs** checks the private view key against the address. For a
subaddress, use the account's root private view key. The explorer checks
the main transaction public key and any additional key for each output.
If a matched amount cannot be verified, the page labels the total as a
subtotal. Legacy amounts and miner rewards are public. Checking ownership
still requires the corresponding transaction public key.

**Prove payment** checks the tx key against the transaction public key, derives
output keys for the recipient address, decrypts matched RingCT amounts and
verifies each amount against its commitment. For an integrated address the
encrypted short payment ID must also match. A main key can prove standard
outputs in a mixed transaction. To check additional outputs, append one
64-character hex key per additional public key in order. A match in the
mempool does not imply confirmation.

## JSON API

Base path `/api/v1`, plain JSON, conventional status codes, errors shaped as
`{"error":{"code":"...","message":"..."}}`. Docs and live deployment state are
rendered at `/api`.

- `GET /api/v1/networkinfo` (unavailable fee and pool statistics are `null`;
  local-node fields are omitted in public mode)
- `GET /api/v1/feeestimate`
- `GET /api/v1/blocks?page=&limit=` (limit ≤ 50)
- `GET /api/v1/blocks/{start}/{end}` (≤ 100 blocks)
- `GET /api/v1/block/{height-or-hash}`
- `GET /api/v1/tx/{hash}`
- `GET /api/v1/transactions?page=&limit=&offset=` (block at `tip - page`,
  limit ≤ 50). To continue within that block, replace `page` with
  `height=<block_height>` and set `offset` to `next_offset` until it is `null`.
- `GET /api/v1/rawblock/{height-or-hash}`
- `GET /api/v1/rawtransaction/{hash}` (`503` if pruned data unavailable)
- `GET /api/v1/mempool?sort=&order=&q=&limit=` (sort: `fee_rate`, `fee`, `size`,
  `time`; order: `asc`, `desc`; limit ≤ 250). The hexadecimal prefix `q`
  applies to the whole hash list. Sorting covers the first 250 matching
  hashes. `matched_hashes`, `fetched_txs` and `returned_txs` count matches,
  fetched transaction records and pending results after the limit, respectively.
  Missing receive times are `null`. With `MONERO_PRISM_HIDE_MEMPOOL_TIMES=1` (or
  public mode), receive-time fields and the pool `oldest` field are omitted and
  `sort=time` returns `400`. Check `warning` for incomplete results.
- `GET /api/v1/search/{query}`
- `GET /api/v1/version`
- `GET /health` (503 if the primary daemon is unavailable; public mode returns
  only readiness and network status)
- `GET /live` (process liveness, independent of RPC)

Amounts use integer strings in Piconero and decimal strings in XMR.
1 XMR = 1,000,000,000,000 Piconero. No secret-bearing
verification endpoint exists in the API by design.

## Security posture

- Zero unsafe code (`#![forbid(unsafe_code)]`), zero JavaScript, zero cookies.
- CSP: `default-src 'none'; style-src 'self'; img-src 'self'; form-action
  'self'; base-uri 'none'; frame-ancestors 'none'`.
- `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`,
  `X-Frame-Options: DENY`, restrictive `Permissions-Policy`, COOP/CORP.
- No access logging, no IP tracking, no analytics, no external resource loads.
- Global request concurrency and RPC concurrency semaphores, per-request and
  per-RPC deadlines, form size caps (raw tx tool capped at 2 MiB), checked
  release arithmetic (`overflow-checks = true`), bounded cache.
- Templates escape values at compile time via Maud.
- Plain HTTP only; terminate TLS in a reverse proxy (Caddy/Traefik/nginx) or
  publish as a Tor hidden service.

## Development

```bash
cargo test
cargo clippy -- -D warnings
```

Tests include a pruned mainnet fixture, synthetic RingCT and subaddress
transactions, integrated payment IDs, cache behavior and local HTTP mocks.

## License

MIT — see [LICENSE](LICENSE).
