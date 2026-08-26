# ip4limit

A minimal, high-performance IPv4 rate limiter written in Rust.

`ip4limit` exposes an Axum endpoint backed by an in-memory fixed-window limiter. A trusted backend supplies the client IPv4 address in the URL path. `/health` bypasses the limiter.

The source is split into three small areas:

- `controllers`: HTTP routing and responses
- `services`: independently testable and benchmarkable limiter logic
- `models`: configuration and shared application state

## Build

Stable Rust 1.86 or newer is required.

```sh
cargo build --release
```

## Run

`LIMIT` and `INTERVAL` are required. `PORT` defaults to `3000`.

```sh
LIMIT=100 INTERVAL=60 PORT=3000 cargo run --release
```

### Docker

Build the minimal, statically linked container image:

```sh
docker build -t ip4limit .
```

Run it with the required configuration:

```sh
docker run --rm \
  -e LIMIT=100 \
  -e INTERVAL=60 \
  -e BLOCKED_WEBHOOK_URL=https://backend.example/internal/blocked-ip \
  -p 127.0.0.1:3000:3000 \
  ip4limit
```

Set `-e PORT=3000` only when overriding the default. The runtime image is
`scratch`, contains no shell, and runs as a non-root user.

| Variable | Meaning | Default |
| --- | --- | --- |
| `LIMIT` | Requests allowed per IPv4 address in each window | required |
| `INTERVAL` | Fixed-window duration in seconds; must be greater than zero | required |
| `PORT` | IPv4 listening port | `3000` |
| `BLOCKED_WEBHOOK_URL` | Optional endpoint notified once when an IP first exceeds its limit in a window | unset |

The window ID is `unix_timestamp_seconds / INTERVAL`. State is held only in memory and is lost on restart. The process binds to `0.0.0.0`, so IPv6 connections are rejected by the listener.

## Try it

```sh
curl -i http://127.0.0.1:3000/health
curl -i http://127.0.0.1:3000/check/203.0.113.10
```

`/check/{ipv4}` returns `200 OK` through the configured limit and `429 Too Many Requests` afterward. Invalid addresses and IPv6 are rejected. `/health` always returns `200 OK` without consuming quota.

Keep ip4limit on a private network that only the trusted backend can access. The optional webhook sends `POST` with `{"ip":"203.0.113.10"}` in the body. Delivery uses a bounded queue and never delays `/check`; failures and queue overflow are intentionally ignored.

For the complete deployment and integration guide, see [docs/HOW_TO_USE_EN.md](docs/HOW_TO_USE_EN.md).

## Test and benchmark

```sh
cargo test
cargo bench
```
