# syntax=docker/dockerfile:1

ARG RUST_VERSION=1.89

# Match the Node runtime's libc; the floating slim tag may use a newer Debian.
FROM rust:${RUST_VERSION}-slim-bookworm AS builder
WORKDIR /app

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libssl-dev ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY . .
# The operator still selects the admitted catalog and exact WASM digest.
RUN cargo build --release --locked -p pitgun-verifier --features pitgun-racing-simulator/signed-power-units-v1

FROM node:22-bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home --uid 10001 appuser \
    && mkdir -p /opt/pitgun/policies /opt/pitgun/catalogs/racing/v1.0.0 /opt/pitgun/catalogs/racing/v1.2.0 /opt/pitgun/catalogs/racing/v1.3.0 /opt/pitgun/catalogs/racing/v1.5.0 /opt/pitgun/catalogs/racing/v1.6.0 /opt/pitgun/catalogs/racing/v1.8.0 \
    && chown -R appuser:appuser /opt/pitgun

COPY --from=builder /app/target/release/pitgun-verifier /usr/local/bin/pitgun-verifier
COPY --from=builder /app/services/pitgun-verifier/wasm-service-replay.mjs /opt/pitgun/replay/wasm-service-replay.mjs
COPY --from=builder /app/services/pitgun-verifier/wasm-service-replay-compact.mjs /opt/pitgun/replay/wasm-service-replay-compact.mjs
COPY --from=builder /app/policies/gametuning.v1.yaml /opt/pitgun/policies/gametuning.v1.yaml
COPY --from=builder /app/catalogs/racing/v1.0.0 /opt/pitgun/catalogs/racing/v1.0.0
COPY --from=builder /app/catalogs/racing/v1.2.0 /opt/pitgun/catalogs/racing/v1.2.0
COPY --from=builder /app/catalogs/racing/v1.3.0 /opt/pitgun/catalogs/racing/v1.3.0
COPY --from=builder /app/catalogs/racing/v1.5.0 /opt/pitgun/catalogs/racing/v1.5.0
COPY --from=builder /app/catalogs/racing/v1.6.0 /opt/pitgun/catalogs/racing/v1.6.0
COPY --from=builder /app/catalogs/racing/v1.7.0 /opt/pitgun/catalogs/racing/v1.7.0
COPY --from=builder /app/catalogs/racing/v1.8.0 /opt/pitgun/catalogs/racing/v1.8.0
COPY --from=builder /app/catalogs/racing/v1.8.1 /opt/pitgun/catalogs/racing/v1.8.1
COPY --from=builder /app/catalogs/racing/v1.10.7 /opt/pitgun/catalogs/racing/v1.10.7
COPY --from=builder /app/catalogs/racing/v1.11.0 /opt/pitgun/catalogs/racing/v1.11.0

ENV PITGUN_VERIFIER_BIND=0.0.0.0:8080 \
    PITGUN_TUNING_POLICY_PATH=/opt/pitgun/policies/gametuning.v1.yaml \
    PITGUN_RACING_MODEL_VERSION=1.0.0 \
    PITGUN_RACING_CATALOG_RELEASE_DIR=/opt/pitgun/catalogs/racing/v1.0.0 \
    PITGUN_RACING_ATTEMPT_MODEL_VERSION=0.14.0 \
    PITGUN_RACING_ATTEMPT_CATALOG_RELEASE_DIR=/opt/pitgun/catalogs/racing/v1.8.0 \
    PITGUN_VERIFIER_MAX_CONCURRENT_REPLAYS=2

EXPOSE 8080

USER appuser

ENTRYPOINT ["/usr/local/bin/pitgun-verifier"]
