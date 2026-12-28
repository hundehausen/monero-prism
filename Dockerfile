# syntax=docker/dockerfile:1

FROM rust:1.100.1-alpine3.25@sha256:1906bb6dd3d6de828a5b0707f06fb35c1f1de4e79c3bceb0193df54e7caa6d32 AS builder

RUN apk add --no-cache build-base musl-dev

WORKDIR /build

COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY static ./static
COPY assets/icon.svg ./assets/icon.svg

RUN cargo build --release --locked --bin monero-prism

FROM scratch

COPY --from=builder /build/target/release/monero-prism /monero-prism

USER 65532:65532
EXPOSE 8082

# Bind to all interfaces inside the container. Publish it on localhost in
# production and put a TLS reverse proxy (or Tor) in front of it.
ENV MONERO_PRISM_BIND=0.0.0.0:8082

ENTRYPOINT ["/monero-prism"]
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/monero-prism", "healthcheck"]
