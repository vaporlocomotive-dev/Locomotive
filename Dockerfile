# Stage 1: Build React SPA
FROM node:24-slim@sha256:57701ab7c5e907b8a28c043c4ae5dad66156fc2016bc05602f07d688cf2c0202 AS frontend-builder
WORKDIR /app/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

# Stage 2: Build Rust Axum backend
FROM rust:1-slim-bookworm@sha256:47145dcd375f5f2a29b245a79009b5a341c6001cf42e9bff5f5e5ab9f4abf16a AS backend-builder
WORKDIR /app/backend
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release && rm -rf src
COPY backend/src ./src
RUN touch src/main.rs && cargo build --release

# Stage 3: Minimal runtime
FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c AS runtime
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
