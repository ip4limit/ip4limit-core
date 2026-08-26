# ip4limit 利用ガイド

> コストの高いバックエンド処理を守る、小さく高速な IPv4 判定サービスです。

## 解決する課題

同じユーザーが大容量ファイルのダウンロードやファイル生成 API を短時間に繰り返すと、帯域とサーバーコストが急増します。バックエンドは処理を始める前に、クライアントの IPv4 アドレスを ip4limit に渡します。

![ip4limit バックエンド判定フロー](../static/ip4limit-flow.svg)

- `200 OK`: 制限内なので通常処理を続けます。
- `429 Too Many Requests`: 制限超過のため、ダウンロードや高コスト処理を止めます。
- 応答がない場合は最大 100ms でタイムアウトし、通常処理を続ける fail-open を推奨します。

## 仕組み

```text
window_id = unix_timestamp_seconds / INTERVAL
```

各 IPv4 には現在の `window_id` と `count` だけを保存します。`LIMIT` 回目までは `200`、それ以降は `429` を返します。新しいウィンドウでその IP が再度呼ばれると、カウントがリセットされます。

## インストール 1 — 公式 Docker イメージ

本番環境では、再現可能なバージョンタグを固定することを推奨します。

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

バックエンドを同じ `backend-private` ネットワークへ接続し、`http://ip4limit:3000` を呼び出します。公開ポートは不要です。

## インストール 2 — Kubernetes

リポジトリを取得して共通マニフェストを適用します。

```bash
kubectl apply -f docs/kubernetes.yaml
```

マニフェストは公式 `0.1.0` イメージ、1 レプリカ、非公開 `ClusterIP`、ヘルスチェック、リソース制限、non-root 設定を使用します。クラスター内のバックエンドは `http://ip4limit:3000` を呼び出します。公開 Ingress や LoadBalancer は作成しないでください。

## インストール 3 — Git からビルド

Rust 1.86 以降が必要です。

```bash
git clone https://github.com/ip4limit/ip4limit-core.git
cd ip4limit-core
cargo build --locked --release
LIMIT=20 INTERVAL=60 ./target/release/ip4limit
```

## 設定

| 環境変数 | 必須 | デフォルト | 説明 |
| --- | --- | --- | --- |
| `LIMIT` | はい | — | ウィンドウごとの IPv4 別許可リクエスト数 |
| `INTERVAL` | はい | — | ウィンドウの秒数。0 より大きい値 |
| `PORT` | いいえ | `3000` | IPv4 リッスンポート |
| `BLOCKED_WEBHOOK_URL` | いいえ | — | IP が初めてブロックされたときに呼ぶ HTTP(S) URL |

## API を呼び出す

```bash
curl -i http://127.0.0.1:3000/check/203.0.113.10
curl -i http://127.0.0.1:3000/health
```

バックエンドは、信頼できるプロキシまたはサーバー設定から実際のクライアント IPv4 を取得してください。`/check/{ipv4}` は必ずプライベートネットワーク内だけで公開します。

## 推奨バックエンドロジック

```text
100ms 以内に 200 → 通常処理を続ける
100ms 以内に 429 → ダウンロードまたは高コスト処理を止める
タイムアウト/接続失敗 → 通常処理を続ける（fail open）
```

## ブロック Webhook

`BLOCKED_WEBHOOK_URL` を設定すると、各ウィンドウで IP が初めてブロックされたときに次の JSON を非同期送信します。

```json
{"ip":"203.0.113.10"}
```

Webhook は `/check` を待たせません。キューが満杯、または送信に失敗した場合は通知を破棄し、rate limiter の安定性を優先します。

## メモリと再起動

メモリ使用量は、起動後に確認したユニーク IPv4 数に応じて増えます。Docker では次のコマンドで確認できます。

```bash
docker stats ip4limit --no-stream
```

1 日 1 回再起動すると、メモリ上の状態とすべてのカウンターが初期化されます。
