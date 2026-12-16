# Read-only API

Base path `/api/v1`, plain JSON, conventional status codes, errors shaped as
`{"error":{"code":"...","message":"..."}}`. Docs and live deployment state are
rendered at `/api`. Download the OpenAPI 3.1 document at
`/api/v1/openapi.json`. The CSV endpoint returns JSON on errors.

- `GET /api/v1/height` (zero-based tip height, hash and network)
- `GET /api/v1/capabilities` (tools, mempool timing, page size and chart windows)
- `GET /api/v1/networkinfo` (unavailable fee and pool statistics are `null`;
  peer and connection counts are omitted on restricted nodes. Public mode
  omits local-node fields.)
- `GET /api/v1/feeestimate`
- `GET /api/v1/fees?weight=1500` (weight 1 to 2,000,000, default 1500).
  Each priority includes a rate per weight unit and a total rounded up
  to the node's quantization mask.
- `GET /api/v1/emission` (mainnet tail status, estimated issued XMR and
  target daily issuance). Exact subsidy and fee totals for the latest 25
  blocks are `null` in public mode or when the node cannot provide them.
  The supply estimate assumes 0.6 XMR per block since height 2,641,623.
  It ignores block weight penalties and cannot measure lost coins.
- `GET /api/v1/stats?blocks=100&end=2000000` (transactions, empty blocks,
  difficulty change, gross rewards and current weight limit). Throughput
  excludes transactions in the first block because its preceding interval
  is outside the window. It is `null` without positive elapsed time.
- `GET /api/v1/charts?blocks=100&end=2000000` (summary and per-block points,
  oldest first). Missing or backwards intervals are `null`.
- `GET /api/v1/blocks.csv?blocks=100&end=2000000` (height, Unix timestamp,
  difficulty, transaction count, size, weight and XMR reward). For CSV,
  charts and stats, `blocks` accepts 25, 100 or 720 and defaults to 100.
  `end` is inclusive and defaults to the tip. Windows stop at genesis.
- `GET /api/v1/blocks?page=&limit=` (limit ≤ 50)
- `GET /api/v1/blocks/{start}/{end}` (≤ 100 blocks)
- `GET /api/v1/block/{height-or-hash}`
- `GET /api/v1/tx/{hash}`
- `GET /api/v1/tx/{hash}/status` (pool status, block height, confirmations
  and double-spend flag, without a ring lookup)
- `GET /api/v1/tx/{hash}/rings` (ring indices, members and ages in blocks
  at inclusion for each non-miner input; check `available` and `note`)
- `GET /api/v1/transactions?page=&limit=&offset=` (block at `tip - page`,
  limit ≤ 50). To continue within that block, replace `page` with
  `height=<block_height>` and set `offset` to `next_offset` until it is `null`.
- `GET /api/v1/rawblock/{height-or-hash}`
- `GET /api/v1/rawtransaction/{hash}` (`503` if pruned data unavailable)
- `GET /api/v1/mempool?page=&sort=&order=&q=&limit=` (sort: `fee_rate`, `fee`, `size`,
  `time`; order: `asc`, `desc`; limit ≤ 250). The hexadecimal prefix `q`
  applies to the whole hash list. `page` starts at 0. `limit` sets the page
  size (1–250, default 250). Keep it fixed and increment `page` while
  `has_more` is true. The pool can change between requests.

  `matched_hashes` counts all matches. Only the first 2,000 (`loaded_hashes`)
  are requested. If `truncated` is true, narrow `q` to see more.
  `fetched_txs` counts returned records, including any that have since been
  mined. Prism sorts the remaining `pending_txs` before pagination. `pages`
  counts those pages and `returned_txs` counts rows on this page.
  `stats.fee_atomic` and `stats.fee_xmr` cover the entire pool.
  Undecodable fees are `null`. Partial data gives `null` for full size and
  fee rates. Unknown values sort last in either direction.
  Missing receive times are `null`. Prism prefers the unrestricted endpoint
  for receive times when available. With `MONERO_PRISM_HIDE_MEMPOOL_TIMES=1` (or
  public mode), receive-time fields and the pool `oldest` field are omitted and
  `sort=time` returns `400`. Check `warning` for incomplete results.
- `GET /api/v1/search/{query}` accepts heights, hashes, UTC dates and UTC
  timestamps. A date like `2024-02-29` finds a block on that day near midnight.
  A timestamp like `2024-02-29T12:30:00Z` finds a nearby block. Miner timestamps
  can go backwards, so time searches are approximate.
- `GET /api/v1/version`
- `GET /health` (503 when RPC readiness fails; public mode returns only
  `status`, `daemon_ok` and `network`. Readiness checks RPC availability,
  not whether the daemon has finished syncing.)
- `GET /live` (process liveness, independent of RPC)

Amounts use integer strings in Piconero and decimal strings in XMR.
1 XMR = 1,000,000,000,000 Piconero. No secret-bearing verification endpoint
exists in the API by design.
