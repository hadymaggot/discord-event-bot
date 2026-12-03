# Multi-stage build: compile both binaries (bot & web) in the builder stage, then copy
# only the resulting binaries into a minimal runtime image that runs as a non-root user.

FROM rust:1-slim AS builder
WORKDIR /app

# build-essential: some transitive dependencies (e.g. `ring`, used by rustls) need a C
# compiler to build a small part of their code.
RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential pkg-config ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml ./
COPY crates ./crates

RUN cargo build --release -p bot -p web

FROM debian:trixie-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --no-create-home --shell /usr/sbin/nologin eventbot

WORKDIR /app
COPY --from=builder /app/target/release/bot /app/bot
COPY --from=builder /app/target/release/web /app/web

USER eventbot

# The actual entrypoint is set via each service's `command:` in docker-compose.yml
# (the same image is used for both the `bot` and `web` services).
CMD ["/app/bot"]
