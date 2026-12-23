# PinShot 上架 Google Play Store 与 Apple App Store 完整审核与提交手册 (`v1.12.12`)

本文档涵盖 **瞬贴 PinShot** 移动端（Android `play` 渠道包与 iOS / iPadOS 原生客户端）上架 **Google Play Console** 与 **Apple App Store Connect** 所需的全部技术配置、商品 ID、隐私合规声明与审核注意事项。

---

## 一、全平台统一商店内购商品 ID 与权益口径

| 商品 ID | 类型 | 建议定价（CNY / USD） | 权益范围 |
| :--- | :--- | :--- | :--- |
| `cn.fwpt.pinshot.pro.yearly` | 自动续期按年订阅（含 7 天免费试用） | ¥11 / 年（`$1.99/yr`） | 解锁无限贴图分组、高清录屏与视频转 GIF、滚动长图拼接、端侧离线 OCR 与智能脱敏、美化水印、SOP 手册、个人图床云同步、离线双语字幕精听、云盘/NAS 刮削海报墙、外挂字体渲染与画质增强 |
| `cn.fwpt.pinshot.pro.lifetime` | 非消耗型一次性买断 | ¥30（`$4.99`） | 一次买断永久解锁 v1.x 全部专业功能 |

- **免费核心功能（永久免费，无需付费墙前置拦截）**：图片导入与 15 项标注（含手动马赛克与模糊打码）、5 张置顶贴图、16× 像素取色、离线扫码、多图转 PDF、双图对比、智能剪贴板（10 项转换与队列）、提词器、全格式本地音视频播放、基础外挂 SRT/VTT/ASS/LRC 字幕、触控手势与倍速/逐帧控制、播放队列与循环模式、音效均衡器预设、后台音频播放与蓝牙耳机/外接键盘快捷键。
- **商店支付合规铁律**：
  - **Android `play` 渠道（`.aab`）**：仅使用官方 `Google Play Billing Library 7.1.1`，通过 `BuildConfig.ALLOW_EXTERNAL_ACTIVATION_CODE = false` 彻底移除官网购买链接、第三方支付与激活码输入入口。
  - **iOS / iPadOS 客户端**：仅使用苹果原生 `StoreKit 2`（`Product.products` / `purchase()` / `Transaction.currentEntitlements` / `AppStore.sync()` 恢复购买），完整展示自动续期取消说明与隐私/服务条款链接，无任何外部购买引导。

---

## 二、Google Play Store 上架清单（Android `play` Flavor）

### 1. 构建产物与技术要求（均已由 CI 自动验证）
- **安装包格式**：Android App Bundle — `PinShot-<version>-android-play.aab`（由 GitHub Actions `bundlePlayRelease` 使用正式上传密钥签名生成）。
- **包名（Application ID）**：`cn.fwpt.pinshot.mobile`
- **Target SDK / Min SDK**：`targetSdk = 35`（Android 15），`minSdk = 26`（Android 8.0）。
- **代码压缩与混淆**：已启用 `isMinifyEnabled = true`、`isShrinkResources = true` 与 `android/app/proguard-rules.pro`。
- **16 KB 内存页对齐（Android 15+ 强校验）**：`packaging { jniLibs { useLegacyPackaging = false } }` 已配置。
- **网络安全配置**：`src/play/res/xml/network_security_config.xml` 默认全局禁止明文 HTTP（`cleartextTrafficPermitted="false"`），仅允许 `.local` / `.lan` / `localhost` 局域网自建 NAS（Emby/Jellyfin/WebDAV）访问。
- **自适应图标**：已配置 `mipmap-anydpi-v26/ic_launcher.xml` 与 `ic_launcher_round.xml`。
- **后台播放与前台服务声明**：已声明 `FOREGROUND_SERVICE_MEDIA_PLAYBACK` 与 `PinShotMediaPlaybackService`（Media3 `MediaSessionService`），锁屏控制与蓝牙耳机按键开箱即用。

### 2. Google Play Console 后台配置步骤
1. **创建应用**：名称 `PinShot 全能影音与精听`，默认语言简体中文 / 英语，类别 `视频播放和编辑`。
2. **Play 应用签名（Play App Signing）**：首次上传 `.aab` 时启用 Google 托管应用签名，将本地 RSA-2048 密钥作为 Upload Key。
3. **变现 → 商品 / 订阅**：
   - 在「订阅」中新建 `cn.fwpt.pinshot.pro.yearly`，配置 1 年基础方案 + 7 天免费试用优惠。
   - 在「应用内商品」中新建一次性商品 `cn.fwpt.pinshot.pro.lifetime`。
