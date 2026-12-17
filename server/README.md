# 瞬贴 PinShot Desktop — 商业授权、账号绑定与在线订单服务端 (`v1.4.0`)

> **定位**：零外部依赖（Node.js `>= 20` 内置 `node:crypto` Ed25519 + RS256 JWKS + AES-256-GCM）的生产级桌面端授权签发、FWPT 账号绑定、访客/账号在线订单核验、30 天滚动离线授权、每日自动备份与防滥用换机限频后端。  
> **字节级客户端对齐**：签发的离线凭证严格遵循 `crates/pinshot-core/src/license.rs` 的 `PINSHOT1.<base64url_payload>.<base64url_ed25519_sig>` 协议。  
> **线上地址**：`https://fwpt.cn/pinshot-api` ｜ **维护方**：fwpt.cn（`admin@fwpt.cn`）

---

## 1. 统一 2 档商业方案与「满 3 年自动升级永久」规则（`GET /api/v1/plans`）

| `planId` | 方案名称 | 价格 | 等级 | 覆盖范围 | 最大绑定设备数 | 权益说明 |
| :--- | :--- | :---: | :--- | :--- | :---: | :--- |
| `pro_yearly` | 专业版 · 按年订阅 | ¥11 / 年 | `pro_yearly` | `desktop` | 3 台 | 累计满 **3 年**自动升级为永久专业版，绝不自动续扣 |
| `pro_lifetime` | 专业版 · 永久买断 | ¥30 | `pro_lifetime` | `desktop` | 3 台 | 一次买断立省 ¥3，含全部 v1.x 更新，未来 v2 享 5 折升级 |

- **旧版客户端平滑兼容**：`resolveCommercialPlan()` 自动将历史方案标识（`desktop_yearly` / `all_yearly` / `yearly` / `yearly_1y` → `pro_yearly` `¥11`；`desktop_lifetime` / `all_lifetime` / `lifetime` → `pro_lifetime` `¥30`）映射至统一最新价格。
- **全路径满 3 年自动升级永久**：账号在线续费（`confirmOrderAndMintLicense`，含退款精准回退）、账号归集多枚年度激活码（`/api/v1/account/claim-code`）及免登录设备叠加激活码（`/api/v1/license/activate` + `existingLicenseToken`）均统一累加年限，累计满 **3 年**即刻自动升级为 `pro_lifetime`（`expiresAt = 0`、`autoUpgradedToLifetime = true`），心跳接口可从已过期的旧年度令牌直接无感刷新为永久令牌。
- **后台多时长与批量制码（`POST /api/v1/license/issue`）**：支持配置 `durationYears`（`0` 永久 / `1..=10` 年，默认满 3 年自动签发为永久，可按需关闭 `autoUpgradeOnThreeYears`）、自定义 `durationDays`（`1..=3650`）、`startOnFirstActivation`（未绑定设备且未指定到期时间时默认从首次客户端激活起算有效期，未激活库存码状态为 `unactivated`）及 `quantity`（`1..=50` 枚单次原子批量生成）。

---

## 2. 防滥用、防共享与数据韧性设计

- **30 天滚动签名离线有效期（`leaseExpiresAt`）**：每次在线激活或静默心跳续期（`POST /api/v1/license/heartbeat`）签发带 30 天离线有效期的 Ed25519 令牌（按年订阅自动截断至 `expiresAt`）。离线 30 天内丝滑可用；启动联网时自动续期 30 天，若该设备已被远程解绑或订单已退款，心跳立即返回 `action: "revoke"`。
- **防离线令牌共享（`POST /api/v1/license/issue`）**：未提供 `deviceId` 时一律返回 `offlineToken: null`，杜绝未绑定设备且永不过期的万能离线令牌泄露；仅当管理员显式传入目标设备 `deviceId` 时，才签发绑定该设备且默认带 90 天离线有效期（`offlineLeaseDays` `7..=365`，显式 `allowUnboundedOffline: true` 除外）的 `offlineToken`，并同步计入 `activeDevices` 席位。
- **免登录访客下单与轮询自动解锁**：`POST /api/v1/orders/create` 支持可选 OneID Bearer 或免登录访客下单（仅在创建响应中一次性返回 24 字节 `guestAccessToken`，落盘仅存 SHA-256 哈希 `guestTokenHash`）；确认支付后，访客凭 `X-Order-Token` / `?token=` 轮询 `GET /api/v1/orders/:orderId` 即可获取授权码并在应用内自动激活。
- **滑动窗口换机解绑限额**：每个授权在最近 **30 天内最多解绑 2 次**、**365 天内最多解绑 6 次**（超限返回 `429 UNBIND_RATE_LIMITED` 与下次可用时间戳）；同设备重装/重登幂等刷新（不占新席位、不消耗解绑次数）。
- **并发写队列 + 按 IP 滑动窗口限流 + 每日滚动备份**：所有账本写操作通过串行队列原子落盘，每个 UTC 自然日自动在 `<storeDir>/backups/licenses-YYYY-MM-DD.json` 写入快照并保留最近 30 天；一般接口 `60 req/min`、敏感激活/归集/下单接口 `12 req/min`。
- **零明文密钥落盘**：账本文件 `licenses.json` 及每日备份仅存 `codeHash` / `deviceIdHash` / `guestTokenHash` / `huaweiPurchaseHash`（SHA-256）、AES-256-GCM 密文及 `maskSensitiveId()` 脱敏尾号。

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
| `PINSHOT_PORTAL_PROFILE_URL` | 否 | `https://fwpt.cn/api/v1/user/profile` | FWPT 门户超级管理员 JWT 校验接口（验证通过后按哈希缓存 60 秒） |
| `PINSHOT_LICENSE_STORE_PATH` | 否 | `./server/data/licenses.json` | 原子写入的授权与订单 JSON 账本路径 |
| `PINSHOT_TRUST_PROXY` | 反代时 `1` | `0` | 信任 Nginx `X-Real-IP` / `X-Forwarded-For` |

