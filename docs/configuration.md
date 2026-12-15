# Configuration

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

URLs without a scheme are treated as `http://...`. HTTPS remote nodes are
verified against compiled-in Mozilla roots (`webpki-roots`).

## RPC modes and degradation

- **Restricted RPC only**: browsing, block/tx pages, raw hex, search, mempool,
  ring member lookup and all verification tools work. Peer counts and node
  version show as hidden, and alt blocks shows an explanation.
- **Restricted + unrestricted**: restricted is used for ordinary browsing; the
  unrestricted endpoint serves only what restricted cannot (`/altblocks`, peer
  counts, node version).
- **Single URL**: used as the primary endpoint. An unrestricted URL alone works
  fine; a restricted one gives degraded network/altblock pages.
- **Pruned node**: if transaction data is unavailable the tx page says so and
  keeps block metadata; ring member lookup is attempted from the node's output
  table; the raw transaction API returns `503`.

## Public deployments

Set `MONERO_PRISM_PUBLIC_MODE=1` and, unless you deliberately offer server-side
key tools, `MONERO_PRISM_DISABLE_TOOLS=1`.

Public mode omits the daemon version, peer/connection counts, database size, RPC
mode and sync/offline detail from pages and JSON, removes the alt-block route,
trims `/health` to readiness and network status, and hides mempool receive
times. Set `MONERO_PRISM_HIDE_MEMPOOL_TIMES=1` separately to hide mempool timing
on a non-public instance. Prism's own version remains available at
`/api/v1/version`.
