# 瞬贴 PinShot Desktop 技术架构说明

> **产品名称**：瞬贴 PinShot 桌面版（`cn.fwpt.pinshot.desktop`）  
> **目标平台**：Windows 10/11 (x64)、macOS 12+ (Apple Silicon arm64 & Intel x64)，Linux 桌面就绪  
> **研发与运营主体**：包头市青山区精诚科创网络科技工作室（`admin@fwpt.cn`）  
> **产品主页**：https://fwpt.cn/pinshot.html ｜ **隐私政策**：https://fwpt.cn/pinshot-privacy.html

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
│   │       └── license.rs      # Ed25519 离线授权验签 + 3 天防回拨试用评估 + 日志脱敏 mask_sensitive_id
│   ├── pinshot-platform/       # OS 原生能力适配层（按 target_os 条件编译）
│   │   └── src/
│   │       ├── common.rs       # xcap 多屏/窗口树采集、arboard 剪贴板、keyring 凭据库、dirs 下载目录、enigo 自动滚轮
│   │       ├── windows.rs      # 0 MB WinRT Windows.Media.Ocr 离线识字 + Win32 DPI 辅助
│   │       ├── macos.rs        # macOS 桥接层（Screen Recording / Accessibility 权限预检）
│   │       ├── macos_native.m  # Objective-C ARC 桥接：Apple Vision (zh-Hans/en-US) 0 MB 离线 OCR
│   │       └── linux.rs        # Linux trait 适配（支撑 Ubuntu CI 全量编译、单测与 Clippy）
│   └── pinshot-media/          # 零 FFmpeg 原生硬件媒体引擎 + 可选独立 FFmpeg 扩展管理
│       └── src/
│           ├── presets.rs      # 720p/1080p/2K × H.264/H.265 偶对齐码率策略与 GIF 采样点计算
│           ├── native_engine.rs# Windows Media Foundation + macOS AVAssetWriter/VideoToolbox + 跨平台区域 GIF
│           ├── media_macos.m   # AVFoundation / CoreMedia / CoreVideo 硬件录屏、720p/HEVC 转码与封面抽帧
│           └── ffmpeg_plugin.rs# 可选按需下载独立 FFmpeg 子进程插件（SHA-256 校验 + 严格 LGPL 进程隔离）
├── src-tauri/                  # Tauri v2 轻量多窗口桌面宿主
│   └── src/
│       ├── lib.rs              # 单实例锁、托盘菜单、全局热键、开机自启、pinshot://localhost/frame/<id> 二进制协议(含 CORS)、CrashGuard
│       ├── state.rs            # 线程安全有界 PixelFrameStore、设置/历史/贴图分组与本地转化漏斗统计
│       ├── windows.rs          # 预热隐身 overlay、无边框置顶 pin-*（原生鼠标穿透）、录屏/GIF/长图 HUD
│       └── commands/           # 按领域拆分的 typed #[tauri::command] 命令模块
└── ui/                         # Svelte 5 (Runes) + TypeScript + Vite 6 + 120fps High-DPI Canvas2D
```

---

## 2. 关键性能与体验设计

### 2.1 `<40ms` 瞬时截屏与零 Base64 帧传输

1. **预热隐藏覆盖窗口（Pre-warmed Overlay）**：应用启动后在后台预创建透明无边框 `overlay` WebView 窗口；用户按下 `F1` / `Ctrl+Shift+A` 时，Rust 后端先通过 `xcap` 抓取目标屏幕原始帧并存入有界 `PixelFrameStore`，再瞬间展示预热窗口并触发渲染，彻底消除冷建窗口白屏。
2. **自定义二进制协议 `pinshot://localhost/frame/<id>` / `http://pinshot.localhost/frame/<id>`**：WebView 直接以 `<img crossOrigin="anonymous" src="...">` 拉取原始 PNG/RGBA 二进制帧（后端携带 `Access-Control-Allow-Origin: *` 响应头防止 Canvas2D 污染），避免数 MB 图像经过 Base64 + JSON IPC 序列化导致的卡顿与内存峰值翻倍。
3. **120fps 高 DPI Canvas2D 标注引擎**：`ui/src/lib/annotationEngine.ts` 支持全部 13 种工具（选择/矩形/椭圆/箭头/直线/画笔/荧光笔/步骤序号/文字/手动马赛克/手动模糊/聚光灯/像素标尺），支持绘制后二次选中、拖拽、端点缩放、换色、删除与完整撤销/重做栈；放大镜取色器在前端像素缓冲中 O(1) 同步采样，零跨进程 IPC。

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
| 全屏 / 任意区域录屏（含暂停/恢复） | **内置**：Windows Media Foundation（`IMFSinkWriter`） / macOS `AVAssetWriter`（VideoToolbox 硬编 H.264/H.265） | — |
| 录后 720p 压缩 / H.265 省空间转码 | **内置**：Windows Media Foundation / macOS `AVAssetExportSession` | 支持更多码率/容器参数 |
| 录屏封面 PNG 提取 & MP4 转 GIF | **内置**：原生抽帧 + `pinshot_core::gif_encoder` | 支持 2-pass `palettegen` 调色板增强 |
| 区域直接录制 GIF89a | **内置**：`xcap` 区域采帧 + 纯 Rust `gif_encoder` | — |
| WebM (VP9) / MOV / MP3 音频提取 / 剪辑倍速 | 引导用户按需启用插件 | **按需解锁**：独立子进程执行，用完可一键卸载 |

- **严格许可证与安全边界**：安装包默认**不包含** FFmpeg 二进制（体积保持在 ~15–20 MB 左右且规避 GPL/LGPL 静态链接风险）。用户仅在需要 WebM/MOV/MP3 等高级格式时，于「设置 → FFmpeg 扩展插件」手动下载或导入独立可执行文件；`ffmpeg_plugin.rs` 执行严格 **SHA-256 校验** 并仅以 `std::process::Command` 子进程方式调用。

---

## 4. 商业分层、Ed25519 离线授权与隐私设计

- **免费核心 vs Pro 专业版**：以 `crates/pinshot-core/src/types.rs` 中的 `canonical_feature_tier_matrix()` 为唯一真相源——基础截屏、打开/拖入本地图片、常用标注、**手动马赛克与模糊打码**、复制与 PNG/JPEG/WebP 导出、下载目录直存、取色色板、离线扫码与同时 1 张置顶贴图**永久免费**；Pro 权益解锁无限张贴图与分组/穿透/变换、滚动长截图、高级标注与一键美化水印、离线 OCR 与智能脱敏、高清录屏与转码/GIF/多图拼图。
- **3 天全功能试用**：首次点击按需激活，通过 `keyring` 持久化至 Windows 凭据管理器 / macOS 钥匙串防止卸载重置，配合 5 分钟单调时钟水印防回拨检测。
- **Ed25519 离线授权**：授权码由离线私钥签发，客户端仅内置公钥并通过 `ed25519-dalek` 本地验签；年度订阅强制校验 `expiresAt` 且拒绝缺失到期时间的异常令牌；日志仅输出 `mask_sensitive_id()` 脱敏尾号。
- **零遥测与本地诊断**：所有截图、标注、历史、OCR 与转化漏斗计数仅存本地；CrashGuard 仅在本地记录经路径/邮箱/密钥脱敏的异常摘要，供用户主动复制反馈至 `admin@fwpt.cn`。
