# Security posture

- Zero unsafe code (`#![forbid(unsafe_code)]`), zero JavaScript, zero cookies.
- CSP: `default-src 'none'; style-src 'self'; img-src 'self'; form-action
  'self'; base-uri 'none'; frame-ancestors 'none'`.
- `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`,
  `X-Frame-Options: DENY`, restrictive `Permissions-Policy`, COOP/CORP.
- No access logging (startup lines only), no IP tracking, no analytics, no
  external resource loads.
- Global request concurrency and RPC concurrency semaphores, per-request and
  per-RPC deadlines, form size caps, checked release arithmetic
  (`overflow-checks = true`), bounded in-memory cache.
- Templates escape values at compile time via Maud.
- Plain HTTP only; terminate TLS in a reverse proxy (Caddy/Traefik/nginx) or
  publish as a Tor hidden service.

The search bar submits `POST /search` and renders the result there without a
redirect. Failed searches stay on `/search` with the query prefilled in the
form and recovery actions. The query stays out of the address bar and HTTP
request target. The explorer and its RPC nodes still see lookups. A reverse
proxy can read request bodies, and browsers may retain submitted forms.
Following links from the result uses ordinary URLs. Permalinks and live
transaction tracking put the identifier in the address bar. Existing
`GET /search?q=...` links still redirect to the block or transaction.
`/instance` describes these limits.

See also [public deployments](configuration.md#public-deployments) and
[verification tools](tools.md).
