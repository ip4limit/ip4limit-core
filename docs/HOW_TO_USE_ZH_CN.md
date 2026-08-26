# ip4limit 使用指南

> 一个小巧、快速的 IPv4 决策服务，用于保护高成本的后端操作。

## 它解决什么问题

当同一用户在短时间内反复请求大文件下载或文件生成接口时，服务器成本和带宽会迅速增加。后端在开始高成本操作之前，把客户端 IPv4 地址交给 ip4limit 检查。

![ip4limit 后端决策流程](../static/ip4limit-flow.svg)

- `200 OK`：仍在限制范围内，继续正常逻辑。
- `429 Too Many Requests`：已经超过限制，停止下载或高成本操作。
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

把后端连接到同一个 `backend-private` 网络，通过 `http://ip4limit:3000` 调用，无需公开端口。

仅在本地测试时，才把服务发布到回环地址：

```bash
docker run --rm \
  -e LIMIT=20 \
  -e INTERVAL=60 \
  -p 127.0.0.1:3000:3000 \
  kimc1992/ip4limit-core:0.1.0
```

当前文档对应的版本是 `0.1.0`。如果 `latest` 标签已经发布，并且你明确希望部署自动跟随后续版本，可以改用该标签。生产环境建议使用带版本号的标签。

### 2. 在 Kubernetes 上运行官方镜像

克隆仓库后应用共享清单：

```bash
kubectl apply -f docs/kubernetes.yaml
```

清单使用官方 `0.1.0` 镜像、单副本、私有 `ClusterIP`、健康检查、资源限制和 non-root 安全设置。集群内后端通过 `http://ip4limit:3000` 调用。不要创建公共 Ingress 或 LoadBalancer。

### 3. 克隆并构建

需要 Rust 1.86 或更高版本。

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo build --locked --release
LIMIT=20 INTERVAL=60 ./target/release/ip4limit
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
| `BLOCKED_WEBHOOK_URL` | 否 | — | IP 首次被阻止时调用的 HTTP(S) 地址 |

配置无效时，程序会在启动时给出明确错误。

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

在建立可信代理边界之前，绝不要接受客户端自行提供的 IP 请求头。

## 保护文件下载

开始大型或高成本下载之前，先让 ip4limit 检查用户地址。响应为 `429` 时，后端可以：

- 返回自己的 `429` 响应
- 拒绝生成签名下载 URL
- 跳过高成本的文件生成操作
- 记录安全事件

这能保护后端工作免受同一地址的重复请求影响。由于流量已经到达你的基础设施，它不能替代 CDN、防火墙或网络层 DDoS 防护。

## 阻止通知 Webhook

设置 `BLOCKED_WEBHOOK_URL` 后，每个窗口内某 IP 首次被阻止时，会异步发送：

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
