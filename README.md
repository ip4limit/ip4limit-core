# ip4limit

## One public IPv4 should never overwhelm your server.

A download is useful once. Requested a thousand times, it becomes a bill, a bottleneck, and an outage waiting to happen.

ip4limit provides backend protection limits, not per-user quotas. It does not assume that one IPv4 address represents one user: a shared NAT at a university, company, or carrier may represent thousands of legitimate users.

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
- An optional best-effort webhook when an address first exceeds the limit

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
docker pull kimc1992/ip4limit-core:0.2.0

docker run --rm \
  -e LIMIT=10000 \
  -e INTERVAL=60 \
  -e MODE=enforce \
  -p 127.0.0.1:3000:3000 \
  kimc1992/ip4limit-core:0.2.0
```

Ask about an address:

```bash
curl -i http://127.0.0.1:3000/check/203.0.113.10
```

With the illustrative `LIMIT=10000`, `INTERVAL=60`, and `MODE=enforce`, requests 1–10,000 from one IPv4 in a 60-second window return `200 OK`. Later requests return `429 Too Many Requests` until the next window. Calculate both values from the cost of the protected operation and the amount of traffic your backend can safely absorb.

Check health without consuming quota:

```bash
curl -i http://127.0.0.1:3000/health
```

> `/check/{ipv4}` trusts the address supplied by the caller. Keep ip4limit private and allow only your backend to reach it.
>
> Always submit the original client's public IPv4—not the address of a CDN, reverse proxy, load balancer, or NAT gateway. Trust forwarded-IP headers only when the immediate sender is an explicitly trusted proxy; otherwise clients can spoof addresses and bypass or corrupt the limiter.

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
| `MODE` | No | `enforce` | `observe` reports limit crossings without rejecting; `enforce` returns `429` |
| `BLOCKED_WEBHOOK_URL` | No | — | HTTP(S) callback when an address first exceeds the limit in a window |

`LIMIT` is a backend-protection ceiling, not a per-user quota. Calculate it from the cost of one accepted operation and the amount of work your backend can safely absorb during `INTERVAL`. Also account for universities, offices, carrier-grade NAT, and other networks where many users share one public IPv4. The example `LIMIT=10000` and `INTERVAL=60` values are illustrative, not universal production defaults.

For a safe rollout, start with notification-only observation:

```env
MODE=observe
BLOCKED_WEBHOOK_URL=https://backend.example/internal/would-block
```

The limiter still counts every check. Requests over the limit return `200`, while the webhook is sent once when an IPv4 first crosses the limit in each window. After reviewing real shared-IP traffic, switch to `MODE=enforce` to return `429`. Unknown `MODE` values fail startup. Observe mode without `BLOCKED_WEBHOOK_URL` is allowed but prints a warning because limit crossings are not externally visible.

## Where ip4limit helps

### Stop a sudden flood from one IPv4

One public IPv4 suddenly sends tens of thousands of requests. Without an early decision, MinIO and the backend keep spending resources on every request.

ip4limit lets normal traffic continue up to the ceiling and stops excess requests before the expensive work begins.

```text
Within the ceiling → 200 OK → continue backend work
Over the ceiling   → 429    → stop expensive work
```

Start with `MODE=observe` to see which addresses would be limited. Switch to `MODE=enforce` after choosing a ceiling that fits real traffic.

### Stop repeated MinIO 404 lookups

An attacker can generate random object names and make MinIO search for files that do not exist. Count only those `404 Not Found` responses with a dedicated ip4limit instance; successful video segments and existing objects do not increase this failure counter.

```text
Existing object → serve normally
MinIO 404       → record one failure
Repeated 404s   → return 429 and temporarily deny later requests
```

### Integration notes

- Send the original client public IPv4, never a CDN, proxy, load-balancer, or gateway address.
- Trust forwarded-IP headers only from explicitly trusted proxies.
- A public IPv4 may represent many legitimate users, so measure with `MODE=observe` before enforcement.
- Fixed-window traffic can approach `2 × LIMIT` near a window boundary.
- Run a separate ip4limit process when the high-traffic and 404 policies need different settings.
- A 404 is recorded after it reaches MinIO. The backend must cache the resulting `429` briefly, or use the webhook to make another component deny later requests.

## Build and verify

Stable Rust 1.86 or newer is required.

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo test --all-targets
cargo build --locked --release
```

ip4limit is intentionally not a CDN, firewall, or complete DDoS platform. It solves one smaller problem exceptionally well: deciding whether one IPv4 address should be allowed to start another expensive backend operation.
