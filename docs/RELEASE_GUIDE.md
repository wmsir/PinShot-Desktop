# 瞬贴 PinShot Desktop 云端构建、签名公证与发布指南

> **适用仓库**：`wmsir/PinShot-Desktop`（独立私有仓库，与鸿蒙版 `wmsir/PinShot` 完全隔离）  
> **开发与维护**：FWPT.CN（`admin@fwpt.cn`）  
> **工程规范**：所有正式 Release 编译与打包均在 **GitHub Actions 云端**（`ubuntu-24.04` / `windows-latest` / `macos-latest`）执行，**严禁在本地执行 `cargo build` / `cargo tauri build` 产生重型编译缓存**。

---

## 1. 日常本地轻量校验（零 Rust 编译）

在提交代码或触发云端 CI 之前，本地仅允许执行轻量级 Node/前端静态校验（<5 秒，不产生 `target/`）：

```powershell
# 1. 全项目静态一致性与合规校验（Workspace、Tauri 配置、图标头、invoke<->command 1:1、无违禁词、无障碍、v1.0.3 资产）
node scripts/verify_desktop_project.mjs

# 2. Ed25519 商业授权服务端全生命周期单元测试（签发/3设备上限/换机解绑/Ed25519验签/退款撤销/防明文落盘）
node --test server/license_server.test.mjs

# 3. 前端 Svelte 5 类型检查与 Vitest 单元测试
Push-Location ui
npm ci
npm run check
npm test
Pop-Location
```

> 若本地调试临时运行过 `npm run build`，提交前请清理 `ui/dist/`，确保仓库工作区干净。

---

## 2. GitHub Actions 云端 CI 与多平台发布流水线

### 2.1 持续集成（`.github/workflows/ci.yml`）
- 触发：`push` (`main`)、`pull_request` (`main`)、`workflow_dispatch`。
- **Job 1 `frontend-and-static`**（`ubuntu-24.04`）：运行 `verify_desktop_project.mjs`、`node --test server/license_server.test.mjs`、`npm ci`、`npm run check`、`npm test`、`npm run build`，并上传 `ui/dist` 供后端编译嵌入。
- **Job 2 `rust-check-matrix`**（`ubuntu-24.04` × `windows-latest` × `macos-latest`）：三端并行运行 `cargo test --workspace` 与 `cargo clippy --workspace --all-targets -- -D warnings`，完整验证 Windows WinRT/Media Foundation/WASAPI、macOS Vision/AVFoundation Objective-C 桥接与 Linux 适配层。

### 2.2 正式版本发布（`.github/workflows/release.yml`）
- 触发：推送 `v*` 标签（如 `v1.0.3`）或手动 `workflow_dispatch`。
- **并行打包产物**：
  - **Windows x64**：`PinShot-<ver>-windows-x64-setup.exe`（NSIS 安装包）、`PinShot-<ver>-windows-x64.msi`（企业 MSI）、`PinShot-<ver>-windows-x64-portable.exe`（免安装绿色便携版）。
  - **macOS Apple Silicon (arm64)**：`PinShot-<ver>-macos-arm64.dmg`（以及签名模式下 `.app.tar.gz` + `.sig`）。
  - **macOS Intel (x64)**：`PinShot-<ver>-macos-x64.dmg`（以及签名模式下 `.app.tar.gz` + `.sig`）。
  - **统一清单与校验**：`latest.json`（Tauri v2 自动更新清单）与 `SHA256SUMS.txt`。
- **私有仓库安全触发原则**：遵循工作区 `try/finally` 规范，临时切换仓库为 `public` 触发云端 Actions 后，无论成功与否都在 `finally` 中强制恢复 `private=True` 并二次核验。

---

## 3. 代码签名、公证与自动更新 Secrets 配置

未配置签名 Secrets 时，流水线自动降级为社区未签名构建（跳过 `createUpdaterArtifacts` 报错，保证 CI 始终可产出安装包）；正式面向公众分发前，请按需在 GitHub Repository Secrets 中配置以下密钥：

