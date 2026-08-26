# ip4limit 사용 가이드

> 비용이 큰 백엔드 작업을 보호하는 작고 빠른 IPv4 판단 서비스입니다.

## 해결하는 문제

한 사용자가 대용량 파일 다운로드나 파일 생성 API를 짧은 시간에 반복 호출하면 서버 비용과 대역폭이 빠르게 증가합니다. 백엔드는 작업을 시작하기 전에 ip4limit에 클라이언트 IPv4를 전달합니다.

![ip4limit 백엔드 판단 흐름](../static/ip4limit-flow.svg)

- `200 OK`: 제한 이내이므로 정상 로직을 계속합니다.
- `429 Too Many Requests`: 제한을 초과했으므로 다운로드나 비용이 큰 작업을 중단합니다.
- 응답이 없으면 100ms 이내에 타임아웃하고 정상 로직을 계속하는 fail-open 방식을 권장합니다.

`/health`는 할당량을 소모하지 않고 항상 `200 OK`를 반환합니다. IPv6와 잘못된 주소는 거부됩니다.

ip4limit은 파일을 다운로드하거나 트래픽을 프록시하거나 애플리케이션을 대신해 판단하지 않습니다. 백엔드에 빠르게 `200` 또는 `429`를 알려 주며, 이후 처리 방법은 백엔드가 결정합니다.

## 동작 방식

```text
window_id = unix_timestamp_seconds / INTERVAL
```

각 IPv4에는 현재 `window_id`와 `count`만 저장합니다. `LIMIT`번째 요청까지 `200`, 이후에는 `429`를 반환합니다. 새로운 윈도우에서 해당 IP가 다시 호출되면 카운트가 초기화됩니다.

IP별 타이머나 개별 요청 타임스탬프는 저장하지 않습니다.

## 권장 단일 서버 구성

이 사용 사례에는 ip4limit 프로세스 하나면 충분합니다. 리미터가 일시적으로 실패했을 때 정상 백엔드 로직을 계속 실행하도록 구성한다면 고가용성은 필요하지 않습니다.

ip4limit은 비공개로 유지하십시오. 신뢰할 수 있는 백엔드만 호출할 수 있어야 합니다. 적절한 위치는 다음과 같습니다.

- 비공개 컨테이너 네트워크를 사용하는 동일 서버
- 호스트에서 직접 실행할 때의 `127.0.0.1`
- 방화벽 규칙으로 보호되는 비공개 VPC 서브넷

`/check/{ipv4}`를 공개 인터넷에 노출하지 마십시오. 공개 호출자가 임의의 주소를 제출해 다른 사용자의 카운터를 오염시킬 수 있습니다.

## 설치 방법

### 1. 공식 이미지 실행

