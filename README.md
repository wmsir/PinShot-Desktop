# 瞬贴 PinShot (`v1.18.0`) — PC（Windows / macOS / Linux）、Android（Google Play + 直装）与 iOS/iPadOS（App Store）：全功能截图贴图与离线识字工作台、独立极速看图工作台、全端文档扫描与格式转换、全能影音海报墙与实时双语歌词字幕

**瞬贴 PinShot** 桌面版是一款专为 **Windows 10/11 (x64)** 与 **macOS 12+ (Apple Silicon / Intel)** 打造的高性能原生视觉效率工具，采用 **Rust + Tauri v2 + Svelte 5 + 120fps High-DPI Canvas2D** 轻量化架构，由 **fwpt.cn** 开发与维护（产品主页：[fwpt.cn/pinshot.html](https://fwpt.cn/pinshot.html)，隐私政策：[fwpt.cn/pinshot-privacy.html](https://fwpt.cn/pinshot-privacy.html)，用户协议：[fwpt.cn/pinshot-terms.html](https://fwpt.cn/pinshot-terms.html)，客服与退款协助：`admin@fwpt.cn`）。

## 核心架构优势

- **极致轻量（~15 MB 安装包）**：不捆绑 Chromium 或 FFmpeg，直接调用操作系统原生能力实现硬解录屏、硬件转码与离线 OCR。
- **< 40 ms 极速呼出截图与 HTTP 206 本地视频流**：后台预热透明无边框覆盖窗 + 零 Base64 自定义二进制协议 `pinshot://localhost/frame/<id>` 与支持 `Range` 拖动播放的 `pinshot://localhost/media/<id>`（Windows WebView2 映射 `http://pinshot.localhost/...`）。
- **0 MB 离线原生 OCR**：Windows 调用系统 `Windows.Media.Ocr`（WinRT），macOS 调用 Apple `Vision` (`VNRecognizeTextRequest`)，零额外模型下载、100% 本地离线不上传画面。
- **零 FFmpeg 原生硬件音视频管线 + 本机/扩展 FFmpeg 插件**：开箱即用支持 H.264 / H.265 区域/全屏录屏（Windows WASAPI / macOS AVFoundation 原生 AAC 音频混流）、暂停/继续、交互式回放抽帧、自定义片段转循环 GIF 与 720p 压缩；如需裁剪倍速、WebM (VP9)、MOV、MP3 抽音等进阶能力，可在设置中一键检测启用本机 FFmpeg 或安装经 SHA-256 校验的独立 FFmpeg 扩展插件。

## 功能矩阵（免费版与 Pro 专业版单一真实口径）

| 能力模块 | 核心特性 | 版本权益 |
| :--- | :--- | :--- |
| **精准截屏 & 本地图片标注** | 多显示器区域冻帧截图、OS 窗口树实时吸附 + 像素智能吸附、重复上次选区（`Ctrl+Alt+R`）、选区内部拖动、双击快拷 / 右键重置取消、比例锁定、方向键 `1px`/`10px` 微调、非抢焦角标提示与快门音效、打开或拖入本地图片标注、延迟截图 | 永久免费 |
| **常用标注与手动打码** | 矩形 / 椭圆 / 箭头 / 直线 / 标尺（支持 `Shift` 正圆正方与 45° 角度吸附）、按工具独立记忆颜色与线宽、画笔、**默认透明底且可随时切换多色背景的文字标注**、像素标尺测距（快捷键 `9`）、**手动马赛克与模糊打码**；全套点选移动/缩放/撤销重做 | 永久免费 |
| **多格式导出 · PDF 合集 · 下载目录直存** | 支持 **PNG / JPEG / WebP** 导出、多张历史截图一键打包多页 **PDF 1.4**（支持 A4 排版与原图自适应）、自定义文件命名模板、一键直存 `Downloads/PinShot` 目录 | 永久免费 |
| **取色器 & 离线屏幕扫码** | 120fps 16× 放大镜取色（HEX / RGB / HSL + 16 色历史色板）、纯本地离线二维码识别（URL 安全校验跳转、Wi-Fi 密码复制、纯文本提取） | 永久免费 |
| **独立置顶贴图与鼠标穿透** | 独立无边框置顶窗（主窗口最小化到托盘后贴图仍持久置顶）、滚轮缩放、透明调节、旋转/镜像/灰阶、原生 `set_ignore_cursor_events` 鼠标穿透（`Ctrl+Shift+T` 一键解除）、分组管理与剪贴板一键贴图 | 免费同时 5 张 / Pro 无限张与分组穿透 |
| **高级标注 · 渐变美化 · 水印** | 荧光笔、步骤序号、聚光灯高亮、6 套精选渐变美化背景、桌面窗口栏与自定义文字水印 | Pro 专业版 |
| **滚动长截图** | 支持自动滚轮滚动 + 手动引导双模式、自动检测并排除固定页眉/页脚、NCC+SAD 无缝去重拼接 | Pro 专业版 |
| **0 MB 原生离线 OCR & 智能脱敏** | Windows WinRT / macOS Vision 本地文字识别与中英文智能去换行，结合 GB 11643-1999 / Luhn 本地规则一键对手机号/身份证/银行卡/邮箱/IP/API 密钥打码 | Pro 专业版 |
| **演播室多轨录屏 · 独占窗口 · 摄像头画中画 · 自动缩放成片** | 支持 **演播室深度编辑** 与 **极速录制分享** 双模式；支持全屏 / **独占应用窗口** / 自定义区域三目标录屏、悬浮摄像头画中画气泡（圆/圆角/宽屏与镜像）、录制中快捷键打点（`Ctrl+Shift+M`）与一键重录；录后演播室内置 60fps 实时多轨时间轴（片段分割/删减/独立 `0.5×–8×` 变速/静音、基于点击轨迹的平滑自动缩放聚焦、矢量平滑光标与点击波纹、12 套演播室渐变背景与多种社媒画幅、时间轴箭头/高亮/马赛克/步骤标注、SRT/VTT 字幕导入导出、Voice EQ 播音增强），原生零 FFmpeg 硬件渲染导出高清 MP4 / 循环 GIF 并可选直传云盘复制短链；完整保留原片免费导出、微信 5MB/飞书 10MB 压缩、抽帧贴图与录屏一键转图文 SOP | Pro 专业版（原始 MP4 与封面导出不受限） |
| **1,000 条历史与截图全文搜字** | 本地最多保存 1,000 条截图历史，专业版后台自动静默建立离线文字索引，支持按截图画面中的任意中英文关键词全文搜索、命中片段高亮及一键批量补建索引 | 免费按标题搜索 / Pro 全文搜图里的字 |
| **个人图床一键上传 · 自动复制 Markdown** | 支持自有 WebDAV、S3 兼容对象存储（阿里云 OSS / 腾讯云 COS / Cloudflare R2 / AWS S3 / MinIO）及自定义 HTTP 图床，凭据严格存入系统钥匙串（不落明文配置文件），支持截图后自动上传并复制 Markdown / HTML / 纯链接 | Pro 专业版 |
| **多图一键生成图文操作手册** | 从历史截图勾选 1–50 张按序编排步骤标题与操作说明，一键导出单文件高清 HTML 指南、Markdown 图文手册（支持本地资源目录或图床外链）或 A4 分页 PDF | Pro 专业版 |
| **全格式视频/音频播放 & PotPlayer 式极客操控（v1.12.0）** | PC 端（HTTP 206 零拷贝直出 + 按需 FFmpeg 实时解封装流化）、Android 端（Media3 + Jellyfin FFmpeg 扩展解码）与 iOS 端（`MobileVLCKit` + `AVPlayer` 双引擎）通吃 MP4 / MKV / AVI / RMVB / FLV / WMV / TS / M2TS / HEVC 10-bit / AC3 / DTS / TrueHD / MP3 / FLAC / APE / WAV / WMA / OGG / Opus / ALAC / DSD；支持 `0.1×–16×` 精细手势/滚轮调速、长按 `2×` 极速、`-1F/+1F` 逐帧步进与进度条悬浮抽帧预览、左右手势调亮度/200%音量、外挂基础 SRT/VTT/ASS/LRC 字幕 | 永久免费 |
| **专业播放器快捷键与播放操控设置（v1.12.1）** | 参考 PotPlayer / IINA / MPV / Foobar2000 / Poweramp 打造：PC 端支持 **46 项可自定义快捷键**（含按键实时重绑定、`0–9` 进度直达、系统媒体键）、**真实 10 段图形均衡器（8 套音乐/精听预设）**、播放队列、循环/随机、跳过片头片尾、睡眠定时、时间戳跳转与视频帧截图；Android（Google Play `.aab` + 直装 `.apk`）与 iOS/iPadOS（原生 SwiftUI + `MobileVLCKit` + `StoreKit 2`）完整支持锁屏防误触、画中画、后台媒体控制、同步滚动歌词、可配置左右手势与外接键盘快捷键，并全面满足 Google Play 与 Apple App Store 审核规范（详见 [`docs/STORE_SUBMISSION_GUIDE.md`](docs/STORE_SUBMISSION_GUIDE.md)） | 永久免费（内购遵循商店原生支付规范） |
| **离线 AI 双语字幕 & 精听生词本（v1.12.6 一键零感知配置）** | 点击下载任意量化模型（支持国内镜像）即同步自动拉取经 SHA-256 校验的本地离线语音转录引擎并完成配置与就绪校验，已有模型亦可自动补齐配置，零手动路径设置；结合已有翻译配置（本地 Ollama / OpenAI / DeepSeek / 通义千问 / DeepL）生成双语字幕；支持 A-B 复读、单句循环与跟读停顿、字幕英文单词即点即查与生词本 Anki TSV / Markdown 一键导出 | Pro 专业版 |
| **Android & iOS/iPadOS 全功能桌面级套件（v1.12.6）** | Android（Google Play `.aab` + 直装 `.apk`）与 iOS/iPadOS（App Store 原生客户端）全面升级为 5 标签完整套件：**工作台**（截屏/相册导入、15 工具标注含永久免费马赛克与模糊、渐变美化与水印、12 滤镜精修裁切、16× 像素取色与 WCAG/Tailwind、离线扫码、端侧离线 OCR 与智能脱敏、多图/滚动长图拼接、PDF 1.4、SOP 手册、高清录屏与视频转 GIF、提词器、双图拉帘对比）、**贴图剪贴**（跨应用/应用内悬浮置顶贴图与分组、智能剪贴板 + 10 项清洗转换 + 敏感阅后即焚 + 粘贴队列）、**历史中转**（1,000 条归档、拼音与图内 OCR 全文检索、中转暂存篮）、**全能影音**（全格式影院播放、海报墙与云盘/NAS）、**设置/Pro**（个人图床 S3/WebDAV/HTTP、命名模板、备份恢复与离线法律条款） | 免费核心能力永久免费 / Pro 全端统一权益 |
| **云盘 / NAS 刮削海报墙（v1.12.0）** | 一键接入 **WebDAV（群晖/飞牛/极空间/坚果云）、SMB2/SMB3 局域网共享、Emby、Jellyfin、主流网盘（OpenList/AList 聚合夸克/阿里/百度/115/天翼、阿里云盘、OneDrive）与本地片库**，自动识别电影/剧集 `S01E02`/网课/无损音乐，自动匹配 NFO / TMDB 海报简介、同目录双语字幕与外挂字体 | Pro 专业版 |
| **轻量画质增强 & 外挂字体渲染（v1.12.0）** | PC 端原生 WebGL2 GLSL ES 3.00 实时着色器（CAS 锐化、轻度降噪、HDR→SDR 色调映射、Gamma/对比度/饱和度、分屏原画对比）；Android 端 GPU `RenderEffect` 预设（原画/网课超清/影院鲜明/暗部夜视）与 `Equalizer` / `LoudnessEnhancer` 音效；支持外挂 `.ttf/.otf/.woff2` 字体渲染 ASS/SRT 字幕 | Pro 专业版 |

## 授权说明与多端账号同步

- **首次同意即自动开启 7 天全功能免费试用**：每台设备限享 1 次（系统凭据库 Keychain / Credential Manager + 硬件识别码持久化防重装 + 时钟防回拨保护），无需绑卡，到期自动平滑回退免费版，绝不自动扣费。
- **支持免登录访客直接下单 + FWPT 账号云端同步**：在应用内可直接选择方案扫码购买，订单确认后自动解锁本机专业版；也支持登录 FWPT 账号跨机自动同步授权、归集独立授权码与远程换机解绑（每授权 30 天内最多解绑 2 次 / 365 天内最多 6 次，同设备重装自动刷新不占席位）。
- **统一 2 档透明方案 + 满 3 年自动升级永久**：
  - **专业版 · 永久买断（`¥30` · 最多 3 台电脑 · 推荐）**：一次买断永久解锁 v1.x 全部专业功能及更新，比连买 3 年立省 ¥3，未来 v2 大版本老用户享 5 折优惠升级。
  - **专业版 · 按年订阅（`¥11 / 年` · 最多 3 台电脑 · 满 3 年自动永久）**：Windows & macOS 桌面全功能，绝不自动续扣；续费或叠加 1 年 / 2 年 / 3 年激活码累计满 **3 年**自动升级为永久专业版。
- **30 天离线可用 + 应用内一键更新**：激活后支持最长 30 天离线使用，联网自动静默续期，并支持设置页一键检测、下载校验与安装新版本。
- **内置离线隐私政策与服务协议阅读器**：首次隐私授权弹窗、设置页「关于与合规」及专业版页可直接离线阅读完整《隐私政策（v2.2.0）与双清单》和《用户服务协议（v1.4）》，无需跳转外部浏览器。

## 工程结构

```text
pinshot-desktop/
├── Cargo.toml                         # Rust Workspace（release lto + opt-level="s" + strip）
├── crates/
│   ├── pinshot-core/                  # 纯 Rust 跨平台核心：types / http_range / pdf_export / stitch / gif_encoder / beautifier / smart_snap / pii_redact / qr_scan / filename / license
│   ├── pinshot-platform/              # OS 原生层：xcap 多屏窗口树、WinRT/Vision 0 MB OCR、arboard 剪贴板、keyring 凭据库、enigo 自动滚动
│   └── pinshot-media/                 # 零 FFmpeg 原生硬件录屏/转码/抽帧引擎（Media Foundation / AVFoundation）+ 可选 SHA-256 校验 FFmpeg 插件管理
├── src-tauri/                         # Tauri v2 多窗口宿主、系统托盘、全局热键、pinshot:// 二进制零拷贝协议、多平台打包配置与品牌图标
├── ui/                                # Svelte 5 (Runes) + TypeScript + Vite 6 + 120fps Canvas2D + WebGL2 影院播放前端与 Vitest 单测
├── android/                           # Android 原生移动端（play Google Play Billing 7.1.1 AAB + direct 直装 APK，Media3 + Jellyfin FFmpeg + jcifs-ng）
├── ios/                               # iOS / iPadOS 原生 Apple App Store 客户端（SwiftUI + StoreKit 2 + MobileVLCKit/AVPlayer 双引擎 + PrivacyInfo.xcprivacy）
├── server/                            # 零依赖 Node.js Ed25519 商业授权与设备绑定/解绑服务（兼容离线签名验签）
├── scripts/                           # 零依赖静态合规校验脚本（桌面端 + Android 端）
├── docs/                              # 跨平台架构说明与签名/公证发布手册
└── .github/workflows/                 # 云端 CI（Ubuntu + Windows + macOS 矩阵测试与 Clippy）与多平台安装包发布
```

## 本地轻量校验与云端构建

本项目遵循 **云端编译** 规范，不在本地执行 `cargo build` / `cargo tauri build`：

```bash
# 1. 静态合规与命令对齐校验（< 1s）
node scripts/verify_desktop_project.mjs

# 2. 前端类型检查与 Vitest 单元测试
cd ui && npm ci && npm run check && npm test
```

全部 Rust 编译、Clippy 检查、单元测试以及 Windows (NSIS / MSI / Portable) 与 macOS (arm64 / x64 DMG) 安装包构建均在 GitHub Actions 云端自动完成，详见 [架构文档](docs/ARCHITECTURE.md) 与 [发布指南](docs/RELEASE_GUIDE.md)。
