use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeLocale {
    ZhCn,
    ZhTw,
    En,
}

impl NativeLocale {
    pub fn code(self) -> &'static str {
        match self {
            NativeLocale::ZhCn => "zh-CN",
            NativeLocale::ZhTw => "zh-TW",
            NativeLocale::En => "en",
        }
    }
}

static ACTIVE_LOCALE: OnceLock<Mutex<NativeLocale>> = OnceLock::new();

pub fn normalize_native_locale(raw: Option<&str>) -> NativeLocale {
    let Some(s) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return NativeLocale::En;
    };
    let lower = s.replace('_', "-").to_ascii_lowercase();
    if lower == "zh-tw"
        || lower == "zh-hk"
        || lower == "zh-mo"
        || lower.starts_with("zh-hant")
    {
        NativeLocale::ZhTw
    } else if lower == "zh"
        || lower == "zh-cn"
        || lower == "zh-sg"
        || lower.starts_with("zh-hans")
    {
        NativeLocale::ZhCn
    } else {
        NativeLocale::En
    }
}

fn locale_mutex() -> &'static Mutex<NativeLocale> {
    ACTIVE_LOCALE.get_or_init(|| {
        let initial = crate::commands::settings::get_initial_locale();
        Mutex::new(normalize_native_locale(initial.as_deref()))
    })
}

pub fn active_locale() -> NativeLocale {
    locale_mutex()
        .lock()
        .map(|g| *g)
        .unwrap_or(NativeLocale::En)
}

pub fn set_active_locale(raw: &str) -> NativeLocale {
    let next = normalize_native_locale(Some(raw));
    if let Ok(mut guard) = locale_mutex().lock() {
        *guard = next;
    }
    next
}

