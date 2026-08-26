# ip4limit

> A small, fast decision service for protecting expensive backend operations.

## What it does

Your trusted backend sends a client IPv4 address to ip4limit before allowing an expensive action such as a large file download.

![ip4limit backend decision flow](../static/ip4limit-flow.svg)

```text
Client ──► Your backend ──► GET /check/{client_ipv4} ──► ip4limit
                │                                      │
                │                    200 OK ◄───────────┤ allow
                │  429 Too Many Requests ◄─────────────┤ block
                ▼
       Continue or deny the download
```

- `200 OK` means the request is within the limit.
- `429 Too Many Requests` means the IPv4 address exceeded the limit.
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
docker pull kimc1992/ip4limit-core:0.1.0
docker network create backend-private

docker run -d \
  --name ip4limit \
  --restart unless-stopped \
  --network backend-private \
  -e LIMIT=20 \
  -e INTERVAL=60 \
  kimc1992/ip4limit-core:0.1.0
```

Connect your backend container to the same `backend-private` network. It can reach ip4limit at `http://ip4limit:3000` without publishing the port.

For local testing only, publish the service on loopback:

```bash
docker run --rm \
  -e LIMIT=20 \
  -e INTERVAL=60 \
  -p 127.0.0.1:3000:3000 \
  kimc1992/ip4limit-core:0.1.0
```

The current documented release is `0.1.0`. You may replace it with `latest` if that tag is published and you intentionally want deployments to follow future releases automatically. A numbered tag is recommended for production.

### 2. Run the official image on Kubernetes

This creates one Deployment and one private `ClusterIP` Service:

```bash
kubectl apply -f - <<'EOF'
apiVersion: apps/v1
kind: Deployment
metadata:
  name: ip4limit
spec:
  replicas: 1
  strategy:
    type: Recreate
  selector:
    matchLabels:
      app: ip4limit
  template:
    metadata:
      labels:
        app: ip4limit
    spec:
      securityContext:
        runAsNonRoot: true
        runAsUser: 65532
        seccompProfile:
          type: RuntimeDefault
      containers:
        - name: ip4limit
          image: kimc1992/ip4limit-core:0.1.0
          imagePullPolicy: IfNotPresent
          env:
            - name: LIMIT
              value: "20"
            - name: INTERVAL
              value: "60"
          ports:
            - name: http
              containerPort: 3000
          readinessProbe:
            httpGet:
              path: /health
              port: http
          livenessProbe:
            httpGet:
              path: /health
              port: http
          resources:
            requests:
              cpu: 10m
              memory: 16Mi
            limits:
              cpu: 500m
              memory: 256Mi
          securityContext:
            allowPrivilegeEscalation: false
            readOnlyRootFilesystem: true
            capabilities:
              drop: ["ALL"]
---
apiVersion: v1
kind: Service
metadata:
  name: ip4limit
spec:
  type: ClusterIP
  selector:
    app: ip4limit
  ports:
    - name: http
      port: 3000
      targetPort: http
EOF
```

Backends in the same Kubernetes cluster can call `http://ip4limit:3000`. Do not create a public `LoadBalancer` or Ingress for this service.

### 3. Clone and build

Stable Rust 1.86 or newer is required:

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo build --locked --release
LIMIT=20 INTERVAL=60 ./target/release/ip4limit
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
| `BLOCKED_WEBHOOK_URL` | No | — | HTTP(S) endpoint notified when an IP first becomes blocked in a window |

Invalid configuration causes a clear startup error.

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

The backend must obtain the address from its trusted server or proxy configuration. Never accept a client-supplied IP header without first establishing a trusted-proxy boundary.

## Protecting file downloads

Before starting a large or expensive download, ask ip4limit about the user address. When the response is `429`, your backend can:

- Return its own `429` response
- Refuse to generate a signed download URL
- Skip an expensive file-generation operation
- Record a security event

This protects backend work from repeated requests by one address. It is not a replacement for a CDN, firewall, or network-level DDoS protection because traffic has already reached your infrastructure.

## Optional blocked-IP webhook

Set a callback URL when another internal service should learn that an address was blocked:

```bash
BLOCKED_WEBHOOK_URL=https://backend.example/internal/blocked-ip
```

ip4limit sends one request when an address first exceeds the limit in each window:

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
