# 瞬贴 PinShot Desktop 技术架构说明

> **产品名称**：瞬贴 PinShot 桌面版（`cn.fwpt.pinshot.desktop`，v1.10.2）  
> **目标平台**：Windows 10/11 (x64)、macOS 12+ (Apple Silicon arm64 & Intel x64)（Linux 用于云端 CI 编译与单测）  
> **开发与维护**：FWPT.CN（`admin@fwpt.cn`）  
> **产品主页**：https://fwpt.cn/pinshot.html ｜ **隐私政策**：https://fwpt.cn/pinshot-privacy.html ｜ **用户协议**：https://fwpt.cn/pinshot-terms.html

---

## 1. 分层工作区架构（Rust Workspace + Tauri v2 + Svelte 5）

本仓库为完全独立的跨平台桌面工程，采用 **“纯算法核心 + 平台原生适配 + 零 FFmpeg 媒体引擎 + Tauri v2 多窗口宿主 + Svelte 5 高刷画布”** 五层解耦架构：

```text
pinshot-desktop/
├── Cargo.toml                  # Rust Workspace + Release 体积优化（LTO / strip / opt-level="s"）
├── crates/
│   ├── pinshot-core/           # 100% 纯 Rust 算法与领域模型（零 OS FFI，跨平台单测）
│   │   └── src/
│   │       ├── types.rs        # 统一 serde(camelCase) DTO 与 canonical_feature_tier_matrix()
│   │       ├── stitch.rs       # 滚动长截图（行亮度签名 / NCC 重叠 / 吸顶吸底排除 / 16000px 上限）
│   │       ├── gif_encoder.rs  # 中位切分 256 色量化 + LZW GIF89a 编码（32MB OOM 保护）
│   │       ├── beautifier.rs   # RGBA 一键美化（渐变背景/圆角/软阴影/窗框/水印）+ 多图拼图
│   │       ├── smart_snap.rs   # Sobel 梯度投影智能选区 + 暗色模式自适应 + NMS 去重
│   │       ├── pii_redact.rs   # 离线敏感信息智能脱敏（GB 11643 身份证 / Luhn 银行卡 / 手机 / 邮箱 / IP / Token）
│   │       ├── qr_scan.rs      # 纯 Rust 离线二维码解码（rqrr）+ URL 白名单 + Wi-Fi 转义解析
│   │       ├── filename.rs     # 自定义命名模板展开与非法文件名字符清理
│   │       ├── http_range.rs   # 纯 Rust HTTP Byte-Range 解析器（支撑 HTTP 206 MP4 拖拽播放）
│   │       ├── pdf_export.rs   # 纯 Rust 多页 PDF 1.4 导出器（1..=50 页 /DCTDecode + 精确字节偏移 xref，支持自适应与 A4）
│   │       ├── history_search.rs # 纯 Rust Unicode 安全全文搜字引擎与关键词上下文片段提取
│   │       ├── upload.rs       # 纯 Rust RFC 2104 HMAC-SHA256 / AWS SigV4 (S3/OSS/COS/R2) / WebDAV / 自定义图床与链接格式化
│   │       ├── guide_export.rs # 纯 Rust 图文操作手册生成器（响应式单文件 HTML5 + Markdown SOP + XSS/URL 安全过滤）
│   │       ├── video_studio.rs # 纯 Rust 演播室非破坏视频工程、点击聚类自动缩放、平滑光标、多段变速、Voice EQ 与 SRT/VTT 解析
│   │       └── license.rs      # Ed25519 离线授权验签 + 7 天自动防回拨试用评估 + 日志脱敏 mask_sensitive_id
│   ├── pinshot-platform/       # OS 原生能力适配层（按 target_os 条件编译）
│   │   └── src/
│   │       ├── common.rs       # xcap 多屏/窗口树采集、arboard 剪贴板、keyring 凭据库、dirs 下载目录、enigo 自动滚轮
│   │       ├── windows.rs      # 0 MB WinRT Windows.Media.Ocr 离线识字 + Win32 DPI 辅助
│   │       ├── macos.rs        # macOS 桥接层（Screen Recording / Accessibility 权限预检）
│   │       ├── macos_native.m  # Objective-C ARC 桥接：Apple Vision (zh-Hans/en-US) 0 MB 离线 OCR
│   │       └── linux.rs        # Linux trait 适配（支撑 Ubuntu CI 全量编译、单测与 Clippy）
│   └── pinshot-media/          # 零 FFmpeg 原生硬件音视频引擎 + 可选独立 FFmpeg 扩展管理
│       └── src/
│           ├── presets.rs      # 720p/1080p/2K × H.264/H.265 偶对齐码率策略与片段 GIF 采样点计算
│           ├── native_engine.rs# Windows Media Foundation + WASAPI 麦克风枚举/无锁 RMS 电平/AAC 混流 / macOS VideoToolbox + 区域 GIF
│           ├── media_macos.m   # AVFoundation 麦克风枚举/实时 RMS 回调/AAC 录屏、720p/HEVC 转码与任意时刻抽帧
│           └── ffmpeg_plugin.rs# 本机 FFmpeg 一键探测 + SHA-256 独立插件校验 + 裁剪倍速（严格 LGPL 进程隔离）
├── src-tauri/                  # Tauri v2 轻量多窗口桌面宿主
│   └── src/
│       ├── lib.rs              # 单实例锁、托盘菜单、动态全局热键（含 Ctrl+Alt+R 重复上次选区）、开机自启、pinshot:// 协议、CrashGuard
│       ├── state.rs            # 线程安全有界 PixelFrameStore、媒体流注册表、设置/历史/贴图分组、最近选区与分工具样式记忆
│       ├── windows.rs          # 预热隐身 overlay、无边框置顶 pin-*、外置穿透 recording-border、角标 toast、录屏/GIF/长图 HUD
│       └── commands/           # 按领域拆分的 typed #[tauri::command] 命令模块（含 PDF 导出、在线更新检查、在线授权激活）
├── server/                     # 零依赖 Node.js (>=20) 生产级 Ed25519 商业授权服务端（3 设备上限/换机解绑/退款撤销）
└── ui/                         # Svelte 5 (Runes) + TypeScript + Vite 6 + 120fps High-DPI Canvas2D
```

