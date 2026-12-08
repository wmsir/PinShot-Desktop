# 瞬贴 PinShot Desktop — Ed25519 商业授权服务端

> **定位**：零外部依赖（Node.js `>= 20` 内置 `node:crypto` Ed25519）的生产级桌面端授权签发、设备数管理与退款撤销后端。  
> **字节级客户端对齐**：签发的离线凭证严格遵循 `crates/pinshot-core/src/license.rs` 的 `PINSHOT1.<base64url_payload>.<base64url_ed25519_sig>` 协议，客户端激活后即可长期离线验签使用。  
> **运营主体**：包头市青山区精诚科创网络科技工作室（`admin@fwpt.cn`）

---

## 1. 生成生产级 Ed25519 密钥对

```bash
node server/license_server.mjs --keygen
```

输出包含：
1. **PKCS#8 PEM 私钥**：仅保存在服务端安全密钥库 / 环境变量 `PINSHOT_ED25519_PRIVATE_KEY_PEM`（严禁提交至任何仓库或写入日志）。
2. **`DEFAULT_LICENSE_PUBLIC_KEY: [u8; 32]` Rust 常量代码**：粘贴至 `crates/pinshot-core/src/license.rs` 中，由云端 Release 编入正式客户端。

---

## 2. 环境变量与启动方式

| 环境变量 | 必填 | 默认值 | 说明 |
| :--- | :---: | :--- | :--- |
| `NODE_ENV` | 推荐 `production` | — | 为 `production` 时强制校验私钥与管理口令，拒绝临时密钥启动 |
| `HOST` | 否 | `127.0.0.1` | 监听地址（建议仅监听本机回环，前置 Nginx / Caddy 提供 HTTPS） |
| `PORT` | 否 | `8788` | 监听端口 |
| `PINSHOT_ADMIN_TOKEN` | **是** | — | `/issue` 与 `/revoke` 管理接口 Bearer Token（建议 32 字节以上随机串） |
| `PINSHOT_ED25519_PRIVATE_KEY_PEM` | **四选一** | — | PKCS#8 PEM 私钥文本（支持 `\n` 转义） |
| `PINSHOT_ED25519_PRIVATE_KEY_PATH` | **四选一** | — | PKCS#8 PEM 私钥文件路径（建议权限 `0600`） |
| `PINSHOT_ED25519_SEED_HEX` | **四选一** | — | 64 位十六进制原始 32 字节 Ed25519 种子 |
| `PINSHOT_ED25519_SEED_B64` | **四选一** | — | Base64 / Base64URL 编码的原始 32 字节 Ed25519 种子 |
| `PINSHOT_LICENSE_STORE_PATH` | 否 | `./server/data/licenses.json` | 原子写入（临时文件 + `rename`）的授权账本路径 |

### 生产启动示例（配合 HTTPS 反向代理）

```bash
export NODE_ENV=production
export HOST=127.0.0.1
export PORT=8788
export PINSHOT_ADMIN_TOKEN="$(openssl rand -hex 32)"
export PINSHOT_ED25519_PRIVATE_KEY_PATH="/etc/pinshot/ed25519_private.pem"
export PINSHOT_LICENSE_STORE_PATH="/var/lib/pinshot/licenses.json"

node server/license_server.mjs
```

---

## 3. HTTP API 契约

### 3.1 `GET /healthz`
返回服务健康状态、版本号、公钥指纹与账本记录数。

### 3.2 `POST /api/v1/license/issue`（管理员鉴权）
Header：`Authorization: Bearer <PINSHOT_ADMIN_TOKEN>`

```json
{
  "tier": "pro_lifetime",
  "maxDevices": 3,
  "licenseeHint": "u***@example.com",
  "orderRef": "ORD-2026-0001"
}
```
> 签发按年订阅（`pro_yearly`）时必须提供 `expiresAt`（毫秒时间戳）或 `durationDays`（例如 `365`）。响应仅在签发当次返回明文 `licenseCode`（如 `PS-XXXX-XXXX-XXXX-XXXX`）与未绑定设备的 `offlineToken`；服务端磁盘账本仅存 SHA-256 哈希与脱敏尾号。

### 3.3 `POST /api/v1/license/activate`
```json
{
  "licenseCode": "PS-XXXX-XXXX-XXXX-XXXX",
  "deviceId": "<客户端设备ID>",
  "deviceLabel": "Workstation"
}
```
- 同一设备重复激活保持幂等。
- 达到 `maxDevices`（默认 `3` 台）时返回 `409`（`DEVICE_LIMIT_REACHED`）。
- 激活成功后返回绑定当前 `deviceId` 的 Ed25519 签名令牌（`licenseToken` / `token` = `PINSHOT1.<payload>.<sig>`），客户端写入系统凭据库后即可完全离线使用。

### 3.4 `POST /api/v1/license/deactivate`
```json
{
  "licenseToken": "PINSHOT1.<payload>.<sig>",
  "deviceId": "<客户端设备ID>"
}
```
支持凭 `licenseToken`（强制验签且校验 `deviceId` 归属）或 `licenseCode` 释放当前设备席位，以便在新电脑上迁移激活。

### 3.5 `POST /api/v1/license/revoke`（管理员鉴权）
Header：`Authorization: Bearer <PINSHOT_ADMIN_TOKEN>`
```json
{
  "licenseId": "LIC-2026-XXXXXXXX",
  "reason": "refund_approved"
}
```
用于处理退款/拒付撤销，立即清空已绑定设备并阻断后续 `/activate` 与 `/verify`。

### 3.6 `POST /api/v1/license/verify`
```json
{
  "licenseToken": "PINSHOT1.<payload>.<sig>",
  "deviceId": "<客户端设备ID>"
}
```
校验 Ed25519 签名、有效期、服务端退款撤销状态与当前设备绑定状态。

---

## 4. 安全设计与本地测试

- **零明文密钥落盘**：账本文件 `licenses.json` 仅保存 `codeHash` / `deviceIdHash`（SHA-256）及 `maskSensitiveId()` 脱敏尾号，不保存原始授权码、原始设备指纹或管理员口令。
- **常量时间鉴权**：管理员口令对比使用 `crypto.timingSafeEqual`。
- **原子持久化**：账本写入采用同目录临时文件 + `fs.renameSync`，避免进程异常退出导致 JSON 截断。

运行完整自动化测试：

```bash
node --test server/license_server.test.mjs
```