4. **应用内容 → 数据安全（Data Safety）**：
   - **是否收集或共享用户数据**：填 **否**（所有本地音视频解码、字幕解析、词典查询与学习生词本均 100% 在设备本地完成；用户主动配置的自建 NAS/WebDAV 凭据仅存于设备本地加密存储，不上传开发者服务器）。
   - **隐私政策链接**：`https://fwpt.cn/pinshot-privacy.html`
   - **数据删除路径**：应用内「设置/Pro → 清除本机全部缓存、片源与学习数据」一键清除。
5. **前台服务权限说明（Foreground Service Permissions）**：
   - 勾选 `Media playback`：用于在切后台或锁屏时继续播放本地/局域网音频与网课精听，并通过系统通知栏提供播放/暂停/切歌控制。

---

## 三、Apple App Store 上架清单（iOS / iPadOS 原生 SwiftUI 客户端）

### 1. 工程位置与生成步骤
工程位于 `pinshot-desktop/ios/`，采用 **XcodeGen + Swift Package Manager** 零污染管理：

```bash
cd pinshot-desktop/ios
brew install xcodegen        # 如本机尚未安装
xcodegen generate            # 生成 PinShot.xcodeproj（自动关联 PinShotCore 与 MobileVLCKit 3.7.3）
open PinShot.xcodeproj
```

- **Bundle Identifier**：`cn.fwpt.pinshot.ios`
- **支持设备**：Universal（iPhone + iPad，`TARGETED_DEVICE_FAMILY: "1,2"`），最低部署目标 **iOS 16.0**。
- **核心引擎**：`AVPlayer`（含 `AVPictureInPictureController` 原生画中画）+ `MobileVLCKit 3.7.3`（通吃 MKV/AVI/RMVB/FLAC/APE/DTS 等全格式离线软硬解）。
- **App Icon**：已内置不透明 RGB 1024×1024 `AppIcon-1024.png`（无 Alpha 透明通道）。

### 2. 已内置的 Apple 审核硬性合规文件
- **`Info.plist`**：
  - `ITSAppUsesNonExemptEncryption = false`（免除出口加密审批等待）
  - `UIBackgroundModes = ["audio"]`（配合 `AVAudioSession` `.playback` + `MPNowPlayingInfoCenter` + `MPRemoteCommandCenter`）
  - `NSLocalNetworkUsageDescription`、`NSPhotoLibraryUsageDescription`、`NSAppleMusicUsageDescription` 清晰中文用途说明
  - `NSAppTransportSecurity`：`NSAllowsArbitraryLoads = false`，仅开启 `NSAllowsLocalNetworking = true` 允许局域网 NAS
- **`PrivacyInfo.xcprivacy`（iOS 17+ 强制隐私清单）**：
  - `NSPrivacyTracking = false`
  - 准确声明 Required Reason API：`CA92.1`（`UserDefaults` 仅存本机偏好与生词本）、`C617.1`（本地媒体文件时间戳读取）
- **`PinShot.storekit`**：内置本地 StoreKit 2 测试配置，可在 Xcode Simulator 中离线完整回归订阅、永久买断与恢复购买流程。

### 3. App Store Connect 提交步骤
1. 在 Apple Developer Portal 注册 App ID `cn.fwpt.pinshot.ios`，勾选 **In-App Purchase** 能力。
2. 在 App Store Connect 创建 App，配置内购商品：
   - 自动续期订阅组 `PinShot Pro` → `cn.fwpt.pinshot.pro.yearly`（1 年，7 天免费试用）
   - 非消耗型项目 → `cn.fwpt.pinshot.pro.lifetime`
3. 填写 **App 隐私（App Privacy）**：选择「不会从此 App 收集数据」，隐私政策 URL 填写 `https://fwpt.cn/pinshot-privacy.html`，支持 URL 填写 `https://fwpt.cn/pinshot.html`。
4. 在 Xcode 选择 `Any iOS Device (arm64)` → `Product → Archive` → `Distribute App → App Store Connect`（或使用 Transporter / Fastlane 上传 `.ipa`）。
5. **App Review Notes（审核备注模板）**：
   > PinShot is a local & self-hosted universal video/audio player with offline English bilingual subtitle study features.
   > - All local media playback, subtitles, speed/frame controls, equalizer presets, and background audio (`UIBackgroundModes: audio`) work completely offline without requiring login or account creation.
   > - Local Network access is only used when users manually enter their own WebDAV/Emby/Jellyfin/SMB NAS server addresses.
   > - In-App Purchases (`cn.fwpt.pinshot.pro.yearly` and `cn.fwpt.pinshot.pro.lifetime`) use StoreKit 2 exclusively, with a Restore Purchases button on the Settings/Pro tab.
