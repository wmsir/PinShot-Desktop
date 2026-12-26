# 瞬贴 PinShot 桌面客户端按钮交互与截屏响应性测试验证规范

本规范用于永久根治并阻断「主界面侧边栏按钮无法点击（极速看图、退出软件、意见反馈、登录账号、快捷键速查表等）」与「截屏过程中工具栏按钮点击半天无反应/吞点击」两类基础交互缺陷。

所有规则均已接入自动化静态门禁（`scripts/verify_desktop_project.mjs`、`c:\project\fwpt\scripts\check_desktop_window_controls.py`）及单元测试（`ui/src/lib/__tests__/buttonAndCaptureResponsiveness.test.ts`），并在每次本地验证、CI 构建与自动发布前强制执行。

---

## 一、 窗口生命周期与 IPC 零死锁红线

1. **严禁同步命令执行窗口创建 / 关闭 / 显示隐藏 / 应用退出**
   - 所有调用 `WebviewWindowBuilder::new(...)`、`windows::open_*`、`windows::close_*`、`windows::hide_*`、`windows::show_*`、`request_graceful_app_exit` 或执行阻塞磁盘持久化的后端命令，必须一律声明为 `pub async fn`，严禁声明为同步 `pub fn`。
   - **根因教训**：在 Windows 桌面环境下，同步命令运行在主 UI 线程的 `WebMessageReceived` 回调栈中，内部新建/关闭窗口或调用 `with_webview` 会触发控制器重入死锁（`ERROR_BUSY` / UI 消息泵卡死），直接导致点击「极速看图」无响应并连带卡死「退出软件」「意见反馈」等全部按钮。
   - **自动化门禁**：
     - 全工作区：`scripts/check_desktop_window_controls.py`（规则 `SYNC_WINDOW_OP_IN_TAURI_COMMAND`）
     - 项目级：`scripts/verify_desktop_project.mjs` Section `(h)`

2. **「退出软件」必须具备 0ms 视觉响应与前置硬退出看门狗**
   - `request_graceful_app_exit` 必须先立即恢复桌面图标并隐藏全部可见窗口（`hide_all_windows_for_exit`），**在调用 `prepare_for_process_exit` 获取任何业务互斥锁或等待录制线程之前**先行启动独立硬超时看门狗线程（`1200ms` 兜底 `std::process::exit(0)`），防止锁争用或隐藏窗口消息循环挂起导致退出按钮失效或残留僵尸进程。
   - **自动化门禁**：`EXIT_WATCHDOG_AFTER_CLEANUP` + `verify_desktop_project.mjs` Section `(h)`

3. **新建独立工具窗（极速看图 / 全能影音 / 视频工作台等）必须可靠置前**
   - 窗口揭示路径（`open_or_focus_tool_window` / `notify_window_ready`）必须调用 `unminimize()`、`show()` 与平台前台激活（`focus_window_foreground`），且 Windows 冷启动采用离屏预激活 + 原子取消 cloak（兜底不超过 250ms），避免窗口藏在主窗口背后或长期停留在隐藏态。

4. **多窗口分权能力清单（`capabilities/*.json`）必须全量覆盖**
   - 凡支持文件打开/保存弹窗的独立窗口（含 `annotator`、`quick-access`、`photo-editor`、`media-player`、`video-preview`、`overlay`、`pin-*` 等），必须列入 `workspace-windows.json`（`dialog:default`）；
   - 凡支持外链打开或目录定位的窗口，必须列入 `external-opener.json`（`opener:default`）。

---

## 二、 主工作台侧边栏与弹窗零失灵红线

1. **轻量核心弹窗禁止无兜底异步懒加载双门控**
   - `FeedbackModal`（意见反馈）、`ShortcutSheetModal`（快捷键速查表）、`AccountLoginModal`（账号登录）、`PrivacyConsentModal`、`LegalDocModal`、`OnboardingModal` 必须静态同步导入到 `DashboardView.svelte`，确保点击后 0ms 弹出，杜绝 `{#if showX && LoadedX}` 因动态分包异常或无 `.catch()` 重试导致按钮永久假死。
   - 重量级业务页签（文档扫描、全能影音、历史记录、设置中心、专业版等）懒加载必须具备 `.catch()` 错误捕获、可见加载态与一键重试按钮。

2. **「意见反馈」必须支持已登录与未登录双通道直达**
   - 已登录用户提交至工单系统并可查看官方回复；
   - 未登录用户打开「意见反馈」同样直接显示完整表单并可免登录一键提交（后端自动降级官方反馈通道），严禁以登录墙阻断基础反馈提交。

3. **侧边栏全部主按钮必须具备明确处理函数与异常反馈**
   - `极速看图`（独立窗）、`登录 FWPT 账号`、`中转暂存篮`、`快捷键速查表`、`意见反馈`、`退出软件` 均须绑定受测处理器、具备防重复点击与失败提示，严禁 `void fn()` 静默吞错。

---

## 三、 截屏遮罩层与工具栏 `< 50ms` 瞬时响应红线

1. **严禁在截屏 `img.onload` 中对整屏 4K 画布执行全量 `getImageData(0, 0, W, H)`**
   - 整屏 4K 回读 33MB 像素会阻塞 JS 主线程 350–800ms 并迫使画布降级为软件渲染，导致截图弹出后点击按钮长时间无反应。
   - 取色与放大镜必须使用 `1×1` 离屏微画布按需读取光标单像素（4 字节，`< 0.05ms`）。

2. **截图完成动作必须先收起遮罩，再执行重型后处理**
   - `execute_capture_action` 对 `copy` / `save` / `pin` / `dock` / `ocr` / `ocr_silent` 在完成权限校验后，必须**先立即清空会话并调用 `windows::hide_overlay_window(&app)` 收起全屏冻结遮罩（`< 16ms`）**，随后再执行美化/阴影高斯模糊、剪贴板编码写入、落盘保存、新建贴图窗或离线 OCR 推理；若后置步骤失败必须弹出桌面角落告警提示。

3. **首帧即刻可点 & 防止 `mousedown` 吞掉工具栏 `click`**
   - 顶部确认栏与底部捕捉模式坞在 `session` 就绪时即刻挂载可点，不得被大图 `frameLoaded` 阻塞。
   - 浮动标注工具栏（`FloatingToolbar.svelte`）及遮罩顶部/底部确认栏所有交互 `<button>` 必须绑定 `onmousedown` 执行 `e.preventDefault(); e.stopPropagation()`，防止失焦重排或画布拖拽逻辑吞掉点击事件。
   - `actionBusy` 必须严格使用 `try / finally` 释放并配置超时自动复位看门狗；`✕ 取消` 与 `Escape` 必须在任何状态下（含 `actionBusy === true`）无条件即刻隐藏遮罩退出截屏。

---

## 四、 发布前必跑自动化验收命令清单

每次修改客户端按钮、窗口控制或截屏逻辑后，提交与云端打包前必须全部执行并通过（返回码均为 `0`）：

```powershell
npm --prefix c:\project\fwpt\pinshot-desktop\ui run check
npm --prefix c:\project\fwpt\pinshot-desktop\ui test
node c:\project\fwpt\pinshot-desktop\scripts\verify_desktop_project.mjs
python c:\project\fwpt\scripts\check_desktop_window_controls.py
python c:\project\fwpt\scripts\check_fwpt_copy_policy.py
```
