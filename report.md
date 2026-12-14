# monero-prism — Bugs and Gaps Report

## Scope and baseline

- Reviewed all Rust source under `src/`, the stylesheet, configuration, Dockerfile, and README.
- Baseline: `cargo test` passes (6 tests); `cargo clippy -- -D warnings` is clean.
- The crypto and pruned-transaction findings were additionally verified with a temporary test copy outside the repository (no project files were modified during the audit).
- Priority labels below are based on user-visible impact and the project's security/privacy claims.

---

## High-impact bugs

### 1. Alt blocks are always empty — wrong JSON field name

- **Where:** `src/rpc.rs:199`, `src/rpc.rs:761`
- **Problem:** `AltBlocksResult` expects a field named `blks`, but monerod returns `blks_hashes` for `COMMAND_RPC_GET_ALT_BLOCKS_HASHES`.
- **Effect:** Because the structs use `#[serde(default)]`, `blks` silently deserializes as an empty vector. `/altblocks` therefore always reports that no alternative blocks are known, even when they exist.
- **Fix:** Deserialize `blks_hashes` (or use `#[serde(rename = "blks_hashes")]`) and add a test using a real monerod response fixture.

### 2. `prove_payment` rejects valid single-destination subaddress transactions

- **Where:** `src/crypto.rs:663`
- **Problem:** The transaction key check only accepts `tx_key * G == tx_pubkey`.
- **Effect:** For a single-destination transfer to a subaddress, Monero sets the transaction public key to `tx_key * spend_public_key` (mirroring wallet2 `set_tx_key`). A correct transaction key is rejected with:
  `transaction key does not match this transaction's public key`.
- **Verification:** Reproduced with a synthetic transaction matching Monero's single-destination subaddress construction.
- **Fix:** Also accept `tx_key * address.public_spend == tx_pubkey`.

### 3. Subaddress "own view key" decoding does not work for real Monero subaddress transactions

- **Where:** `src/crypto.rs:525`, `src/design.rs:878`, `README.md:151`
- **Problem:** Documentation and tests claim a subaddress's own private view key (`a_i = a * b_i`) can decode subaddress outputs.
- **Effect:** Monero builds subaddress outputs with shared secret `s * A_i` and publishes `R = s * B_i` (or additional pubkey `s_i * B_i`). The account root view key `a` recovers this via `a * (s * B_i) = s * A_i`. The subaddress view key instead produces `a_i * (s * B_i) = s * a * b_i^2 * G`, which does not match.
- **Verification:** With the real single-subaddress tx shape, the root view key matches the output (`matched_count = 1`) while the subaddress view key returns `matched_count = 0`.
- **Why tests pass:** `make_tx_for_address` (`src/crypto.rs:916`) constructs a non-Monero transaction shape using `tx_pubkey = rG` instead of `r * B_i`, which makes the subaddress-view-key test pass only for that synthetic shape.
- **Fix:** Document that the account root private view key is required for subaddresses; update tests to cover real single-subaddress and multi-output additional-pubkey shapes.

### 4. Pruned transactions cannot be parsed at all

