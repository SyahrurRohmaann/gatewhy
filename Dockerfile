# syntax=docker/dockerfile:1
# Gatewhy — multi-stage build (roadmap Tahap 1 poin 10).
# Build context: repository root. Example:
#   docker build -t gatewhy .
#   docker run --rm -p 127.0.0.1:8080:8080 \
#     -v "$PWD/config.toml:/etc/gatewhy/config.toml:ro" \
#     -e GATEWAY_KEY=... -e UPSTREAM_KEY_1=... gatewhy
# The binary writes nothing to disk (logs to stderr only), so the
# container runs fine on a read-only root filesystem as non-root.

FROM rust:1.98-slim-bookworm AS build
WORKDIR /src
COPY gateway/Cargo.toml gateway/Cargo.lock ./
COPY gateway/src ./src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked \
    && cp target/release/gateway /gateway

FROM debian:bookworm-slim AS runtime
RUN groupadd --system gatewhy \
    && useradd --system --gid gatewhy --uid 10001 gatewhy \
    && apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /gateway /usr/local/bin/gateway
USER gatewhy
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/gateway"]
# Operator mounts the real config (read-only); secrets via env:VAR refs.
CMD ["/etc/gatewhy/config.toml"]
