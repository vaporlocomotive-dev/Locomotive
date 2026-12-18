# Stage 1: Build React SPA
FROM node:24-slim AS frontend-builder
WORKDIR /app/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

# Stage 2: Build Rust Axum backend
FROM rust:1-slim-bookworm AS backend-builder
WORKDIR /app/backend
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release && rm -rf src
COPY backend/src ./src
RUN touch src/main.rs && cargo build --release

# Stage 3: Minimal runtime
FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
RUN useradd -m -u 10001 app && mkdir -p /data /app/frontend && chown -R app:app /data /app

WORKDIR /app
COPY --from=backend-builder /app/backend/target/release/steam-metacritic-backend /app/steam-metacritic-backend
COPY --from=frontend-builder /app/frontend/dist /app/frontend/dist

USER app
ENV BIND_ADDR=0.0.0.0
ENV PORT=3001
ENV DATABASE_PATH=/data/cache.db
ENV FRONTEND_DIST_DIR=/app/frontend/dist
ENV PUBLIC_URL=http://localhost:3001

EXPOSE 3001
VOLUME ["/data"]

CMD ["/app/steam-metacritic-backend"]
