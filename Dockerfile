# syntax=docker/dockerfile:1.7

# Stage 1: Build shared Svelte 5 frontend (apps/web)
FROM node:20-alpine AS web-builder
WORKDIR /web
RUN corepack enable && corepack prepare pnpm@9.15.4 --activate
COPY pnpm-workspace.yaml pnpm-lock.yaml package.json ./
COPY apps/web/package.json ./apps/web/package.json
COPY apps/desktop/package.json ./apps/desktop/package.json
COPY extensions/browser-connector/package.json ./extensions/browser-connector/package.json
RUN pnpm install --frozen-lockfile
COPY apps/web ./apps/web
RUN pnpm --filter @sitasia/web build

# Stage 2: Build Rust server binary (release)
FROM rust:1.85-bookworm AS rust-builder
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY apps/server ./apps/server
COPY apps/desktop/src-tauri ./apps/desktop/src-tauri
RUN cargo build --release --bin sitasia-server

# Stage 3: Minimal runtime image
FROM debian:bookworm-slim AS runtime
RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates curl && \
    rm -rf /var/lib/apt/lists/* && \
    groupadd --system --gid 1001 sitasia && \
    useradd --system --uid 1001 --gid sitasia --home-dir /app --create-home sitasia && \
    mkdir -p /data/blobs /app/static && \
    chown -R sitasia:sitasia /data /app

WORKDIR /app
COPY --from=rust-builder /build/target/release/sitasia-server /usr/local/bin/sitasia-server
COPY --from=web-builder /web/apps/web/dist /app/static

USER sitasia
ENV SITASIA_PORT=8080 \
    LOCAL_STORAGE_PATH=/data/blobs \
    STATIC_DIR=/app/static

EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${SITASIA_PORT}/api/v1/health" || exit 1

CMD ["/usr/local/bin/sitasia-server"]
