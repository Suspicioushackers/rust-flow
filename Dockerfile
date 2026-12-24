FROM rust:1.95-slim AS builder

WORKDIR /app

COPY Cargo.toml Cargo.lock* ./
RUN mkdir -p src \
    && echo "fn main() {}" > src/main.rs \
    && CARGO_BUILD_JOBS=2 cargo build --release \
    && rm -rf src

COPY src ./src
COPY web ./web
RUN touch src/main.rs \
    && CARGO_BUILD_JOBS=2 cargo build --release

FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --no-create-home --uid 10001 appuser

WORKDIR /app

COPY --from=builder /app/target/release/rust-flow /app/rust-flow
COPY --from=builder /app/web /app/web

USER appuser

ENV PORT=8080
EXPOSE 8080

CMD ["/app/rust-flow"]
