# ip4limit

## One user should never own your server.

A download is useful once. Requested a thousand times, it becomes a bill, a bottleneck, and an outage waiting to happen.

ip4limit gives your backend one clear answer before expensive work begins:

```text
200  → continue
429  → stop
```

That is the whole idea.

![Backend rate-limit decision](static/ip4limit-flow.svg)

## Protect the moment that costs you

Before generating a file, issuing a signed download URL, or starting a large transfer, send the client IPv4 address to ip4limit.

If the address is within its limit, your backend continues. If it is over the limit, your backend can refuse the expensive operation before spending the resources.

No database. No Redis. No account system. No dashboard to operate.

Just a small service that remembers two numbers for each IPv4 address and returns `200` or `429`.

## Small enough to trust

- One process
- One CPU core
- In-memory decisions
- Predictable fixed windows
- IPv4 only
- A health endpoint that never consumes quota
- An optional best-effort webhook when an address becomes blocked

Keep it beside your backend on a private network. Give the backend a 100 ms total timeout. If ip4limit is unavailable, continue normally. Your application stays available; expensive repeat requests become easy to refuse.

## Pure limiter benchmark

These numbers measure only the in-memory rate-limit decision—not HTTP, TCP, Axum, or network latency. Results vary by CPU.

| Core operation | Measured time | Approximate throughput |
| --- | ---: | ---: |
| Existing allowed IPv4 | 3.80 ns | 263 million decisions/sec |
| Existing blocked IPv4 | 4.17 ns | 240 million decisions/sec |
| Window rollover | 3.70 ns | 271 million decisions/sec |
| Newly blocked on rollover | 3.74 ns | 268 million decisions/sec |
| Insert 1,000 new IPv4 addresses | 16.6 µs/batch | 60 million addresses/sec |
| Insert 100,000 new IPv4 addresses | 1.49 ms/batch | 67 million addresses/sec |

Run the benchmark on your machine:

```bash
cargo bench --bench limiter
```

## Start in one minute

Use the official image with a pinned release:

```bash
docker pull kimc1992/ip4limit-core:0.1.0

docker run --rm \
  -e LIMIT=20 \
  -e INTERVAL=60 \
  -p 127.0.0.1:3000:3000 \
  kimc1992/ip4limit-core:0.1.0
```

Ask about an address:

```bash
curl -i http://127.0.0.1:3000/check/203.0.113.10
```

With `LIMIT=20`, requests 1–20 return `200 OK`. Request 21 and later return `429 Too Many Requests` until the next window.

Check health without consuming quota:

```bash
curl -i http://127.0.0.1:3000/health
```

> `/check/{ipv4}` trusts the address supplied by the caller. Keep ip4limit private and allow only your backend to reach it.

## Read the guide in your language

| Language | Online guide | PDF |
| --- | --- | --- |
| English | [How to use](docs/HOW_TO_USE_EN.md) | [PDF](docs/pdfs/how-to-use-en.pdf) |
| 한국어 | [사용 가이드](docs/HOW_TO_USE_KO.md) | [PDF](docs/pdfs/how-to-use-ko.pdf) |
| 简体中文 | [使用指南](docs/HOW_TO_USE_ZH_CN.md) | [PDF](docs/pdfs/how-to-use-zh-cn.pdf) |
| Español | [Guía de uso](docs/HOW_TO_USE_ES.md) | [PDF](docs/pdfs/how-to-use-es.pdf) |
| 日本語 | [利用ガイド](docs/HOW_TO_USE_JA.md) | [PDF](docs/pdfs/how-to-use-ja.pdf) |

The guides include Docker, Kubernetes, source builds, backend integration, webhook behavior, memory monitoring, and daily restart guidance.

## Configuration

| Variable | Required | Default | Purpose |
| --- | --- | --- | --- |
| `LIMIT` | Yes | — | Requests allowed per IPv4 address in one window |
| `INTERVAL` | Yes | — | Fixed-window duration in seconds; greater than zero |
| `PORT` | No | `3000` | IPv4 listening port |
| `BLOCKED_WEBHOOK_URL` | No | — | HTTP(S) callback for a newly blocked address |

## Build and verify

Stable Rust 1.86 or newer is required.

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo test --all-targets
cargo build --locked --release
```

ip4limit is intentionally not a CDN, firewall, or complete DDoS platform. It solves one smaller problem exceptionally well: deciding whether one IPv4 address should be allowed to start another expensive backend operation.
