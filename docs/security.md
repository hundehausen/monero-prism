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

See also [public deployments](configuration.md#public-deployments) and
[verification tools](tools.md).