### 构建轻量 Alpine 容器

```bash
docker build -t pinshot-license-server:1.4.0 -f server/Dockerfile server/
```

---

## 4. API 契约总览

- `GET /healthz` — 健康检查、版本号、公钥指纹、记录数与订单数
- `GET /api/v1/plans` — 统一 2 档商业方案（`¥11 / 年`、`¥30` 永久买断 + `autoUpgradeYears: 3`）与防滥用策略元数据
- `GET /api/v1/admin/overview`（超级管理员：静态 Token / OneID 管理员 JWT / FWPT 门户超级管理员 JWT）— 付费客户数（排除已合并记录零重复统计）、待激活库存码、已合并记录、满 3 年自动永久数、已绑机器与平台分布、实收金额（含 UTC+8 今日统计）、待确认订单与换机风控总览
- `GET /api/v1/admin/licenses?status=&tier=&scope=&q=`（超级管理员）— 按状态（含 `active` / `unactivated` / `merged` / `expired` / `revoked`）/类型/范围/关键词检索付费授权及绑定机器明细
- `GET /api/v1/admin/orders?status=&q=`（超级管理员）— 按状态与关键词检索在线订单（含访客与账号订单，列表不泄露明文授权码与令牌哈希）
- `POST /api/v1/admin/devices/unbind`（超级管理员）— 管理员强制解绑指定设备（默认不扣除客户 30 天换机额度）
- `POST /api/v1/orders/create`（可选 OneID Bearer 或免登录访客）— 创建微信/支付宝待支付订单（`ORD-YYYYMMDD-XXXXXX`，访客模式一次性返回 `guestAccessToken`）
- `GET /api/v1/orders/:orderId`（OneID 本人、访客 `X-Order-Token` / `?token=` 或 Admin Bearer）— 查询订单状态；确认付款后向合法调用方返回 `licenseCode` 供客户端自动激活
- `POST /api/v1/orders/confirm`（Admin Bearer）— 幂等确认付款并自动签发授权（绑定账号或支持访客轮询激活）
- `POST /api/v1/webhooks/payment`（HMAC 或 Admin Bearer）— `event: "paid"` 自动发卡 / `event: "refund"` 立即撤销关联授权并清除订单授权码
- `POST /api/v1/iap/huawei/sync`（OneID Bearer）— 登记华为应用市场鸿蒙端内购桥接（全平台 SKU 同步跨端权益，单端 SKU 透明标注）
- `GET /api/v1/account/entitlements`（OneID Bearer）— 查询账号下授权、绑定设备列表、剩余解绑次数及近期订单
- `POST /api/v1/account/claim-code`（OneID Bearer）— 将未归属的独立 `PS-XXXX` 授权码归集到当前账号（拒绝跨账号抢绑）
- `POST /api/v1/account/activate-device`（OneID Bearer）— 自动选取最优有效授权激活/刷新本机并下发 30 天离线凭证
- `POST /api/v1/account/unbind-device`（OneID Bearer）— 远程解绑指定设备（校验 2/30 天 & 6/365 天限额）
- `POST /api/v1/license/heartbeat` — 刷新 30 天滚动离线有效期或下发远程解绑/退款撤销指令
- `POST /api/v1/license/{issue,activate,deactivate,revoke,verify}` — 独立授权码管理接口（`/issue` 未提供 `deviceId` 时不返回 `offlineToken`）

运行完整自动化测试：

```bash
node --test server/license_server.test.mjs
```
