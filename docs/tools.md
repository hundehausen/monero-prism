# Verification tools

Because monero-prism ships zero JavaScript, the verification tools run in Rust
on the explorer server. `GET /tools` displays the forms. All checks use
HTML form submissions via POST.

## Handling of secrets

- Keys are accepted only via **POST form bodies**, never URL query parameters.
- Tool responses are `Cache-Control: no-store`; submitted keys are never
  logged, cached, stored or echoed back into the page.
- The explorer wipes the submitted key strings, normalized hex, decoded bytes
  and parsed secret-key storage on drop, including cancelled requests. HTTP
  and form parser buffers, temporary copies and library internals may remain
  in memory.
- `MONERO_PRISM_DISABLE_TOOLS=1` removes all tool routes, forms and links.
  Public mode defaults to this setting. An explicit `0` enables all tools.
- Only a private view key or a transaction private key is ever requested.
  Never enter a seed, mnemonic, or private spend key.
- Invalid submissions stay on the tools page with a field-specific inline error.
  Non-secret fields keep their values and the invalid field receives focus.
  Private view keys and transaction keys are always cleared and never refilled.

## Inspect address

Prism checks the address checksum on the explorer server and displays the
network, address type, public keys and integrated payment ID when present.
It does not send the address to the daemon.

## Check key image

Submit a 64-character hexadecimal key image. Prism sends it to the node's
`is_key_image_spent` endpoint. The node can report a confirmed spend, a pool
spend, or no known spend. This check does not establish ownership.

## Decode outputs

Both output decoding and payment verification check the returned transaction
against the requested ID. For pruned RingCT data, Prism needs the hash of the
omitted proof as well as the prefix and RingCT base. Insufficient data or an
ID mismatch stops the check. The node still supplies chain and pool status.

Address + private view key → owned outputs and amounts. For a subaddress, use
the account's root private view key. The explorer checks the main transaction
public key and any additional key for each output. If a matched amount cannot
be verified, the page labels the total as a subtotal. Legacy amounts and miner
rewards are public.

## Prove / check payment

Recipient address + transaction key → verified amount and confirmation status.
Prism checks the tx key against the transaction public key, derives output keys
for the recipient address, decrypts matched RingCT amounts and verifies each
against its commitment. For an integrated address the encrypted short payment ID
must also match. A main key can prove standard outputs in a mixed transaction;
to check additional outputs, append one 64-character hex key per additional
public key in order. A match in the mempool does not imply confirmation.

Print a successful check or save it as a PDF from the browser. The receipt
includes the check time, address, transaction hash, amounts and confirmation
status. Prism estimates missing confirmation counts from the block height and
current tip when possible. Otherwise the receipt shows "Unknown". It records
a server-side result and contains no private key.

## Inspect raw transaction

Decode any signed raw transaction hex locally on the server, without checking it
against the chain. Capped at 2 MiB.
