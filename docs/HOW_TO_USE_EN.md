# ip4limit

> A small, fast decision service for protecting expensive backend operations.

## What it does

Your trusted backend sends a client IPv4 address to ip4limit before allowing an expensive action such as a large file download.

These are backend protection limits, not per-user quotas. ip4limit does not assume that one IPv4 address represents one user: a shared NAT at a university, company, or carrier may represent thousands of legitimate users.

![ip4limit backend decision flow](../static/ip4limit-flow.svg)

```text
Client ──► Your backend ──► GET /check/{client_ipv4} ──► ip4limit
                │                                      │
                │                    200 OK ◄───────────┤ allow
                │  429 Too Many Requests ◄─────────────┤ block
                ▼
       Continue or deny the download
```

- `200 OK` means the request is within the limit, or the service is running in `observe` mode.
- `429 Too Many Requests` means the IPv4 address exceeded the limit in `enforce` mode.
- `/health` always returns `200 OK` and consumes no quota.
- IPv6 and invalid addresses are rejected.

ip4limit does not download files, proxy traffic, or make decisions about your application. It gives your backend a fast `200` or `429`; your backend decides what to do next.

## How the limiter works

ip4limit uses a fixed window:

```text
window_id = unix_timestamp_seconds / INTERVAL
```

For each IPv4 address it stores only the current `window_id` and request `count`. Requests up to and including `LIMIT` receive `200`. Later requests in the same window receive `429`. The count resets when that address is checked in a new window.

There are no per-IP timers and no individual request timestamps.

## Recommended single-server setup

One ip4limit process is enough for this use case. You do not need high availability when a temporary limiter failure should allow normal backend logic to continue.

Keep ip4limit private. Only your backend should be able to call it. Good locations include:

- The same server using a private container network
- `127.0.0.1` when running directly on the host
- A private VPC subnet protected by firewall rules

Do not expose `/check/{ipv4}` to the public internet. Public callers could submit arbitrary addresses and corrupt other users' counters.

## Installation options

### 1. Run the official image