---

## 2. 关键性能与体验设计

### 2.1 `<40ms` 瞬时截屏与零 Base64 帧传输

1. **预热隐藏覆盖窗口（Pre-warmed Overlay）**：应用启动后在后台预创建透明无边框 `overlay` WebView 窗口；用户按下 `F1` / `Ctrl+Shift+A` 时，Rust 后端先通过 `xcap` 抓取目标屏幕原始帧并存入有界 `PixelFrameStore`，再瞬间展示预热窗口并触发渲染，彻底消除冷建窗口白屏。
2. **自定义二进制协议（帧 + HTTP 206 媒体流）**：
   - 截图帧：`pinshot://localhost/frame/<id>`（macOS/Linux）与 `http://pinshot.localhost/frame/<id>`（Windows），以 `<img crossOrigin="anonymous">` + `Access-Control-Allow-Origin: *` 零 Base64 直传。
   - 录屏视频：`pinshot://localhost/media/<id>` 与 `http://pinshot.localhost/media/<id>`，由 `pinshot-core::http_range` 解析 `Range` 请求头返回标准 **`206 Partial Content`**（`Content-Range` / `Accept-Ranges: bytes`），让录后工作台内的 HTML5 `<video controls>` 支持毫秒级进度拖拽与当前帧截取。
3. **120fps 高 DPI Canvas2D 标注、分工具样式记忆与桌面顺手交互**：`ui/src/lib/annotationEngine.ts` 支持全部 13 种工具（选择/矩形/椭圆/箭头/直线/画笔/荧光笔/步骤序号/文字/手动马赛克/手动模糊/聚光灯/像素标尺），每种工具独立记忆颜色与线宽（`toolStyles` 持久化），内置选区双击秒复制、右键智能重置/退出、选区内部整体拖拽、`Shift` 几何约束（正方/正圆/45° 吸附）、0 KB Web Audio 合成快门音效与非抢焦点右下角 `toast` 反馈窗；放大镜取色器在前端像素缓冲中 O(1) 同步采样，零跨进程 IPC。
4. **重复上次选区与动态全局热键**：每次完成选区截图自动记录 `lastCaptureRegion`（显示器 ID + 坐标），通过 `RepeatLastCapture`（默认 `Ctrl+Alt+R` / `Cmd+Opt+R`，与录屏 `Ctrl+Shift+R` 零冲突）一键复现上次区域或直接静默复制到剪贴板；设置页支持实时按键录制、`rebind_hotkeys` 逐键独立重绑定（单键冲突不影响其余快捷键，并展示每键「已生效 / 冲突」状态）及一键恢复默认热键。
5. **纯 Rust 零外部库多页 PDF 1.4 导出**：`crates/pinshot-core/src/pdf_export.rs` 直接生成标准 PDF 1.4 文档（`/DCTDecode` `/DeviceRGB` 内嵌 JPEG、精确 20 字节 `xref` 交叉引用表、支持 1–50 页多选历史记录合并与「自适应图片尺寸 / A4 纵向排版」两种模式），不引入任何重型 PDF 渲染或排版依赖。

