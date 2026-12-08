# 瞬贴 PinShot Desktop — 商业授权、账号绑定与在线订单服务端 (`v1.1.1`)

> **定位**：零外部依赖（Node.js `>= 20` 内置 `node:crypto` Ed25519 + RS256 JWKS）的生产级桌面端授权签发、FWPT OneID 2.0 账号绑定、在线订单核验、30 天滚动离线租约与防滥用换机限频后端。  
> **字节级客户端对齐**：签发的离线凭证严格遵循 `crates/pinshot-core/src/license.rs` 的 `PINSHOT1.<base64url_payload>.<base64url_ed25519_sig>` 协议。  
> **线上地址**：`https://fwpt.cn/pinshot-api` ｜ **维护方**：FWPT.CN（`admin@fwpt.cn`）

---

## 1. 4 档商业方案（`GET /api/v1/plans`）

| `planId` | 方案名称 | 价格 | 等级 | 覆盖范围 | 最大绑定设备数 |
| :--- | :--- | :---: | :--- | :--- | :---: |
| `desktop_yearly` | 桌面版 · 按年订阅 | ¥18 / 年 | `pro_yearly` | `desktop` | 3 台 |
| `desktop_lifetime` | 桌面版 · v1.x 永久买断 | ¥48 | `pro_lifetime` | `desktop` | 3 台 |
| `all_yearly` | 全平台通享 · 按年订阅 | ¥28 / 年 | `pro_yearly` | `all_platforms` | 5 台 |
| `all_lifetime` | 全平台通享 · v1.x 永久买断 | ¥68 | `pro_lifetime` | `all_platforms` | 5 台 |

---

## 2. 防滥用与离线体验设计

- **30 天滚动签名离线租约（`leaseExpiresAt`）**：每次在线激活或静默心跳续期（`POST /api/v1/license/heartbeat`）签发带 30 天租约截止时间戳的 Ed25519 令牌（按年订阅自动截断至 `expiresAt`）。离线 30 天内丝滑可用；启动联网时自动续期 30 天，若该设备已被远程解绑或订单已退款，心跳立即返回 `action: "revoke"`。
- **滑动窗口换机解绑限额**：每个授权在最近 **30 天内最多解绑 2 次**、**365 天内最多解绑 6 次**（超限返回 `429 UNBIND_RATE_LIMITED` 与下次可用时间戳）；同设备重装/重登幂等刷新（不占新席位、不消耗解绑次数）。
- **并发写队列 + 按 IP 滑动窗口限流**：所有账本写操作通过串行队列原子落盘，一般接口 `60 req/min`、敏感激活/归集/下单接口 `12 req/min`。
- **零明文密钥落盘**：账本文件 `licenses.json` 仅存 `codeHash` / `deviceIdHash` / `huaweiPurchaseHash`（SHA-256）及 `maskSensitiveId()` 脱敏尾号。

---

## 3. 环境变量与 Docker 部署

| 环境变量 | 必填 | 默认值 | 说明 |
| :--- | :---: | :--- | :--- |
| `NODE_ENV` | 生产推荐 `production` | — | 生产模式强制校验私钥与管理口令 |
| `HOST` / `PORT` | 否 | `127.0.0.1` / `8788` | 监听地址与端口（Docker 内默认 `0.0.0.0:8788`） |
| `PINSHOT_ADMIN_TOKEN` | **是** | — | 管理接口（`/issue`、`/revoke`、`/orders/confirm`）Bearer Token |
| `PINSHOT_PAYMENT_WEBHOOK_SECRET` | 推荐 | — | `POST /api/v1/webhooks/payment` 的 `X-PinShot-Signature: sha256=<hmac>` 密钥 |
| `PINSHOT_ED25519_PRIVATE_KEY_PEM` / `_PATH` / `_SEED_HEX` / `_SEED_B64` | **四选一** | — | Ed25519 签名私钥 |
| `PINSHOT_AUTH_ISSUER` | 否 | `https://fwpt.cn/auth` | FWPT OneID 2.0 签发方 `iss` |
| `PINSHOT_AUTH_JWKS_URL` | 否 | `${PINSHOT_AUTH_ISSUER}/.well-known/jwks.json` | RS256 JWKS 公钥集地址（5 分钟缓存 + 未知 `kid` 自动刷新） |
| `PINSHOT_LICENSE_STORE_PATH` | 否 | `./server/data/licenses.json` | 原子写入的授权与订单 JSON 账本路径 |
| `PINSHOT_TRUST_PROXY` | 反代时 `1` | `0` | 信任 Nginx `X-Real-IP` / `X-Forwarded-For` |

### 构建轻量 Alpine 容器

```bash
docker build -t pinshot-license-server:1.1.0 -f server/Dockerfile server/
```

---

## 4. API 契约总览

- `GET /healthz` — 健康检查、版本号、公钥指纹、记录数与订单数
- `GET /api/v1/plans` — 4 档商业方案与防滥用策略元数据
- `POST /api/v1/orders/create`（OneID Bearer）— 创建微信/支付宝待支付订单（`ORD-YYYYMMDD-XXXXXX`）
- `GET /api/v1/orders/:orderId`（OneID 本人或 Admin Bearer）— 查询订单与自动入账授权状态
- `POST /api/v1/orders/confirm`（Admin Bearer）— 幂等确认付款并自动签发绑定至下单账号
- `POST /api/v1/webhooks/payment`（HMAC 或 Admin Bearer）— `event: "paid"` 自动发卡 / `event: "refund"` 立即撤销关联授权
- `POST /api/v1/iap/huawei/sync`（OneID Bearer）— 登记华为应用市场鸿蒙端内购桥接（全平台 SKU 同步跨端权益，单端 SKU 透明标注）
- `GET /api/v1/account/entitlements`（OneID Bearer）— 查询账号下授权、绑定设备列表、剩余解绑次数及近期订单
- `POST /api/v1/account/claim-code`（OneID Bearer）— 将未归属的独立 `PS-XXXX` 授权码归集到当前账号（拒绝跨账号抢绑）
- `POST /api/v1/account/activate-device`（OneID Bearer）— 自动选取最优有效授权激活/刷新本机并下发 30 天租约令牌
- `POST /api/v1/account/unbind-device`（OneID Bearer）— 远程解绑指定设备（校验 2/30 天 & 6/365 天限额）
- `POST /api/v1/license/heartbeat` — 刷新 30 天滚动离线租约或下发远程解绑/退款撤销指令
- `POST /api/v1/license/{issue,activate,deactivate,revoke,verify}` — 完整向后兼容的独立授权码管理接口

运行完整自动化测试：

```bash
node --test server/license_server.test.mjs
```
