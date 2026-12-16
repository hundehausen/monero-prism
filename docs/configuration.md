# Configuration

If `monerod` uses `--rpc-login`, pass the matching username and password to
Prism at runtime. All RPC endpoints, including fallbacks, use the same credentials. Leave both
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
| `MONEROD_UNRESTRICTED_URL` | — | Optional unrestricted RPC URL for alt blocks, peers, version and recent emission totals. |
| `MONEROD_FALLBACK_URLS` | — | Up to three comma-separated trusted RPC URLs on the same network for ordinary queries. |
| `MONEROD_RPC_USER` | — | RPC username. Requires a password. |
| `MONEROD_RPC_PASSWORD` | — | RPC password. Requires a username. |
| `MONEROD_RPC_AUTH` | `digest` | `digest` for native monerod or `basic` for a Basic-auth proxy. |
| `MONEROD_PROXY` | — | Optional proxy for reaching the daemon: `socks5://`, `socks5h://`, `http://` or `https://` (for example Tor `socks5://127.0.0.1:9050`). |
| `MONERO_PRISM_BIND` | `127.0.0.1:8082` | Listen address (`ip:port`). Docker image overrides to `0.0.0.0:8082`. |
| `MONERO_PRISM_BASE_URL` | HTTP request host | Canonical URL for QR codes. Set the external URL, e.g. `https://explorer.example`, behind a TLS proxy. |
| `MONERO_PRISM_CACHE_MIB` | `128` | Bounded in-memory cache budget in MiB. |
| `MONERO_PRISM_DISABLE_TOOLS` | Public mode setting | `1` disables every tool and `0` enables every tool, including in public mode. |
| `MONERO_PRISM_PUBLIC_MODE` | `false` | Set to `1`/`true` for public deployments: hide local node and deployment metadata, remove alt blocks, trim `/health`, and hide mempool receive times. |
| `MONERO_PRISM_HIDE_MEMPOOL_TIMES` | `false` | Set to `1`/`true` to hide per-transaction receive timestamps/ages, the pool oldest timestamp, and time sorting. Implied by public mode. |
| `MONERO_PRISM_MAX_CONCURRENCY` | `64` | Maximum in-flight HTTP requests handled at once. |
| `MONERO_PRISM_MAX_RPC_INFLIGHT` | `8` | Maximum concurrent RPC calls to monerod, capped at 256. |
| `MONERO_PRISM_RPC_TIMEOUT_SECS` | `20` | RPC timeout budget, capped at 300 seconds. With fallbacks, the budget is split across attempts and the primary gets at most 3 seconds. |
| `MONERO_PRISM_REQUEST_TIMEOUT_SECS` | `25` | Per-inbound-request deadline, capped at 600 seconds. |
| `MONERO_PRISM_MAX_BODY_KIB` | `16` | Ordinary form body cap, capped at 1,024 KiB. Raw tx inspection has its own 2 MiB form cap. |

Numeric settings require positive integers. Prism reduces values above the
four caps listed above to their maximums.

URLs without a scheme are treated as `http://...`. HTTPS remote nodes are
verified against compiled-in Mozilla roots (`webpki-roots`).

## RPC modes and degradation

In private mode, `/instance` shows each configured RPC origin (scheme, host
and port). It shows sync status and height for the node that supplied the
latest chain snapshot and for the optional unrestricted endpoint. Inactive
fallbacks are listed without contacting them. Public mode hides this section.

- **Restricted RPC only**: browsing, block/tx pages, raw hex, search, mempool,
  ring member lookup and all verification tools work. Peer counts and node
  version show as hidden, and alt blocks shows an explanation.
- **Restricted + unrestricted**: restricted is used for ordinary browsing; the
  unrestricted endpoint serves only what restricted cannot (`/altblocks`, peer
  counts, node version, `get_coinbase_tx_sum` for up to 25 recent blocks and
  mempool transaction receive times).
- **Single URL**: used as the primary endpoint. An unrestricted URL alone works
  fine; a restricted one gives degraded network/altblock pages.
- **Pruned node**: if transaction data is unavailable the tx page says so and
  keeps block metadata; ring member lookup is attempted from the node's output
  table; the raw transaction API returns `503`.

## Failover and caching

Only list nodes you trust with your RPC credentials and lookups, including
submitted key images. Prism retries timeouts, connection failures, busy nodes,
HTTP 429 and server errors. It checks fallback networks against the first
network it learns. Set every URL to the same network, even when the primary
is offline at startup. Authentication errors and missing data do not trigger
failover. Optional unrestricted calls stay on the designated endpoint.

Prism checks the tip at most every five seconds during normal browsing.
It keeps historical ranges, blocks by height and confirmed transactions
at least 60 blocks deep for up to five minutes. It drops short-lived entries
when the tip advances and clears the cache if it observes a rollback or a
replacement hash at the same height.

## Public deployments

Set `MONERO_PRISM_PUBLIC_MODE=1`. This disables all tools by default.
Set `MONERO_PRISM_DISABLE_TOOLS=0` only if you intend to accept server-side
verification requests, including private view keys and transaction keys.

Public mode omits the daemon version, peer/connection counts, database size, RPC
mode and sync/offline detail from pages and JSON, removes the alt-block route,
trims `/health` to readiness and network status, and hides mempool receive
times. Set `MONERO_PRISM_HIDE_MEMPOOL_TIMES=1` separately to hide mempool timing
on a non-public instance. Prism's own version remains available at
`/api/v1/version`.