### 2.2 真原生无边框置顶贴图与鼠标穿透

- 每张桌面贴图均为独立的 Tauri v2 无边框透明置顶窗口（`pin-<uuid>`，`always_on_top: true`），跨桌面、跨应用自由停靠。
- 通过 Tauri 原生窗口 API `set_ignore_cursor_events(true/false)` 实现真鼠标穿透，并配合全局救援热键 `Ctrl+Shift+T` 与系统托盘「解除全部鼠标穿透」菜单项，确保永远不会出现“贴图点不回来”的死锁状态。

### 2.3 0 MB 离线 OCR 与离线智能脱敏

- **Windows**：直接调用系统内置 WinRT `Windows.Media.Ocr.OcrEngine`，不打包任何 OCR 模型文件。
- **macOS**：通过 `cc` 编译 Objective-C ARC 桥接文件 `macos_native.m`，调用系统 `Vision.framework` (`VNRecognizeTextRequest`，精准模式，优先识别 `zh-Hans` / `en-US`)，同样 0 MB 额外安装包体积。
- **离线智能脱敏**：完全基于 `pinshot-core::pii_redact` 本地规则与校验和算法（GB 11643-1999 身份证校验位、Luhn 银行卡校验、中国大陆手机号、邮箱、IPv4、常见 API Token 前缀），按字符区间比例映射回 OCR 文本框坐标自动打码，全程离线运行、零云端上传。

---

## 3. 零 FFmpeg 原生媒体架构与可选插件 LGPL 隔离

| 能力 | 默认内置引擎（`NativeMediaEngine`，零 FFmpeg） | 可选按需 FFmpeg 插件（`FfmpegPluginEngine`） |
| :--- | :--- | :--- |
| 全屏 / 任意区域带声音录屏（含暂停/恢复、麦克风切换、实时 5 格 VU 电平表、外置穿透红框与**OS 原生防自身入画**） | **内置**：Windows Media Foundation（`IMFSinkWriter` + WASAPI 麦克风枚举/无锁 `AtomicU32` 12Hz RMS 电平/AAC 混流）+ Win32 `WDA_EXCLUDEFROMCAPTURE` / macOS `NSWindowSharingNone` 原生排除自身控制条、录制边框、主窗与贴图不入画（可在设置切换，且零黑框）；区域录屏/GIF 自动显示位于录制区外侧的 `recording-border` 穿透边框窗（绝不污染画面像素） | — |
| 录后 720p 压缩 / H.265 省空间转码 | **内置**：Windows Media Foundation（支持 `MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING` 与 `RGB32`/`ARGB32`/`NV12`/`YUY2`/`IYUV` 自适应解码及动态步幅/媒体类型变更处理）/ macOS `AVAssetExportSession` | 支持更多码率/容器参数 |
| 任意播放帧封面 PNG 提取 & 选定片段 MP4→GIF | **内置**：原生精准抽帧 + `[startSec, endSec]` 切片 `pinshot_core::gif_encoder` | 支持 2-pass `palettegen` 调色板增强 |
| 区域直接录制 GIF89a | **内置**：`xcap` 区域采帧 + 纯 Rust `gif_encoder` | — |
| WebM (VP9) / MOV / MP3 音频提取 / 精准裁剪与 `1.0×/1.5×/2.0×` 倍速 | 引导用户按需启用插件或一键检测本机 FFmpeg | **按需解锁**：支持一键检测本机 PATH/Homebrew/Winget FFmpeg 或 SHA-256 校验导入独立可执行文件，严格子进程隔离 |