The official image is [`kimc1992/ip4limit-core`](https://hub.docker.com/repository/docker/kimc1992/ip4limit-core/general). Pin the version in production so deployments remain reproducible:

```bash
docker pull kimc1992/ip4limit-core:0.2.0
docker network create backend-private

docker run -d \
  --name ip4limit \
  --restart unless-stopped \
  --network backend-private \
  -e LIMIT=10000 \
  -e INTERVAL=60 \
  -e MODE=enforce \
  kimc1992/ip4limit-core:0.2.0
```

Connect your backend container to the same `backend-private` network. It can reach ip4limit at `http://ip4limit:3000` without publishing the port.

For local testing only, publish the service on loopback:

```bash
docker run --rm \
  -e LIMIT=10000 \
  -e INTERVAL=60 \
  -e MODE=enforce \
  -p 127.0.0.1:3000:3000 \
  kimc1992/ip4limit-core:0.2.0
```

The current documented release is `0.2.0`. You may replace it with `latest` if that tag is published and you intentionally want deployments to follow future releases automatically. A numbered tag is recommended for production.

### 2. Run the official image on Kubernetes

After cloning the repository, apply the shared manifest:

```bash
kubectl apply -f docs/kubernetes.yaml
```

Backends in the same Kubernetes cluster can call `http://ip4limit:3000`. Do not create a public `LoadBalancer` or Ingress for this service.

### 3. Clone and build

Stable Rust 1.86 or newer is required:

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo build --locked --release
LIMIT=10000 INTERVAL=60 MODE=enforce ./target/release/ip4limit
```

To build a local container instead:

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
docker build -t ip4limit:local .
```

## Configuration

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `LIMIT` | Yes | — | Requests allowed per IPv4 address in one window |
| `INTERVAL` | Yes | — | Window duration in seconds; must be greater than zero |
| `PORT` | No | `3000` | IPv4 listening port |
| `MODE` | No | `enforce` | `observe` reports limit crossings without rejecting; `enforce` returns `429` |
| `BLOCKED_WEBHOOK_URL` | No | — | HTTP(S) endpoint notified when an IP first exceeds the limit in a window |

Invalid configuration causes a clear startup error.

`LIMIT` is a backend-protection ceiling, not a per-user quota. Calculate it from the cost of one accepted operation and the amount of work your backend can safely absorb during `INTERVAL`. Also account for universities, offices, carrier-grade NAT, and other networks where many users share one public IPv4. The example `LIMIT=10000` and `INTERVAL=60` values are illustrative, not universal production defaults.

For a safe rollout, start with `MODE=observe` and configure `BLOCKED_WEBHOOK_URL`. The limiter continues counting and sends the webhook once when an IPv4 first crosses the limit in each window, but every check returns `200`. After reviewing real shared-IP traffic, switch to `MODE=enforce` to return `429`. Unknown mode values fail startup. Observe mode without a webhook is allowed but prints a warning because limit crossings are not externally visible.

## Call the API

Check an address:

```bash
curl -i http://127.0.0.1:3000/check/203.0.113.10
```

Check service health without using quota:

```bash
curl -i http://127.0.0.1:3000/health
```

With `LIMIT=2`, the same IPv4 address receives:

```text
Request 1  → 200 OK
Request 2  → 200 OK
Request 3  → 429 Too Many Requests
Request 4  → 429 Too Many Requests
```

Different IPv4 addresses have independent counters.

## Backend integration

Read the real client address in your trusted backend, validate that it is IPv4, and call:

```text
GET http://ip4limit:3000/check/{client_ipv4}
```

Use a short total timeout. A maximum of **100 ms** is recommended when availability of your primary application is more important than strict limiting.

```text
if ip4limit returns 200 within 100 ms:
    continue normal logic

if ip4limit returns 429 within 100 ms:
    deny or delay the expensive operation

if ip4limit times out or cannot be reached:
    continue normal logic (fail open)
```

Always submit the original client's public IPv4—not the address of a CDN, reverse proxy, load balancer, or NAT gateway. Obtain it from trusted server or proxy configuration. Trust forwarded-IP headers only when the immediate sender is an explicitly trusted proxy; otherwise clients can spoof addresses and bypass or corrupt the limiter. If the original client IPv4 cannot be recovered securely, do not use ip4limit at that integration point.

## Protecting file downloads

Before starting a large or expensive download, ask ip4limit about the user address. When the response is `429`, your backend can:

- Return its own `429` response
- Refuse to generate a signed download URL
- Skip an expensive file-generation operation
- Record a security event

This protects backend work from repeated requests by one address. It is not a replacement for a CDN, firewall, or network-level DDoS protection because traffic has already reached your infrastructure.

## Optional limit-crossing webhook

Set a callback URL when another internal service should learn that an address crossed the limit:

```bash
BLOCKED_WEBHOOK_URL=https://backend.example/internal/blocked-ip
```

ip4limit sends one request when an address first exceeds the limit in each window, in both `observe` and `enforce` modes:

```http
POST /internal/blocked-ip
Content-Type: application/json

{"ip":"203.0.113.10"}
```

Webhook delivery never delays `/check`:

- Notifications enter a bounded queue of 1,024 items.
- One worker delivers them sequentially.
- Each delivery has a one-second timeout.
- Failures are not retried or reported.
- A full queue drops new notifications.

These limits intentionally protect ip4limit when the callback service is slow or unavailable.

## Memory and daily restart

The in-memory map retains every unique IPv4 address seen since startup. For a small website this is normally modest, but scanners or many unique visitors can make it grow over time.

There is deliberately no public memory endpoint. Exposing process internals adds attack surface, while the container runtime already provides safer measurements:

```bash
docker stats ip4limit --no-stream
```

A daily restart is a simple way to clear the in-memory map:

```cron
0 4 * * * /usr/bin/docker restart ip4limit
```

Restarting also resets all rate limits. Choose a quiet time appropriate for your service.

## Operational checklist

- Keep ip4limit reachable only by the trusted backend.
- Set `LIMIT` and `INTERVAL` from observed legitimate download behavior.
- Use a 100 ms backend timeout and fail open if availability is the priority.
- Put large public files behind a CDN or object store.
- Monitor memory with host or container tooling.
- Restart daily if you want a simple bound on long-term map growth.
- Treat the webhook as best-effort information, never as a required transaction.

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
