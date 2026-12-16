# Docker

Images are published for `linux/amd64` and `linux/arm64` on GitHub Container
Registry. `:latest` tracks the latest stable release; prereleases never update
it. Pin the version you deploy, for example `:0.3.2` once published.

Replace the example URL with a restricted RPC endpoint reachable from the
container. If your node uses `--rpc-login`, export `MONEROD_RPC_USER` and
`MONEROD_RPC_PASSWORD` first. See [configuration](configuration.md).

```bash
export MONEROD_RESTRICTED_URL=http://monerod.example:18089

docker run --rm -p 127.0.0.1:8082:8082 \
  --read-only --cap-drop ALL --security-opt no-new-privileges \
  --memory 256m --pids-limit 64 \
  -e MONEROD_RESTRICTED_URL \
  -e MONEROD_RPC_USER -e MONEROD_RPC_PASSWORD -e MONEROD_RPC_AUTH \
  ghcr.io/hundehausen/monero-prism:0.3.2
```

For a daemon on the Docker host, either use `--network host` and bind
`127.0.0.1:8082`, or point at the host/LAN address from inside the container.

The image is `scratch` with a single static binary, runs as UID/GID `65532`, and
needs no writable filesystem. It has a built-in `HEALTHCHECK` implemented by the
binary (`monero-prism healthcheck`). Docker checks process liveness at `/live`;
use `/health` for daemon readiness.

## Build from source

```bash
docker build -t monero-prism .
docker buildx build --platform linux/amd64,linux/arm64 -t monero-prism .
```

## Release tags

Pushing a SemVer tag with or without a leading `v` publishes both architectures
under one image tag. Prerelease tags keep their suffix. For build metadata,
`1.2.3-rc.1+build.5` becomes `1.2.3-rc.1_build.5` in the image tag. The OCI
version label keeps the full SemVer string.