- **严格许可证与安全边界**：安装包默认**不包含** FFmpeg 二进制（实测安装包体积仅 **3.6–7.2 MB**，且彻底规避 GPL/LGPL 静态链接风险）。用户仅在需要 WebM/MOV/MP3/裁剪倍速时，于「设置 → FFmpeg 扩展插件」主动开启本机已安装 FFmpeg 或导入经 **SHA-256 校验** 的独立可执行文件，全程仅通过 `std::process::Command`（Windows 下附带 `CREATE_NO_WINDOW`）以独立子进程调用。

---

## 4. 商业分层、Ed25519 离线授权与隐私设计

- **免费核心 vs Pro 专业版**：以 `crates/pinshot-core/src/types.rs` 中的 `canonical_feature_tier_matrix()` 为唯一真相源——基础截屏、打开/拖入本地图片、常用标注、**手动马赛克与模糊打码**、复制与 PNG/JPEG/WebP 导出、下载目录直存、取色色板、离线扫码与同时 **5 张**置顶贴图**永久免费**；Pro 权益解锁无限张贴图与分组/穿透/变换、滚动长截图、高级标注与一键美化水印、离线 OCR 与智能脱敏、1,000 条历史全文搜字、个人图床一键直传（WebDAV / S3 兼容 / 自定义 HTTP，密钥严格存 OS Keyring）、一键图文操作手册导出（HTML / Markdown / PDF）以及高清录屏与转码/GIF/多图拼图。
- **7 天自动全功能试用**：首次同意隐私协议或已同意用户首次升级启动时自动激活（`ensure_auto_trial_if_eligible`），通过 `keyring` 持久化至 Windows 凭据管理器 / macOS 钥匙串防止卸载重置，配合 5 分钟单调时钟水印防回拨检测。
- **Ed25519 离线授权、免登录访客下单与 FWPT 账号绑定（`server/license_server.mjs`，`https://fwpt.cn/pinshot-api`）**：
  - **免登录应用内下单与自动轮询激活**：支持 `create_in_app_order` + `poll_in_app_order_status` 在应用内零登录创建微信/支付宝订单，凭一次性 `guestAccessToken`（`X-Order-Token`）轮询确认并在支付完成后自动激活本机；也支持本机回环回调完成 FWPT 账号登录、归集独立授权码与远程解绑旧设备。
  - **硬件指纹 + 30 天滚动离线有效期 + 防共享隔离 + 每日滚动备份**：基于操作系统硬件标识计算单向加盐 SHA-256（`hw2-<32hex>`），在线激活签发 30 天滚动离线凭证（启动联网 6 秒后静默心跳续期）；`/api/v1/license/issue` 仅在显式提供 `deviceId` 时签发设备绑定 `offlineToken`，账本写入自动维护 30 天每日滚动备份（`<storeDir>/backups/licenses-YYYY-MM-DD.json`）。
  - **统一 2 档商业方案 + 满 3 年自动升级永久**：支持专业版按年订阅（`¥11 / 年` · 3 台电脑，续费或叠加 1/2/3 年激活码累计满 **3 年**自动升级永久，绝不自动续扣）与专业版永久买断（`¥30` · 3 台电脑，含全部 v1.x 更新，未来 v2 大版本 5 折升级），向下兼容旧版客户端历史方案 ID，支持管理后台 1/2/3 年/永久/自定义时长及 1–50 枚批量激活码生成（默认首次激活起算），Webhook 自动发卡与退款精准回退，零明文密钥落盘。
- **真实 Minisign 签名应用内自动更新（`check_for_updates` + `install_app_update`）**：设置页支持主动检测 `https://fwpt.cn/downloads/pinshot-desktop/latest.json`（严格 SemVer 比较），并集成 `tauri-plugin-updater`（公钥 `629CC0F0254C48E0`，`createUpdaterArtifacts: true`）实现一键下载验签、安装并重启。
- **内置离线隐私政策与服务协议阅读器**：完整《隐私政策（v2.2.0）与双清单》（含 1,000 条本地 OCR 历史检索、默认关闭的个人图床直传与 OS Keyring 凭据保护、7 天全功能免费试用）及《用户服务协议（v1.4）》内嵌于 `ui/src/lib/legalDocs.ts` 与 `ui/src/components/LegalDocModal.svelte`，首次授权弹窗、设置页及专业版页一律应用内离线打开，零外部浏览器跳转。
- **零遥测与本地诊断**：所有截图、标注、历史、OCR 与转化漏斗计数仅存本地；CrashGuard 仅在本地记录经路径/邮箱/密钥脱敏的异常摘要，供用户主动复制反馈至 `admin@fwpt.cn`。