### 3.1 Tauri v2 自动更新签名密钥（v1.2.0 已启用生产 Minisign 密钥 `629CC0F0254C48E0`）
使用 Tauri CLI 离线生成一对 Ed25519/Minisign 更新密钥：
```bash
npx @tauri-apps/cli@2 signer generate -w ~/.tauri/pinshot-updater.key
```
1. `src-tauri/tauri.conf.json` 已开启 `bundle.createUpdaterArtifacts: true` 并内置生产 Minisign 公钥 `629CC0F0254C48E0`（`plugins.updater.pubkey`）。
2. 在 GitHub Secrets 中配置：
   - `TAURI_SIGNING_PRIVATE_KEY`：私钥文件完整文本。
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`：私钥口令（如未设口令可留空）。
3. 发布完成后，将 Release 中的 `latest.json` 与对应平台签名更新包（`.nsis.zip` / `.app.tar.gz` + `.sig`）同步至 `https://fwpt.cn/downloads/pinshot-desktop/`，应用内设置页「检查更新」（`check_for_updates`）与「立即安装更新」（`install_app_update`）即可直接完成下载验签、安装与重启。

### 3.2 Windows EV / OV 代码签名（消除 SmartScreen 拦截）
支持以下两种主流方式：
- **Azure Trusted Signing / 云端 KMS 签名**（推荐）：在 `src-tauri/tauri.conf.json` 的 `bundle.windows.signCommand` 配置 `signtool` + `Azure.CodeSigning.Dlib.dll`，在 GitHub Secrets 中配置 `AZURE_TENANT_ID`、`AZURE_CLIENT_ID`、`AZURE_CLIENT_SECRET`。
- **传统 PFX 证书**：将 Base64 编码的 `.pfx` 与口令存入 `WINDOWS_CERTIFICATE` / `WINDOWS_CERTIFICATE_PASSWORD`，并在 Windows 构建步骤调用 `signtool.exe sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256`。

### 3.3 macOS Apple Developer ID 签名与公证（消除 Gatekeeper 拦截）
在 GitHub Secrets 中配置以下 6 项官方 Tauri v2 环境变量（`release.yml` 已原生透传）：
- `APPLE_CERTIFICATE`：Base64 编码的 `Developer ID Application` `.p12` 证书
- `APPLE_CERTIFICATE_PASSWORD`：`.p12` 导出密码
- `APPLE_SIGNING_IDENTITY`：如 `Developer ID Application: FWPT.CN (TEAMID)`
- `APPLE_ID`：Apple Developer 账号邮箱
- `APPLE_PASSWORD`：App 专用密码（App-Specific Password）
- `APPLE_TEAM_ID`：10 位 Apple Team ID

> **未公证开发预览版临时运行提示**：在接入 Apple Developer ID 之前，若 macOS 提示“无法验证开发者”，用户可在终端执行一次 `xattr -cr "/Applications/PinShot.app"` 后打开。

---

## 4. Ed25519 商业授权服务端部署（`server/license_server.mjs`）与退款流程

1. **生成生产密钥对**：
   ```bash
   node server/license_server.mjs --keygen
   ```
   仅将输出的 `DEFAULT_LICENSE_PUBLIC_KEY: [u8; 32]` 写入 `crates/pinshot-core/src/license.rs`；PKCS#8 私钥仅存于生产服务器密钥目录（权限 `0600`），严禁进入任何仓库或 CI 日志。
2. **启动零依赖授权与订单服务端**（详细部署、Docker 镜像与接口说明见 [`server/README.md`](../server/README.md)）：
   - 通过 `server/Dockerfile`（`alpine:3.20` + `nodejs`）部署至生产节点并反代至 `https://fwpt.cn/pinshot-api`，配置 `NODE_ENV=production`、`PINSHOT_ADMIN_TOKEN`、`PINSHOT_PAYMENT_WEBHOOK_SECRET`、`PINSHOT_ED25519_PRIVATE_KEY_PATH`、`PINSHOT_AUTH_ISSUER=https://fwpt.cn/auth` 与 `PINSHOT_LICENSE_STORE_PATH`。
   - 支持统一 2 档商业方案（`GET /api/v1/plans`：`¥11 / 年` 按年订阅、`¥30` 永久买断 + 满 3 年自动升级永久，兼容旧版客户端历史方案 ID）、FWPT OneID 2.0 RS256 JWKS 账号鉴权（`/api/v1/account/{entitlements,claim-code,activate-device,unbind-device}`）、微信/支付宝在线下单与回调发卡/累加续期/退款精准回退（`/api/v1/orders/*`、`/api/v1/webhooks/payment`）、30 天滚动离线有效期心跳（`/api/v1/license/heartbeat`，支持已过期年度令牌续期升级刷新）以及完整支持多时长（1/2/3 年/永久/自定义）与批量（1–50 枚）制码的 `/api/v1/license/{issue,activate,deactivate,revoke,verify}`。
   - 客户端默认对接 `https://fwpt.cn/pinshot-api`，同时完整保留纯离线 `PINSHOT1.` 激活能力。
