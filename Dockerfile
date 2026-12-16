# syntax=docker/dockerfile:1

# --- Front end -----------------------------------------------------------------
FROM node:22-bookworm-slim AS web
WORKDIR /app/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY frontend/ ./
RUN npm run build

# --- Back end ------------------------------------------------------------------
FROM rust:1-bookworm AS api
WORKDIR /app/backend
COPY backend/ ./
RUN cargo build --release --locked --bin iceplot

# --- Runtime -------------------------------------------------------------------
FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home /srv/iceplot iceplot \
 && mkdir -p /srv/iceplot/data /srv/iceplot/cache \
 && chown -R iceplot /srv/iceplot
COPY --from=api /app/backend/target/release/iceplot /usr/local/bin/iceplot
COPY --from=web /app/frontend/dist /srv/iceplot/web
USER iceplot
WORKDIR /srv/iceplot
# Statistics live in PostgreSQL: set DATABASE_URL. The data volume holds accounts.
ENV ICEPLOT_ADDR=0.0.0.0:8080 \
    ICEPLOT_DB=/srv/iceplot/data/accounts.sqlite3 \
    ICEPLOT_STATIC_DIR=/srv/iceplot/web \
    ICEPLOT_CACHE_DIR=/srv/iceplot/cache
VOLUME ["/srv/iceplot/data", "/srv/iceplot/cache"]
EXPOSE 8080
# Orchestrators should probe GET /api/health (it fails while the database is down).
CMD ["iceplot", "serve"]
