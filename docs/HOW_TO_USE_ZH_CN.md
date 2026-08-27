# ip4limit 使用指南

> 一个小巧、快速的 IPv4 决策服务，用于保护高成本的后端操作。

## 它解决什么问题

当来自某个公共 IPv4 的大文件下载或文件生成接口流量激增时，服务器成本和带宽会迅速增加。后端在开始高成本操作之前，把客户端 IPv4 地址交给 ip4limit 检查。

这些限制用于保护后端，并非用户配额。ip4limit 不假设一个 IPv4 只代表一个用户；大学、公司或运营商的共享 NAT 后面可能有数千名正常用户。

![ip4limit 后端决策流程](../static/ip4limit-flow.svg)

- `200 OK`：仍在限制范围内，或服务处于 `observe` 模式，继续正常逻辑。
- `429 Too Many Requests`：在 `enforce` 模式下已经超过限制，停止下载或高成本操作。
- 如果没有响应，建议最多等待 100ms，然后继续正常逻辑（fail open）。

`/health` 始终返回 `200 OK`，且不消耗配额。IPv6 和无效地址会被拒绝。

ip4limit 不下载文件、不代理流量，也不替你的应用做决定。它只向后端快速返回 `200` 或 `429`，后端再决定下一步操作。

## 工作原理

```text
window_id = unix_timestamp_seconds / INTERVAL
```

每个 IPv4 地址只保存当前 `window_id` 和 `count`。前 `LIMIT` 次请求返回 `200`，之后返回 `429`。当该地址在新窗口再次访问时，计数会重置。

系统不使用每 IP 定时器，也不保存每次请求的时间戳。

## 推荐的单服务器部署

对于此使用场景，一个 ip4limit 进程就足够了。如果限制器临时故障时应继续执行正常后端逻辑，则不需要高可用部署。

请将 ip4limit 保持在私有网络中。只有可信后端才能调用它。合适的部署位置包括：

- 使用私有容器网络的同一台服务器
- 直接在主机运行时使用 `127.0.0.1`
- 受防火墙规则保护的私有 VPC 子网

不要把 `/check/{ipv4}` 暴露到公共互联网。公共调用者可能提交任意地址，干扰其他用户的计数器。

## 安装方式

### 1. 运行官方镜像