- **Where:** `src/crypto.rs:58`, `src/crypto.rs:81`, `src/chain.rs:324`
- **Problem:** `parse_tx_hex` tries a full `Transaction` and then a full-consumption `TransactionPrefix`.
- **Effect:** A monerod pruned transaction blob is the transaction prefix plus the non-prunable RingCT base, without the prunable proofs. Full `Transaction` decoding fails because the proofs are missing; the `TransactionPrefix` fallback then fails with `data not consumed entirely` because of the trailing RingCT base.
- **Verification:** A serialized transaction without the prunable section returns `Err("could not decode transaction data")`.
- **Consequences:**
  - On pruned nodes, `tx_detail` falls back to `minimal_tx_detail` with no inputs, outputs, extra fields, or ring lookup.
  - The README claim (`README.md:133`) that ring-member lookup is still attempted on pruned nodes is not met.
  - `minimal_tx_detail` also reports size `0` because it relies on `tx_size` (not present in monerod's `get_transactions` response) or `as_hex` (empty for pruned transactions).
- **Fix:** Support Monero's pruned format explicitly (parse prefix plus non-prunable RingCT base), or parse the prefix with a partial decoder and mark the rest unavailable.

### 5. RPC error mapping misclassifies daemon failures as 404 and misses unsupported/busy errors

- **Where:** `src/rpc.rs:425`–`440`
- **Problem:** Both error codes `-2` and `-5` are mapped to `RpcError::NotFound`.
- **Monero error codes:**
  - `-2` = `TOO_BIG_HEIGHT`
  - `-5` = `INTERNAL_ERROR`
  - `-9` = `CORE_BUSY`
  - `-11` = `UNSUPPORTED_RPC`
  - `-19` = `RESTRICTED`
- **Effect:**
  - All internal daemon errors (`-5`), including `get_info` returning a non-OK status via `on_get_info_json`, become "not found" 404 pages instead of 502/503.
  - `-11`, `-19`, and `-9` become generic 502s instead of unsupported/busy 503s.
  - The `"can't get"` substring rule also matches unrelated internal messages such as `"can't produce valid response"`.
  - Only `-2` (`TOO_BIG_HEIGHT`) mapping to not-found is intentional/accidental for height lookups.
- **Caveat for the fix:** Monerod also uses `-5` with `"can't get block by hash"` for unknown block hashes, so the not-found classification needs to be narrow/message-specific instead of a blanket code check.

---

## Medium-impact bugs and gaps

### 6. Restricted RPC mempool receive times are treated as valid when they are zero

- **Where:** `src/chain.rs:448`–`465`, `src/design.rs:755`, `src/views.rs:184`
- **Problem:** Monerod zeroes `receive_time` when `include_sensitive=false` (restricted RPC), so `/get_transactions` serializes `received_timestamp: 0` for in-pool transactions. The code checks only `is_some()`.
- **Effect:**
  - `received_time_available` becomes `true`, suppressing the "Receive times are not exposed" notice.
  - UI ages display `—` for every transaction.
  - "Seen" sorting collapses to timestamp `0`.
  - The API exposes `received_timestamp: 0` and a bogus `age_seconds = now - 0`.
- **Fix:** Treat timestamp `0` as unavailable (`filter(|&t| t > 0)`).

### 7. Mempool hash-list failure is silently swallowed

- **Where:** `src/chain.rs:404`
- **Problem:** A failure from `/get_transaction_pool_hashes` is replaced with an empty vector.
- **Effect:** If pool stats succeed with `txs_total > 0`, the page displays "The mempool is empty." with no warning. API output is similarly misleading.
- **Fix:** Return a warning/error while still showing stats, as is done for transaction-detail failures.

### 8. `fetched_txs` has conflicting meanings and corrupts UI/API reporting

- **Where:** `src/chain.rs:540`, `src/design.rs:744`, `src/design.rs:750`, `src/api.rs:287`
- **Problem:** `fetched_txs` is set to `txs.len()` after filtering.
- **Effect:**
  - The UI reports "showing {filtered_count} of {all_hashes} hashes".
  - The truncation warning says "Showing the first {filtered_count} transactions" even though up to 250 transactions were fetched.
  - The API overwrites `fetched_txs` with the post-`limit` count.
- **Fix:** Track `fetched` (pre-filter/pre-limit) and `returned`/`matched` separately.

### 9. Health endpoint and Docker healthcheck semantics are inconsistent

- **Where:** `src/api.rs:373`, `src/main.rs:154`, `Dockerfile:28`
- **Problems:**
  - `/health` always returns HTTP 200 with `"status": "ok"` even when `daemon_ok` is `false`.
  - The Docker healthcheck only checks for `200`, so a connection-refused daemon is reported as healthy.
  - Conversely, a hanging or slow daemon trips the healthcheck's 3-second read timeout and is reported unhealthy.
  - `/health` is behind the global concurrency semaphore and waits on `get_info` (connect timeout 5s, RPC timeout 20s) plus any optional extra-endpoint probe. It can therefore fail under load or because an optional endpoint is slow, rather than reflecting process liveness.
  - `unrestricted_available` is true whenever the extra endpoint is configured, even if the probe fails.
- **Fix:** Separate liveness from daemon readiness; document whether Docker should mark unhealthy when the daemon is down; exclude health checks from the concurrency guard or give them a tight dedicated timeout.

### 10. `short_hash` can panic and abort the server on UTF-8 input

- **Where:** `src/format.rs:142`, `Cargo.toml:26`, call sites in `src/design.rs` (e.g. lines 180, 374, 395, 710, 790, 848)
- **Problem:** `short_hash` slices by byte index (`&s[..10]`, `&s[s.len() - 6..]`) after checking only byte length.
- **Effect:** Hash strings originate from daemon responses. A malformed or compromised remote node returning a multibyte UTF-8 string in a hash field causes a panic. The release profile uses `panic = "abort"`, so this terminates the whole explorer process.
- **Fix:** Truncate on character boundaries, or validate that hashes are ASCII/hex before display.

### 11. API error contract is not consistently JSON

- **Where:** `src/main.rs:130`, `src/api.rs:14`, `src/design.rs:1112`, `src/design.rs:1132`
- **Problems:**
  - Unknown `/api/v1/...` paths hit the HTML fallback and return an HTML 404.
  - Method mismatches, body-limit rejections, and `Query`/`Path` extractor rejections return Axum's default plain-text errors rather than `{ "error": { "code": ..., "message": ... } }`.
  - This contradicts `README.md:168` and the `/api` docs page.
  - Invalid `sort`/`order` query values are silently normalized (`src/api.rs:281`, `src/chain.rs:503`) despite the README's "strict validation" claim.
- **Fix:** Add API-specific fallbacks/error handling for all rejection types and validate `sort`/`order`/`q` strictly when documented.

### 12. Legacy/UI data bugs

- **Input amounts:** Non-coinbase inputs are hardcoded as `"encrypted (RingCT)"` at `src/design.rs:548`, ignoring `input.amount_atomic`; pre-RingCT transactions with plaintext amounts are shown incorrectly.
- **Raw-tx inspector:** `src/design.rs:477` displays "mempool" when `block_height` is `None`, which also happens for locally inspected raw transactions that are explicitly not checked against the chain.
- **V1 fees:** `src/crypto.rs:171` only reads `rct_signatures.sig`; the monero crate decodes version-1 transactions with `sig: None`, so all v1 transaction fees are missing instead of being computed from inputs minus outputs.
- **Weight:** `TxDetail.weight` is always `None`.
- **`tx_size` field:** `src/rpc.rs:150` defines `tx_size`, but monerod's `get_transactions` entry does not return that field. Pruned/minimal transaction sizes report `0`.
- **Block size:** Monerod sets `block_header.block_size` equal to block weight. The explorer labels it "Size" in block lists/pages, while the actual serialized size (`raw_size_bytes`) is computed but unused.

### 13. Secrets handling falls short of the zeroization claim

- **Where:** `src/handlers.rs:473`, `src/handlers.rs:541`, `src/handlers.rs:569`, `src/crypto.rs:450`, `src/crypto.rs:640`, `README.md:145`
- **Problem:** Only the form `String` fields are zeroized.
- **Remaining copies:** `clean_hex` Strings, hex-decoded `Vec<u8>`, `Vec<PrivateKey>`, `PrivateKey`/`ViewPair`/`KeyGenerator` copies, and the HTTP request body buffer are not zeroized.
- **Effect:** The README claim that input key buffers are zeroized is stronger than what is implemented. This is defense-in-depth, not a direct exposure bug, but should be documented accurately or addressed (enable zeroize support where available, use zeroizing wrappers for intermediate buffers).

### 14. RPC response-size cap can be bypassed with chunked responses

- **Where:** `src/rpc.rs:387`–`403`
- **Problem:** The 64 MiB limit is checked early only when `Content-Length` is present. Otherwise `resp.bytes().await` buffers the full body before checking `bytes.len() > MAX_RESPONSE_BYTES`.
- **Effect:** A misbehaving remote daemon can force very large memory allocation.
- **Fix:** Stream the body with a running byte limit and abort once exceeded.

### 15. Cache and performance gaps

- **No single-flight/coalescing:** A cold homepage runs `network_view` and `blocks_page` concurrently (`src/handlers.rs:105`) and both call `get_info`, duplicating upstream RPC work. Concurrent clients amplify cold-cache RPC load.
- **Extra endpoint negative caching:** `get_info_extra` (`src/rpc.rs:497`) caches only success. If an optional unrestricted endpoint is configured but unreachable, every page/health request waits for connect timeout (5s) or RPC timeout (20s) before falling back.
- **Sequential alt-block headers:** `src/chain.rs:591` fetches up to 50 alternate headers sequentially and silently drops failures; if header lookups fail, the page can show "No alternative blocks" even when hashes were returned.
- **Sequential `get_outs` chunks:** `src/rpc.rs:718` makes up to 41 sequential HTTP calls for maximum-size ring index sets.
- **Per-output key generator recomputation:** `src/crypto.rs:564` recomputes `KeyGenerator::from_key` inside the output loop in `decode_outputs` instead of hoisting it outside.

### 16. Smaller compatibility and UX gaps

- **Ring lookup error reporting:** `get_outs` rejects more than 4096 indices as `InvalidData`; `tx_detail` maps every lookup failure to "Ring member lookup is unavailable on this node" (`src/chain.rs:345`), hiding tx-size and transient-error causes.
- **Additional pubkey matching:** `src/crypto.rs:567` and `src/crypto.rs:698` require `additional.len() == outputs.len()`, while the monero crate supports per-index availability. `prove_payment` also requires all additional transaction keys even when proving a standard-address output in a mixed transaction.
- **Plain/coinbase decode:** `decode_outputs` and `prove_payment` require a transaction public key even for plain v1 or coinbase transactions; coinbase decoding fails with "transaction has no public key".
- **`MONERO_PRISM_DISABLE_TOOLS=1`:** Routes stay registered and form bodies are parsed before the handler's early return. The README says tool routes are removed.
- **Dead helper:** `network_name_opt` (`src/handlers.rs:65`) always returns `None`, so form-rejection error pages lose the network badge.
- **Config validation:** Most numeric env vars accept `0` and silently clamp it; a huge `MONERO_PRISM_CACHE_MIB` overflows `usize` multiplication under `overflow-checks = true` (`src/config.rs:137`); `env_opt` trims RPC passwords, which corrupts passwords with leading/trailing whitespace.
- **Mempool fetch/filter scope:** Only the first 250 pool hashes are fetched before filtering and sorting, so a hash-prefix filter matching transaction #251+ is invisible. The UI discloses this only when `truncated`; API docs do not mention it.
- **`get_outs` request omits `amount`:** Requests send only `index`; this works for RingCT outputs (`amount = 0`) but may not resolve any legacy nonzero-amount output ring members.

---

## Test coverage gaps

- Existing tests cover only 6 cases: synthetic crypto decode/proof checks and formatting/hex helpers.
- No tests cover:
  - RPC JSON deserialization/field names (would have caught the alt-blocks `blks_hashes` mismatch).
  - Monero JSON-RPC error codes and status mapping.
  - Pruned transaction parsing.
  - Real Monero subaddress transaction shapes (single-destination and additional-pubkey multi-output forms).
  - Restricted-RPC zero receive timestamps.
  - API status codes and error response shapes.
  - Cache eviction/accounting and concurrent cache misses.
  - `short_hash` UTF-8 behavior and HTML escaping.
  - Tool-disabled routes and form-size limits.
- Recommended: add recorded monerod JSON fixtures and integration tests for handlers/API, plus crypto tests constructed according to Monero transaction construction rules rather than the current synthetic fixtures.
