# JSON API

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
1 XMR = 1,000,000,000,000 Piconero. No secret-bearing verification endpoint
exists in the API by design.
