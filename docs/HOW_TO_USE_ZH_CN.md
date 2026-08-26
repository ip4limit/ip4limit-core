# ip4limit 使用指南

> 一个小巧、快速的 IPv4 决策服务，用于保护高成本的后端操作。

## 它解决什么问题

当同一用户在短时间内反复请求大文件下载或文件生成接口时，服务器成本和带宽会迅速增加。后端在开始高成本操作之前，把客户端 IPv4 地址交给 ip4limit 检查。

![ip4limit 后端决策流程](../static/ip4limit-flow.svg)

- `200 OK`：仍在限制范围内，继续正常逻辑。
- `429 Too Many Requests`：已经超过限制，停止下载或高成本操作。
- 如果没有响应，建议最多等待 100ms，然后继续正常逻辑（fail open）。

## 工作原理

```text
window_id = unix_timestamp_seconds / INTERVAL
```

每个 IPv4 地址只保存当前 `window_id` 和 `count`。前 `LIMIT` 次请求返回 `200`，之后返回 `429`。当该地址在新窗口再次访问时，计数会重置。

## 安装 1 — 官方 Docker 镜像

生产环境建议固定版本标签，以保证部署可重复。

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

## 安装 2 — Kubernetes

克隆仓库后应用共享清单：

```bash
kubectl apply -f docs/kubernetes.yaml
```

清单使用官方 `0.1.0` 镜像、单副本、私有 `ClusterIP`、健康检查、资源限制和 non-root 安全设置。集群内后端通过 `http://ip4limit:3000` 调用。不要创建公共 Ingress 或 LoadBalancer。

## 安装 3 — 从源码构建

需要 Rust 1.86 或更高版本。

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo build --locked --release
LIMIT=20 INTERVAL=60 ./target/release/ip4limit
```

## 配置

| 环境变量 | 必填 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `LIMIT` | 是 | — | 每个窗口中每个 IPv4 允许的请求数 |
| `INTERVAL` | 是 | — | 窗口长度（秒），必须大于 0 |
| `PORT` | 否 | `3000` | IPv4 监听端口 |
| `BLOCKED_WEBHOOK_URL` | 否 | — | IP 首次被阻止时调用的 HTTP(S) 地址 |

## 调用 API

```bash
curl -i http://127.0.0.1:3000/check/203.0.113.10
curl -i http://127.0.0.1:3000/health
```

后端必须从可信代理或服务器配置中取得真实客户端 IPv4。`/check/{ipv4}` 只能在私有网络中访问。

## 推荐的后端逻辑

```text
100ms 内返回 200 → 继续正常处理
100ms 内返回 429 → 阻止下载或高成本操作
超时/连接失败 → 继续正常处理（fail open）
```

## 阻止通知 Webhook

设置 `BLOCKED_WEBHOOK_URL` 后，每个窗口内某 IP 首次被阻止时，会异步发送：

```json
{"ip":"203.0.113.10"}
```

Webhook 不会延迟 `/check`。队列满或发送失败时会丢弃通知，优先保证限流服务稳定。

## 内存与重启

内存会随进程启动后见过的唯一 IPv4 数量增长。Docker 中可以这样查看：

```bash
docker stats ip4limit --no-stream
```

每天重启一次会清空内存状态和所有计数器。