官方镜像是 [`kimc1992/ip4limit-core`](https://hub.docker.com/repository/docker/kimc1992/ip4limit-core/general)。生产环境建议固定版本标签，以保证部署可重复。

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

把后端连接到同一个 `backend-private` 网络，通过 `http://ip4limit:3000` 调用，无需公开端口。

仅在本地测试时，才把服务发布到回环地址：

```bash
docker run --rm \
  -e LIMIT=10000 \
  -e INTERVAL=60 \
  -e MODE=enforce \
  -p 127.0.0.1:3000:3000 \
  kimc1992/ip4limit-core:0.2.0
```

当前文档对应的版本是 `0.2.0`。如果 `latest` 标签已经发布，并且你明确希望部署自动跟随后续版本，可以改用该标签。生产环境建议使用带版本号的标签。

### 2. 在 Kubernetes 上运行官方镜像

克隆仓库后应用共享清单：

```bash
kubectl apply -f docs/kubernetes.yaml
```

清单使用官方 `0.2.0` 镜像、单副本、私有 `ClusterIP`、健康检查、资源限制和 non-root 安全设置。集群内后端通过 `http://ip4limit:3000` 调用。不要创建公共 Ingress 或 LoadBalancer。

### 3. 克隆并构建

需要 Rust 1.86 或更高版本。

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo build --locked --release
LIMIT=10000 INTERVAL=60 MODE=enforce ./target/release/ip4limit
```

也可以构建本地容器镜像：

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
docker build -t ip4limit:local .
```

## 配置

| 环境变量 | 必填 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `LIMIT` | 是 | — | 每个窗口中每个 IPv4 允许的请求数 |
| `INTERVAL` | 是 | — | 窗口长度（秒），必须大于 0 |
| `PORT` | 否 | `3000` | IPv4 监听端口 |
| `MODE` | 否 | `enforce` | `observe` 只报告超限事件；`enforce` 返回 `429` |
| `BLOCKED_WEBHOOK_URL` | 否 | — | IP 在窗口内首次超过限制时调用的 HTTP(S) 地址 |

配置无效时，程序会在启动时给出明确错误。

`LIMIT` 是后端保护上限，而不是用户配额。请根据一次已接受操作的成本以及后端在 `INTERVAL` 内能够安全承受的工作量进行计算，同时考虑大学、公司、运营商级 NAT 等多个用户共享一个公共 IPv4 的网络。示例中的 `LIMIT=10000` 和 `INTERVAL=60` 并非通用的生产默认值。

为了安全上线，可以先配置 `MODE=observe` 和 `BLOCKED_WEBHOOK_URL`。此模式仍会计数，并在某个 IPv4 每个窗口首次超过限制时发送一次 Webhook，但所有检查都返回 `200`。查看真实的共享 IP 流量后，再切换到 `MODE=enforce`，让超限请求返回 `429`。不支持的模式值会导致启动失败。没有配置 Webhook 时也可以使用观察模式，但程序会发出警告，因为外部无法看到超限事件。

## 调用 API

```bash
curl -i http://127.0.0.1:3000/check/203.0.113.10
curl -i http://127.0.0.1:3000/health
```

`/health` 用于检查服务健康状态，不消耗配额。当 `LIMIT=2` 时，同一个 IPv4 地址会得到：

```text
请求 1 → 200 OK
请求 2 → 200 OK
请求 3 → 429 Too Many Requests
请求 4 → 429 Too Many Requests
```

不同 IPv4 地址使用独立的计数器。

后端必须从可信代理或服务器配置中取得真实客户端 IPv4。`/check/{ipv4}` 只能在私有网络中访问。

## 推荐的后端逻辑

在可信后端读取真实客户端地址，验证它是 IPv4，然后调用：

```text
GET http://ip4limit:3000/check/{client_ipv4}
```

总超时时间应尽量短。当主应用的可用性比严格限制更重要时，建议最多等待 **100ms**。

```text
100ms 内返回 200 → 继续正常处理
100ms 内返回 429 → 阻止下载或高成本操作
超时/连接失败 → 继续正常处理（fail open）
```

始终提交原始客户端的公共 IPv4，而不是 CDN、反向代理、负载均衡器或 NAT 网关的地址。只有当前一跳发送方是明确配置的可信代理时，才能信任转发的 IP 请求头；否则客户端可以伪造地址来绕过限制器或污染计数器。如果无法安全获取原始客户端 IPv4，请勿在该集成点使用 ip4limit。

## 保护文件下载

开始大型或高成本下载之前，先让 ip4limit 检查用户地址。响应为 `429` 时，后端可以：

- 返回自己的 `429` 响应
- 拒绝生成签名下载 URL
- 跳过高成本的文件生成操作
- 记录安全事件

这能保护后端工作免受同一地址的重复请求影响。由于流量已经到达你的基础设施，它不能替代 CDN、防火墙或网络层 DDoS 防护。

## 超限通知 Webhook

设置 `BLOCKED_WEBHOOK_URL` 后，无论使用 `observe` 还是 `enforce`，某 IP 在每个窗口首次超过限制时都会异步发送：

```bash
BLOCKED_WEBHOOK_URL=https://backend.example/internal/blocked-ip
```

```http
POST /internal/blocked-ip
Content-Type: application/json

{"ip":"203.0.113.10"}
```

Webhook 不会延迟 `/check`。队列满或发送失败时会丢弃通知，优先保证限流服务稳定。

发送机制有以下限制：

- 通知进入最多容纳 1,024 项的有界队列。
- 一个 worker 按顺序发送通知。
- 每次发送的超时时间为一秒。
- 失败不会重试或报告。
- 队列已满时会丢弃新通知。

## 内存与重启

内存会随进程启动后见过的唯一 IPv4 数量增长。Docker 中可以这样查看：

```bash
docker stats ip4limit --no-stream
```

每天重启一次会清空内存状态和所有计数器。

系统有意不提供公共内存端点。暴露进程内部信息会增加攻击面，而容器运行时已经提供了更安全的测量方式。

可以这样安排每日重启：

```cron
0 4 * * * /usr/bin/docker restart ip4limit
```

重启也会重置所有速率限制。请选择适合服务的低流量时段。

## 运维检查清单

- 确保只有可信后端能够访问 ip4limit。
- 根据观察到的正常下载行为设置 `LIMIT` 和 `INTERVAL`。
- 如果可用性优先，使用 100ms 超时并采用 fail open。
- 将大型公共文件放在 CDN 或对象存储中。
- 使用主机或容器工具监控内存。
- 如果希望简单限制内存映射的长期增长，请每天重启。
- 将 Webhook 视为尽力而为的信息，绝不能作为必要事务。

## 适用场景

### 一个 IP 的请求突然激增

当一个公共 IPv4 突然发出数万次请求时，MinIO 和后端会不断消耗资源处理这些请求。

ip4limit 允许限制以内的流量继续通过，并在高成本工作开始前停止超出限制的请求。

```text
限制以内 → 200 OK → 继续后端工作
超过限制 → 429    → 停止高成本工作
```

可以先使用 `MODE=observe` 查看哪些 IP 会被限制。根据真实流量确定合适的上限后，再切换到 `MODE=enforce`。

### 不断请求不存在的 MinIO 对象

攻击者可以随机生成对象名称，让 MinIO 不断查找不存在的文件。此时可以使用专用的 ip4limit 实例，只统计 `404 Not Found` 响应。成功的视频分片和实际存在的对象不会增加 404 计数器。

```text
对象存在   → 正常传输
MinIO 404  → 记录一次失败
重复 404   → 返回 429，短暂阻止后续请求
```

### 集成注意事项

- 使用原始客户端的公共 IPv4，而不是 CDN、代理、负载均衡器或网关地址。
- 只有转发 IP 请求头来自明确可信的代理时才使用它。
- 多个正常用户可能共享一个公共 IPv4，因此应先使用 `MODE=observe` 观察。
- 固定窗口切换时，短时间内可能允许接近 `2 × LIMIT` 的流量。
- 高流量策略和 404 策略需要不同设置时，应分别运行 ip4limit 进程。
- 404 在到达 MinIO 后才会被记录。后端需要短暂缓存 `429` 结果，或由收到 Webhook 的其他组件阻止后续请求。
