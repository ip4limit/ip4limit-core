# Build a static musl binary with the stable Rust toolchain required by Cargo.toml.
FROM rust:1.86-alpine AS builder

RUN apk add --no-cache musl-dev

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY benches ./benches

RUN cargo build --locked --release

# Keep the runtime image to only the application binary.
FROM scratch

COPY --from=builder /app/target/release/ip4limit /ip4limit

USER 65532:65532
EXPOSE 3000
STOPSIGNAL SIGTERM

ENTRYPOINT ["/ip4limit"]
