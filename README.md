<img src="assets/icon.svg" width="64" height="64" alt="monero-prism logo">

# monero-prism

**A self-hosted Monero block explorer in a download under 2 MB.**
The `linux/amd64` Docker image contains one static Rust binary.
The UI runs without JavaScript, a database or writable storage. Prism reads
chain data from the `monerod` endpoints you configure.

Built for self-hosters and [Monero Suite](https://github.com/hundehausen/monero-suite)
deployments that want a hardened explorer that is safe to expose publicly or
as a Tor onion service.

[![Monero mainnet dashboard with recent blocks, pending transactions and the current base fee](assets/dashboard.png)](assets/dashboard.png)

[Browse feature screenshots](#screenshots)

## Quick start

Docker (`linux/amd64`, `linux/arm64`):

```bash
docker run --rm -p 127.0.0.1:8082:8082 \
  --read-only --cap-drop ALL --security-opt no-new-privileges \
  -e MONEROD_RESTRICTED_URL=http://monerod.example:18089 \
  ghcr.io/hundehausen/monero-prism:latest
```

Or with Docker Compose, running a local `monerod` next to Prism:

```yaml
services:
  monerod:
    image: ghcr.io/sethforprivacy/simple-monerod:latest
    restart: unless-stopped
    command:
      - --rpc-restricted-bind-ip=0.0.0.0
      - --rpc-restricted-bind-port=18089
      - --no-igd
      - --no-zmq
      - --enable-dns-blocklist
      - --ban-list=/home/monero/ban_list.txt
    volumes:
      - bitmonero:/home/monero/.bitmonero

  monero-prism:
    image: ghcr.io/hundehausen/monero-prism:latest
    restart: unless-stopped
    ports:
      - "127.0.0.1:8082:8082"
    read_only: true
    cap_drop:
      - ALL
    security_opt:
      - no-new-privileges:true
    environment:
      MONEROD_RESTRICTED_URL: http://monerod:18089
    depends_on:
      - monerod

volumes:
  bitmonero:
```

Save it as `docker-compose.yml` and run `docker compose up -d`. The initial chain
sync takes time; Prism shows an offline or syncing node until `monerod` catches
up. The node's restricted RPC is only exposed to the Compose network.

Or from source:

```bash
export MONEROD_RESTRICTED_URL=http://monerod.example:18089
export MONERO_PRISM_BIND=127.0.0.1:8082
cargo run --release
```

Open <http://127.0.0.1:8082/>. Optionally set `MONEROD_UNRESTRICTED_URL` to
enable peer counts, node version, alt blocks and recent emission totals.

For a public instance, set `MONERO_PRISM_PUBLIC_MODE=1`. This hides local
node details and disables all tools by default. See [configuration](docs/configuration.md).

## Features

- **Blocks and transactions**: block rewards split into emission and fees when
  all fees are known, raw hex, outputs, RingCT type and payment IDs. Expand an
  input's ring members to see the age distribution, creation heights and
  outputs shared across rings. Confirmed transactions show estimated ages
  at inclusion alongside current ages.
- **Confirmation tracking**: opt in with `/tx/{hash}?live=1` for 30-second
  updates until maturity. Estimates use the two-minute target after inclusion,
  10 confirmations for ordinary transactions and 60 for miner rewards, plus
  explicit height or time locks. Opening payment verification pauses refresh.
- **Fee calculator**: `/fees?weight=1500` compares the node's priority rates,
  rounded up to its fee increment. Select a transaction's fee to use its weight.
- **Mempool**: filter the full hash list by prefix, then sort up to 2,000
  matching transactions and browse 250 per page. Narrow the prefix if the
  results are capped. An unrestricted RPC endpoint can supply receive times
  for the Seen column and time sorting. Opt into
  auto-refresh at `/?live=1` or `/mempool?live=1`.
- **Network charts**: hashrate, difficulty, tx count, size, weight, reward and block time
  distribution over 25, 100 or 720 blocks, rendered as inline SVG. Use
  `/charts?blocks=100&end=2000000` for a window ending at a specific height.
  The histogram groups consecutive timestamp differences into 30-second bins,
  counts intervals of 10 minutes or longer together and reports backwards
  timestamps separately. Each line chart has an expandable per-block data
  table, and the selected window can be downloaded as CSV.
- **Network statistics**: `/stats` shows throughput, empty blocks, weight
  against the current limit, sampled fees and an estimate of mainnet supply.
  The fee chart samples up to 250 transactions from up to 25 non-empty blocks
  spaced evenly across the selected 25, 100 or 720 block window.
  `/mining?hashrate=10000` estimates solo block intervals and rewards.
- **Search**: enter a TXID, block height, block hash or UTC date such as
  `2024-02-29`. Search uses POST to keep the query and result out of the
  address bar. Failed searches preserve the query, explain what was wrong,
  offer recovery links and can hand a pasted address to the address inspector.
  Choose **Permalink** to open a bookmarkable URL.
- **Browsing**: move between transactions in the same block, share a block
  or transaction by QR code, and choose a light or dark theme. Internal links
  and forms carry `theme=light` or `theme=dark` between pages without cookies.
  Auto follows the system setting.
- **Verification tools**: inspect addresses, check key images, decode outputs,
  verify payments, print receipts and inspect raw transactions. Checks run on
  the server via POST. See [docs/tools.md](docs/tools.md).
- **Read-only API** under `/api/v1`, with an OpenAPI document at
  `/api/v1/openapi.json`. See [docs/api.md](docs/api.md).
- **Privacy and security by default**: no JavaScript, cookies, access logs or
  third-party browser requests, plus strict CSP and resource limits. See
  [docs/security.md](docs/security.md).
- **Node flexibility**: supports restricted and pruned nodes and optional
  failover to trusted RPC endpoints.

## Screenshots

Select a screenshot to open it at full size.

| Dark theme | Light theme |
| :--- | :--- |
| [![Hashrate, transaction count, block size and reward charts](assets/charts.png)](assets/charts.png) **Network charts** | [![Throughput, block weight, fee distribution and tail emission](assets/network.png)](assets/network.png) **Network statistics** |
| [![Ring member age distribution and output creation heights](assets/ring-members.png)](assets/ring-members.png) **Ring members** | [![Block reward split into newly issued XMR and transaction fees](assets/block.png)](assets/block.png) **Block rewards** |
| [![Histogram of observed block intervals against the two-minute target](assets/block-times.png)](assets/block-times.png) **Block times** | [![Transaction confirmation progress and estimated unlock time](assets/confirmations.png)](assets/confirmations.png) **Confirmation tracking** |
| [![Fee estimates by transaction weight and priority](assets/fees.png)](assets/fees.png) **Fee calculator** | [![Expected mining rewards and solo block interval at 10 kH/s](assets/mining.png)](assets/mining.png) **Mining calculator** |
| [![Address inspection, key image checks and output decoding forms](assets/tools.png)](assets/tools.png) **Verification tools** | [![Pending transactions sorted by fee rate with a hash prefix filter](assets/mempool.png)](assets/mempool.png) **Mempool** |

## Docs

- [Configuration](docs/configuration.md): environment variables, RPC modes, public mode
- [Docker](docs/docker.md): running, building and release tags
- [JSON API](docs/api.md)
- [Verification tools](docs/tools.md)
- [Security](docs/security.md)
- [Development](docs/development.md): tests, linting and benchmarks

## License

MIT, see [LICENSE](LICENSE).