pub fn tr(zh_cn: &'static str) -> &'static str {
    tr_for(active_locale(), zh_cn)
}

pub fn tr_for(locale: NativeLocale, zh_cn: &'static str) -> &'static str {
    if locale == NativeLocale::ZhCn {
        return zh_cn;
    }
    match (locale, zh_cn) {
        // Tray menu labels
        (NativeLocale::ZhTw, "区域截图") => "區域截圖",
        (NativeLocale::En, "区域截图") => "Capture Area",
        (NativeLocale::ZhTw, "延时截图") => "延時截圖",
        (NativeLocale::En, "延时截图") => "Delayed Capture",
        (NativeLocale::ZhTw, "重复上次选区") => "重複上次選區",
        (NativeLocale::En, "重复上次选区") => "Repeat Last Area",
        (NativeLocale::ZhTw, "剪贴板置顶贴图") => "剪貼簿置頂貼圖",
        (NativeLocale::En, "剪贴板置顶贴图") => "Pin from Clipboard",
        (NativeLocale::ZhTw, "隐藏/显示全部贴图") => "隱藏/顯示全部貼圖",
        (NativeLocale::En, "隐藏/显示全部贴图") => "Hide / Show All Pins",
        (NativeLocale::ZhTw, "侧边分屏停靠栏") => "側邊分屏停靠欄",
        (NativeLocale::En, "侧边分屏停靠栏") => "Split Side Dock",
        (NativeLocale::ZhTw, "双图分屏 / 卷帘对比") => "雙圖分屏 / 捲簾對比",
        (NativeLocale::En, "双图分屏 / 卷帘对比") => "Split / Curtain Compare",
        (NativeLocale::ZhTw, "极速看图") => "極速看圖",
        (NativeLocale::En, "极速看图") => "Photo Viewer",
        (NativeLocale::ZhTw, "隐藏 / 显示桌面图标") => "隱藏 / 顯示桌面圖示",
        (NativeLocale::En, "隐藏 / 显示桌面图标") => "Toggle Desktop Icons",
        (NativeLocale::ZhTw, "延时 3 秒截图") => "延時 3 秒截圖",
        (NativeLocale::En, "延时 3 秒截图") => "3s Self-Timer Capture",
        (NativeLocale::ZhTw, "单窗口截图") => "單視窗截圖",
        (NativeLocale::En, "单窗口截图") => "Capture Window",
        (NativeLocale::ZhTw, "极速静默识字") => "極速靜默識字",
        (NativeLocale::En, "极速静默识字") => "Silent Text Capture",
        (NativeLocale::ZhTw, "剪贴板历史") => "剪貼簿歷史",
        (NativeLocale::En, "剪贴板历史") => "Clipboard History",
        (NativeLocale::ZhTw, "队列粘贴下一条") => "佇列貼上下一條",
        (NativeLocale::En, "队列粘贴下一条") => "Paste Next in Stack",
        (NativeLocale::ZhTw, "录屏隐形提词器") => "錄屏隱形提詞器",
        (NativeLocale::En, "录屏隐形提词器") => "Stealth Teleprompter",
        (NativeLocale::ZhTw, "摄像头画中画悬浮窗") => "攝影機畫中畫懸浮窗",
        (NativeLocale::En, "摄像头画中画悬浮窗") => "Camera Bubble PiP",
        (NativeLocale::ZhTw, "滚动长截图") => "滾動長截圖",
        (NativeLocale::En, "滚动长截图") => "Scrolling Capture",
        (NativeLocale::ZhTw, "离线 OCR 识字") => "離線 OCR 識字",
        (NativeLocale::En, "离线 OCR 识字") => "Offline OCR",
        (NativeLocale::ZhTw, "自动录制 SOP 手册") => "自動錄製 SOP 手冊",
        (NativeLocale::En, "自动录制 SOP 手册") => "Record SOP Guide",
        (NativeLocale::ZhTw, "全屏录屏") => "全螢幕錄屏",
        (NativeLocale::En, "全屏录屏") => "Record Full Screen",
        (NativeLocale::ZhTw, "区域录屏") => "區域錄屏",
        (NativeLocale::En, "区域录屏") => "Record Region",
        (NativeLocale::ZhTw, "显示/隐藏后台录屏控制栏") => "顯示/隱藏後台錄屏控制欄",
        (NativeLocale::En, "显示/隐藏后台录屏控制栏") => "Show / Hide Recording Bar",
        (NativeLocale::ZhTw, "区域 GIF 动图") => "區域 GIF 動圖",
        (NativeLocale::En, "区域 GIF 动图") => "Record Area GIF",
        (NativeLocale::ZhTw, "屏幕像素取色") => "螢幕像素取色",
        (NativeLocale::En, "屏幕像素取色") => "Color Picker",
        (NativeLocale::ZhTw, "离线屏幕扫码") => "離線螢幕掃碼",
        (NativeLocale::En, "离线屏幕扫码") => "Offline QR Scan",
        (NativeLocale::ZhTw, "解除全部鼠标穿透") => "解除全部滑鼠穿透",
        (NativeLocale::En, "解除全部鼠标穿透") => "Disable All Click-Through",
        (NativeLocale::ZhTw, "打开主界面") => "開啟主介面",
        (NativeLocale::En, "打开主界面") => "Open PinShot",
        (NativeLocale::ZhTw, "退出 瞬贴 PinShot") => "退出 瞬貼 PinShot",
        (NativeLocale::En, "退出 瞬贴 PinShot") => "Quit PinShot",

        // Native pin context menu labels
        (NativeLocale::ZhTw, "复制文字内容") => "複製文字內容",
        (NativeLocale::En, "复制文字内容") => "Copy Text",
        (NativeLocale::ZhTw, "复制图片 (Ctrl+C)") => "複製圖片 (Ctrl+C)",
        (NativeLocale::En, "复制图片 (Ctrl+C)") => "Copy Image (Ctrl+C)",
        (NativeLocale::ZhTw, "保存文件 (Ctrl+S)") => "儲存檔案 (Ctrl+S)",
        (NativeLocale::En, "保存文件 (Ctrl+S)") => "Save File (Ctrl+S)",
        (NativeLocale::ZhTw, "一键美化保存") => "一鍵美化儲存",
        (NativeLocale::En, "一键美化保存") => "Beautify & Save",
        (NativeLocale::ZhTw, "重新进入标注画布 (E)") => "重新進入標註畫布 (E)",
        (NativeLocale::En, "重新进入标注画布 (E)") => "Re-annotate (E)",
        (NativeLocale::ZhTw, "离线 OCR 识字 (O)") => "離線 OCR 識字 (O)",
        (NativeLocale::En, "离线 OCR 识字 (O)") => "Offline OCR (O)",
        (NativeLocale::ZhTw, "离线扫码 (Q)") => "離線掃碼 (Q)",
        (NativeLocale::En, "离线扫码 (Q)") => "Scan QR Code (Q)",
        (NativeLocale::ZhTw, "移入侧边分屏停靠栏 (D)") => "移入側邊分屏停靠欄 (D)",
        (NativeLocale::En, "移入侧边分屏停靠栏 (D)") => "Move to Split Dock (D)",
        (NativeLocale::ZhTw, "双图分屏 / 卷帘对比 (C)") => "雙圖分屏 / 捲簾對比 (C)",
        (NativeLocale::En, "双图分屏 / 卷帘对比 (C)") => "Split / Curtain Compare (C)",
        (NativeLocale::ZhTw, "顺时针旋转 90° (R)") => "順時針旋轉 90° (R)",
        (NativeLocale::En, "顺时针旋转 90° (R)") => "Rotate 90° CW (R)",
        (NativeLocale::ZhTw, "逆时针旋转 90° (Shift+R)") => "逆時針旋轉 90° (Shift+R)",
        (NativeLocale::En, "逆时针旋转 90° (Shift+R)") => "Rotate 90° CCW (Shift+R)",
        (NativeLocale::ZhTw, "旋转 180°（上下倒置）") => "旋轉 180°（上下倒置）",
        (NativeLocale::En, "旋转 180°（上下倒置）") => "Rotate 180° (Upside Down)",
        (NativeLocale::ZhTw, "↑ 朝上 · 0°（原始方向）") => "↑ 朝上 · 0°（原始方向）",
        (NativeLocale::En, "↑ 朝上 · 0°（原始方向）") => "↑ Up · 0° (Original)",
        (NativeLocale::ZhTw, "→ 朝右 · 90°（右转）") => "→ 朝右 · 90°（右轉）",
        (NativeLocale::En, "→ 朝右 · 90°（右转）") => "→ Right · 90°",
        (NativeLocale::ZhTw, "↓ 朝下 · 180°（倒置）") => "↓ 朝下 · 180°（倒置）",
        (NativeLocale::En, "↓ 朝下 · 180°（倒置）") => "↓ Down · 180°",
        (NativeLocale::ZhTw, "← 朝左 · 270°（左转）") => "← 朝左 · 270°（左轉）",
        (NativeLocale::En, "← 朝左 · 270°（左转）") => "← Left · 270°",
        (NativeLocale::ZhTw, "水平镜像 (H)") => "水平鏡像 (H)",
        (NativeLocale::En, "水平镜像 (H)") => "Flip Horizontal (H)",
        (NativeLocale::ZhTw, "垂直翻转 (V)") => "垂直翻轉 (V)",
        (NativeLocale::En, "垂直翻转 (V)") => "Flip Vertical (V)",
        (NativeLocale::ZhTw, "放大 +10% (+)") => "放大 +10% (+)",
        (NativeLocale::En, "放大 +10% (+)") => "Zoom In +10% (+)",
        (NativeLocale::ZhTw, "缩小 -10% (-)") => "縮小 -10% (-)",
        (NativeLocale::En, "缩小 -10% (-)") => "Zoom Out -10% (-)",
        (NativeLocale::ZhTw, "不透明度 100%") => "不透明度 100%",
        (NativeLocale::En, "不透明度 100%") => "Opacity 100%",
        (NativeLocale::ZhTw, "不透明度 80%") => "不透明度 80%",
        (NativeLocale::En, "不透明度 80%") => "Opacity 80%",
        (NativeLocale::ZhTw, "不透明度 60%") => "不透明度 60%",
        (NativeLocale::En, "不透明度 60%") => "Opacity 60%",
        (NativeLocale::ZhTw, "不透明度 40%") => "不透明度 40%",
        (NativeLocale::En, "不透明度 40%") => "Opacity 40%",
        (NativeLocale::ZhTw, "缩略图模式 (M)") => "縮圖模式 (M)",
        (NativeLocale::En, "缩略图模式 (M)") => "Thumbnail Mode (M)",
        (NativeLocale::ZhTw, "锁定位置与缩放 (L)") => "鎖定位置與縮放 (L)",
        (NativeLocale::En, "锁定位置与缩放 (L)") => "Lock Position & Zoom (L)",
        (NativeLocale::ZhTw, "灰阶对比 (G)") => "灰階對比 (G)",
        (NativeLocale::En, "灰阶对比 (G)") => "Grayscale Compare (G)",
        (NativeLocale::ZhTw, "折叠为标题条 (Space)") => "摺疊為標題條 (Space)",
        (NativeLocale::En, "折叠为标题条 (Space)") => "Collapse to Bar (Space)",
        (NativeLocale::ZhTw, "开启鼠标穿透 (Ctrl+Shift+T 恢复)") => {
            "開啟滑鼠穿透 (Ctrl+Shift+T 恢復)"
        }
        (NativeLocale::En, "开启鼠标穿透 (Ctrl+Shift+T 恢复)") => {
            "Enable Click-Through (Ctrl+Shift+T to restore)"
        }
        (NativeLocale::ZhTw, "恢复 100% 与原始方向 (0)") => "恢復 100% 與原始方向 (0)",
        (NativeLocale::En, "恢复 100% 与原始方向 (0)") => "Reset 100% & Orientation (0)",
        (NativeLocale::ZhTw, "关闭贴图 (Esc)") => "關閉貼圖 (Esc)",
        (NativeLocale::En, "关闭贴图 (Esc)") => "Close Pin (Esc)",
        _ => zh_cn,
    }
}

pub fn tray_tooltip(recording: bool) -> &'static str {
    match (active_locale(), recording) {
        (NativeLocale::ZhCn, false) => "瞬贴 PinShot",
        (NativeLocale::ZhTw, false) => "瞬貼 PinShot",
        (NativeLocale::En, false) => "PinShot",
        (NativeLocale::ZhCn, true) => {
            "瞬贴 PinShot · 正在后台录屏（单击托盘显示控制栏，或按 Ctrl+Shift+R 停止）"
        }
        (NativeLocale::ZhTw, true) => {
            "瞬貼 PinShot · 正在後台錄屏（按一下托盤顯示控制欄，或按 Ctrl+Shift+R 停止）"
        }
        (NativeLocale::En, true) => {
            "PinShot · Recording in background (click tray to show bar or press Ctrl+Shift+R to stop)"
        }
    }
}

pub fn pin_rotate_submenu_label(rot_deg: i32) -> String {
    match active_locale() {
        NativeLocale::ZhCn => format!("四方向旋转与镜像（当前 {rot_deg}°）"),
        NativeLocale::ZhTw => format!("四方向旋轉與鏡像（目前 {rot_deg}°）"),
        NativeLocale::En => format!("Rotate & Flip ({rot_deg}°)"),
    }
}

pub fn pin_view_submenu_label(scale_pct: u32, opacity_pct: u32) -> String {
    match active_locale() {
        NativeLocale::ZhCn => format!("缩放与透明度（{scale_pct}% / {opacity_pct}%）"),
        NativeLocale::ZhTw => format!("縮放與透明度（{scale_pct}% / {opacity_pct}%）"),
        NativeLocale::En => format!("Zoom & Opacity ({scale_pct}% / {opacity_pct}%)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_locale_tags_cleanly() {
        assert_eq!(normalize_native_locale(Some("zh-CN")), NativeLocale::ZhCn);
        assert_eq!(normalize_native_locale(Some("zh_SG")), NativeLocale::ZhCn);
        assert_eq!(normalize_native_locale(Some("zh-TW")), NativeLocale::ZhTw);
        assert_eq!(normalize_native_locale(Some("zh-Hant-HK")), NativeLocale::ZhTw);
        assert_eq!(normalize_native_locale(Some("en-US")), NativeLocale::En);
        assert_eq!(normalize_native_locale(Some("ja")), NativeLocale::En);
        assert_eq!(normalize_native_locale(None), NativeLocale::En);
    }

    #[test]
    fn translates_core_tray_and_pin_strings() {
        assert_eq!(tr_for(NativeLocale::En, "区域截图"), "Capture Area");
        assert_eq!(tr_for(NativeLocale::ZhTw, "区域截图"), "區域截圖");
        assert_eq!(tr_for(NativeLocale::ZhCn, "区域截图"), "区域截图");
        assert_eq!(tr_for(NativeLocale::En, "关闭贴图 (Esc)"), "Close Pin (Esc)");
    }
}