3. **授权载荷与安全规范**：
   - 永久买断（`pro_lifetime`，默认展示 `¥30`，含 v1.x 全版本更新）：签发 `tier = "pro_lifetime"`、`expiresAt = 0`（满 3 年自动升级记录附带 `autoUpgradedToLifetime = true`、`cumulativeYears >= 3`）。
   - 按年订阅（`pro_yearly`，默认展示 `¥11 / 年`）：激活后签发有效毫秒时间戳 `expiresAt > issuedAt`（未激活库存码 `status = "unactivated"` 自客户端首次激活起算有效期；累计满 3 年自动升级为 `pro_lifetime`）。
   - 磁盘账本仅存 SHA-256 哈希、AES-256-GCM 密文与脱敏尾号，采用临时文件 + `rename` 原子写入，并自动保留最近 30 天每日滚动备份（`<storeDir>/backups/licenses-YYYY-MM-DD.json`）。
4. **售后与退款**：用户通过 `admin@fwpt.cn` 提交订单号与设备脱敏 ID 后，工作日在 2 个工作日内核实并通过 `POST /api/v1/license/revoke` 办理退款撤销；官网介绍、隐私条款与用户协议见 https://fwpt.cn/pinshot.html 、https://fwpt.cn/pinshot-privacy.html 与 https://fwpt.cn/pinshot-terms.html 。

---

## 5. 发版前 Checklist

> **v1.4.0 统一定价与满 3 年自动升级永久版本说明**：全面升级为简洁 2 档统一定价——**按年订阅 `¥11 / 年`**（最多 3 台电脑，续费或叠加激活码累计满 **3 年**即刻自动升级为永久专业版）与**永久买断 `¥30`**（立省 ¥3，含 v1.x 全部更新）；新增后台多时长（1 年 / 2 年 / 3 年自动永久 / 永久 / 自定义天数）与 1–50 枚批量激活码签发、首次激活起算有效期、账号/访客三路径叠加升级、退款精准回退、过期年度令牌心跳无感升级刷新及旧版客户端方案 ID 平滑兼容。授权服务端 `server/license_server.mjs` 同步升级至 **`1.4.0`**，发版时需同步重建部署 `pinshot-license-server:1.4.0` 容器。

- [ ] 桌面端 `Cargo.toml`（workspace version）、`src-tauri/tauri.conf.json`、`ui/package.json`、`ui/package-lock.json`、`ui/src/lib/types.ts`、`crates/pinshot-core/src/types.rs` 与 `server/license_server.mjs` 版本号（`1.4.0`）完全一致，`DEFAULT_LICENSE_PUBLIC_KEY` 为正式公钥 `59f374e3...`，`plugins.updater.pubkey` 为正式 Minisign 公钥 `629CC0F0254C48E0` 且 `createUpdaterArtifacts: true`。
- [ ] `node scripts/verify_desktop_project.mjs` 返回 **0 errors, 0 warnings**。
- [ ] `node --test server/license_server.test.mjs` 100% PASS。
- [ ] `ci.yml` 全部 4 个任务（前端 + 授权服务端测试 + Ubuntu/Windows/macOS Rust 测试与 Clippy）100% GREEN。
- [ ] `release.yml` 产出的 Windows（NSIS/MSI/Portable）与 macOS（arm64/x64 DMG）及 `latest.json`、`SHA256SUMS.txt` 下载校验无误。
- [ ] `wmsir/PinShot-Desktop` 已恢复 `private=True`，且未触碰 `c:\project\fwpt\pinshot\`（鸿蒙仓库）。
