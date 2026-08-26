# ip4limit 사용 가이드

> 비용이 큰 백엔드 작업을 보호하는 작고 빠른 IPv4 판단 서비스입니다.

## 해결하는 문제

한 사용자가 대용량 파일 다운로드나 파일 생성 API를 짧은 시간에 반복 호출하면 서버 비용과 대역폭이 빠르게 증가합니다. 백엔드는 작업을 시작하기 전에 ip4limit에 클라이언트 IPv4를 전달합니다.

![ip4limit 백엔드 판단 흐름](../static/ip4limit-flow.svg)

- `200 OK`: 제한 이내이므로 정상 로직을 계속합니다.
- `429 Too Many Requests`: 제한을 초과했으므로 다운로드나 비용이 큰 작업을 중단합니다.
- 응답이 없으면 100ms 이내에 타임아웃하고 정상 로직을 계속하는 fail-open 방식을 권장합니다.

## 동작 방식

```text
window_id = unix_timestamp_seconds / INTERVAL
```

각 IPv4에는 현재 `window_id`와 `count`만 저장합니다. `LIMIT`번째 요청까지 `200`, 이후에는 `429`를 반환합니다. 새로운 윈도우에서 해당 IP가 다시 호출되면 카운트가 초기화됩니다.

## 설치 1 — 공식 Docker 이미지

운영 환경에서는 재현 가능한 버전 태그를 권장합니다.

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

백엔드를 같은 `backend-private` 네트워크에 연결하고 `http://ip4limit:3000`으로 호출합니다. 공개 포트는 필요하지 않습니다.

## 설치 2 — Kubernetes

저장소를 받은 뒤 공통 매니페스트를 적용합니다.

```bash
kubectl apply -f docs/kubernetes.yaml
```

매니페스트는 공식 이미지 `0.1.0`, 단일 레플리카, 비공개 `ClusterIP`, 상태 검사, 리소스 제한, non-root 보안 설정을 사용합니다. 클러스터 내부 백엔드는 `http://ip4limit:3000`으로 호출합니다. 공개 Ingress나 LoadBalancer를 만들지 마십시오.

## 설치 3 — 소스에서 빌드

Rust 1.86 이상이 필요합니다.

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo build --locked --release
LIMIT=20 INTERVAL=60 ./target/release/ip4limit
```

## 설정

| 환경 변수 | 필수 | 기본값 | 설명 |
| --- | --- | --- | --- |
| `LIMIT` | 예 | — | 윈도우당 IPv4별 허용 요청 수 |
| `INTERVAL` | 예 | — | 윈도우 길이(초), 0보다 커야 함 |
| `PORT` | 아니요 | `3000` | IPv4 수신 포트 |
| `BLOCKED_WEBHOOK_URL` | 아니요 | — | IP가 처음 차단될 때 호출할 HTTP(S) 주소 |

## API 호출

```bash
curl -i http://127.0.0.1:3000/check/203.0.113.10
curl -i http://127.0.0.1:3000/health
```

백엔드는 신뢰할 수 있는 프록시 또는 서버 설정에서 실제 클라이언트 IPv4를 얻어야 합니다. `/check/{ipv4}`는 반드시 비공개 네트워크에서만 접근할 수 있어야 합니다.

## 백엔드 권장 로직

```text
100ms 안에 200 → 정상 처리
100ms 안에 429 → 다운로드 또는 비용이 큰 작업 차단
타임아웃/연결 실패 → 정상 처리 계속(fail open)
```

## 차단 웹훅

`BLOCKED_WEBHOOK_URL`을 설정하면 윈도우마다 IP가 처음 차단될 때 다음 JSON을 비동기로 전송합니다.

```json
{"ip":"203.0.113.10"}
```

웹훅은 `/check` 응답을 기다리게 하지 않습니다. 큐가 가득 차거나 전송에 실패하면 알림을 버려 rate limiter의 안정성을 우선합니다.

## 메모리와 재시작

메모리는 시작 이후 확인한 고유 IPv4 수에 따라 증가합니다. Docker에서는 다음 명령으로 확인합니다.

```bash
docker stats ip4limit --no-stream
```

하루 한 번 재시작하면 메모리와 모든 카운터가 초기화됩니다.
