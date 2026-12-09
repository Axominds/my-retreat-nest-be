# syntax=docker/dockerfile:1

# Stage 1: build the Axum application and the migration CLI
FROM rust:1.97-bookworm AS builder

WORKDIR /app

RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake libclang-dev pkg-config libssl-dev \
    && rm -rf /var/lib/apt/lists/*

COPY . .

RUN cargo build --release --workspace

# Stage 2: minimal runtime image
FROM debian:bookworm-slim

WORKDIR /app

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libssl3 curl \
    && rm -rf /var/lib/apt/lists/* \
    && mkdir -p /app/uploads

COPY --from=builder /app/target/release/my_retreat_nest /app/my_retreat_nest
COPY --from=builder /app/target/release/migration /app/migration
COPY --from=builder /app/target/release/create_admin /app/create_admin

EXPOSE 8000

CMD ["/app/my_retreat_nest"]
