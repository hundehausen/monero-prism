# Verification tools

Because monero-prism ships zero JavaScript, the verification tools run in Rust
on the explorer server. They are HTML-only and POST-only.

## Handling of secrets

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

## Decode outputs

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

## Inspect raw transaction

Decode any signed raw transaction hex locally on the server, without checking it
against the chain. Capped at 2 MiB.
