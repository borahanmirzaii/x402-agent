FROM rust:1.84-slim AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
COPY examples/ examples/
RUN cargo build --release --bin x402-data-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/x402-data-server /usr/local/bin/
ENV PORT=8080
EXPOSE 8080
CMD ["x402-data-server", "--port", "8080"]