공식 이미지는 [`kimc1992/ip4limit-core`](https://hub.docker.com/repository/docker/kimc1992/ip4limit-core/general)입니다. 운영 환경에서는 재현 가능한 버전 태그를 권장합니다.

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

로컬 테스트에서만 루프백에 서비스를 공개하십시오.

```bash
docker run --rm \
  -e LIMIT=20 \
  -e INTERVAL=60 \
  -p 127.0.0.1:3000:3000 \
  kimc1992/ip4limit-core:0.1.0
```

현재 문서화된 릴리스는 `0.1.0`입니다. `latest` 태그가 게시되어 있고 향후 릴리스를 자동으로 사용하려는 경우에만 이를 사용할 수 있습니다. 운영 환경에서는 번호가 지정된 태그를 권장합니다.

### 2. Kubernetes에서 공식 이미지 실행

저장소를 받은 뒤 공통 매니페스트를 적용합니다.

```bash
kubectl apply -f docs/kubernetes.yaml
```

매니페스트는 공식 이미지 `0.1.0`, 단일 레플리카, 비공개 `ClusterIP`, 상태 검사, 리소스 제한, non-root 보안 설정을 사용합니다. 클러스터 내부 백엔드는 `http://ip4limit:3000`으로 호출합니다. 공개 Ingress나 LoadBalancer를 만들지 마십시오.

### 3. 복제 및 빌드

Rust 1.86 이상이 필요합니다.

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo build --locked --release
LIMIT=20 INTERVAL=60 ./target/release/ip4limit
```

대신 로컬 컨테이너 이미지를 빌드하려면 다음을 실행합니다.

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
docker build -t ip4limit:local .
```

## 설정

| 환경 변수 | 필수 | 기본값 | 설명 |
| --- | --- | --- | --- |
| `LIMIT` | 예 | — | 윈도우당 IPv4별 허용 요청 수 |
| `INTERVAL` | 예 | — | 윈도우 길이(초), 0보다 커야 함 |
| `PORT` | 아니요 | `3000` | IPv4 수신 포트 |
| `BLOCKED_WEBHOOK_URL` | 아니요 | — | IP가 처음 차단될 때 호출할 HTTP(S) 주소 |

잘못된 설정은 시작 시 명확한 오류를 발생시킵니다.

## API 호출

```bash
curl -i http://127.0.0.1:3000/check/203.0.113.10
curl -i http://127.0.0.1:3000/health
```

`/health`는 할당량을 소모하지 않고 서비스 상태를 확인합니다. `LIMIT=2`일 때 동일한 IPv4 주소의 결과는 다음과 같습니다.

```text
요청 1 → 200 OK
요청 2 → 200 OK
요청 3 → 429 Too Many Requests
요청 4 → 429 Too Many Requests
```

서로 다른 IPv4 주소는 독립된 카운터를 가집니다.

백엔드는 신뢰할 수 있는 프록시 또는 서버 설정에서 실제 클라이언트 IPv4를 얻어야 합니다. `/check/{ipv4}`는 반드시 비공개 네트워크에서만 접근할 수 있어야 합니다.

## 백엔드 권장 로직

신뢰할 수 있는 백엔드에서 실제 클라이언트 주소를 읽고 IPv4인지 검증한 뒤 다음을 호출합니다.

```text
GET http://ip4limit:3000/check/{client_ipv4}
```

전체 타임아웃은 짧게 설정하십시오. 엄격한 제한보다 주 애플리케이션의 가용성이 중요하다면 최대 **100ms**를 권장합니다.

```text
100ms 안에 200 → 정상 처리
100ms 안에 429 → 다운로드 또는 비용이 큰 작업 차단
타임아웃/연결 실패 → 정상 처리 계속(fail open)
```

신뢰 프록시 경계를 먼저 설정하지 않은 상태에서 클라이언트가 제공한 IP 헤더를 절대 신뢰하지 마십시오.

## 파일 다운로드 보호

크거나 비용이 많이 드는 다운로드를 시작하기 전에 ip4limit에 사용자 주소를 확인하십시오. 응답이 `429`이면 백엔드는 다음과 같이 처리할 수 있습니다.

- 자체 `429` 응답 반환
- 서명된 다운로드 URL 생성 거부
- 비용이 큰 파일 생성 작업 생략
- 보안 이벤트 기록

이는 한 주소의 반복 요청으로부터 백엔드 작업을 보호합니다. 트래픽이 이미 인프라에 도달한 뒤이므로 CDN, 방화벽 또는 네트워크 수준 DDoS 보호를 대체하지는 않습니다.

## 차단 웹훅

`BLOCKED_WEBHOOK_URL`을 설정하면 윈도우마다 IP가 처음 차단될 때 다음 JSON을 비동기로 전송합니다.

```bash
BLOCKED_WEBHOOK_URL=https://backend.example/internal/blocked-ip
```

```http
POST /internal/blocked-ip
Content-Type: application/json

{"ip":"203.0.113.10"}
```

웹훅은 `/check` 응답을 기다리게 하지 않습니다. 큐가 가득 차거나 전송에 실패하면 알림을 버려 rate limiter의 안정성을 우선합니다.

전송에는 다음과 같은 제한이 있습니다.

- 알림은 최대 1,024개의 제한된 큐에 들어갑니다.
- 작업자 하나가 순차적으로 전송합니다.
- 각 전송의 타임아웃은 1초입니다.
- 실패는 재시도하거나 별도로 보고하지 않습니다.
- 큐가 가득 차면 새 알림을 버립니다.

## 메모리와 재시작

메모리는 시작 이후 확인한 고유 IPv4 수에 따라 증가합니다. Docker에서는 다음 명령으로 확인합니다.

```bash
docker stats ip4limit --no-stream
```

하루 한 번 재시작하면 메모리와 모든 카운터가 초기화됩니다.

공개 메모리 엔드포인트는 의도적으로 제공하지 않습니다. 프로세스 내부 정보를 노출하면 공격 표면이 늘어나며, 컨테이너 런타임이 이미 더 안전한 측정 기능을 제공합니다.

다음과 같이 매일 재시작할 수 있습니다.

```cron
0 4 * * * /usr/bin/docker restart ip4limit
```

재시작하면 모든 속도 제한도 초기화됩니다. 서비스에 적절한 한가한 시간을 선택하십시오.

## 운영 체크리스트

- 신뢰할 수 있는 백엔드에서만 ip4limit에 접근할 수 있도록 유지합니다.
- 관찰된 정상 다운로드 행동을 기준으로 `LIMIT`과 `INTERVAL`을 설정합니다.
- 가용성이 우선이면 100ms 타임아웃과 fail-open을 사용합니다.
- 대용량 공개 파일은 CDN 또는 객체 저장소에 둡니다.
- 호스트 또는 컨테이너 도구로 메모리를 모니터링합니다.
- 장기적인 메모리 맵 증가를 간단히 제한하려면 매일 재시작합니다.
- 웹훅은 필수 트랜잭션이 아닌 최선형 정보로 취급합니다.
