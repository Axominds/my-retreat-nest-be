# syntax=docker/dockerfile:1

# Stage 1: build the Axum application and the migration CLI
FROM rust:1.97-bookworm AS builder

WORKDIR /app

COPY . .

# Cache the cargo registry and the target directory across builds so source
# edits only recompile workspace crates. Files written to a cache mount do not
# persist into the image, so the binaries are copied to /out in the same step.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    cargo build --release --workspace --locked \
    && mkdir -p /out \
    && cp target/release/my_retreat_nest target/release/migration target/release/create_admin /out/

# Stage 2: minimal runtime image
FROM debian:bookworm-slim

WORKDIR /app

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && mkdir -p /app/uploads

COPY --from=builder /out/my_retreat_nest /app/my_retreat_nest
COPY --from=builder /out/migration /app/migration
COPY --from=builder /out/create_admin /app/create_admin

EXPOSE 8000

CMD ["/app/my_retreat_nest"]
