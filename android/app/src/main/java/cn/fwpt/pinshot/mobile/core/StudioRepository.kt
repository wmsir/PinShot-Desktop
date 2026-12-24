package cn.fwpt.pinshot.mobile.core

import android.content.Context
import android.content.SharedPreferences
import android.graphics.Bitmap
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.util.UUID

class StudioRepository(
    private val appContext: Context,
    private val prefs: SharedPreferences,
    private val secretStore: SecureSecretStore
) {
    val studioRootDir: File = File(appContext.filesDir, "pinshot_studio").apply { mkdirs() }
    val capturesDir: File = File(studioRootDir, "captures").apply { mkdirs() }
    val exportsDir: File = File(studioRootDir, "exports").apply { mkdirs() }

    fun writeBitmapFile(bitmap: Bitmap, prefix: String = "img", format: ExportImageFormat = ExportImageFormat.PNG, quality: Int = 92): File {
        val name = "${prefix}_${System.currentTimeMillis()}_${UUID.randomUUID().toString().take(6)}.${format.ext}"
        val dst = File(capturesDir, name)
        val bytes = StudioBitmapEngine.encodeBitmapBytes(bitmap, format, quality)
        FileOutputStream(dst).use { it.write(bytes) }
        return dst
    }

    fun writeExportFile(bytes: ByteArray, fileName: String): File {
        val safeName = fileName.replace(Regex("[\\\\/:*?\"<>|]"), "_")
        val dst = File(exportsDir, safeName)
        FileOutputStream(dst).use { it.write(bytes) }
        return dst
    }

    // ---- History (up to 1,000 items) ----
    fun loadHistory(): List<HistoryRecordItem> {
        val raw = prefs.getString("studio_history_json", "") ?: ""
        if (raw.isBlank()) return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            (0 until arr.length()).mapNotNull { idx ->
                val o = arr.optJSONObject(idx) ?: return@mapNotNull null
                val path = o.optString("filePath")
                if (path.isBlank()) return@mapNotNull null
                HistoryRecordItem(
                    id = o.optString("id", "h_$idx"),
                    kind = HistoryItemKind.entries.firstOrNull { it.id == o.optString("kind") } ?: HistoryItemKind.SCREENSHOT,
                    title = o.optString("title", "截图作品"),
                    filePath = path,
                    baseImagePath = o.optString("baseImagePath", ""),
                    annotationsJson = o.optString("annotationsJson", ""),
                    width = o.optInt("width", 0),
                    height = o.optInt("height", 0),
                    fileSizeBytes = o.optLong("fileSizeBytes", 0L),
                    starred = o.optBoolean("starred", false),
                    ocrText = o.optString("ocrText", ""),
                    uploadedUrl = o.optString("uploadedUrl", ""),
                    createdAt = o.optLong("createdAt", System.currentTimeMillis())
                )
            }
        }.getOrDefault(emptyList())
    }

    fun saveHistory(list: List<HistoryRecordItem>) {
        val capped = list.take(MAX_HISTORY_ITEMS)
        val arr = JSONArray()
        capped.forEach { h ->
            arr.put(
                JSONObject().apply {
                    put("id", h.id)
                    put("kind", h.kind.id)
                    put("title", h.title)
                    put("filePath", h.filePath)
                    put("baseImagePath", h.baseImagePath)
                    put("annotationsJson", h.annotationsJson)
                    put("width", h.width)
                    put("height", h.height)
                    put("fileSizeBytes", h.fileSizeBytes)
                    put("starred", h.starred)
                    put("ocrText", h.ocrText)
                    put("uploadedUrl", h.uploadedUrl)
                    put("createdAt", h.createdAt)
                }
            )
        }
        prefs.edit().putString("studio_history_json", arr.toString()).apply()
    }

    // ---- Staging Shelf ----
    fun loadStagingShelf(): List<StagingShelfItem> {
        val raw = prefs.getString("studio_shelf_json", "") ?: ""
        if (raw.isBlank()) return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            (0 until arr.length()).mapNotNull { i ->
                val o = arr.optJSONObject(i) ?: return@mapNotNull null
                StagingShelfItem(
                    id = o.optString("id"),
                    kind = o.optString("kind", "image"),
                    title = o.optString("title", "素材"),
                    previewText = o.optString("previewText", ""),
                    filePath = o.optString("filePath", ""),
                    textContent = o.optString("textContent", ""),
                    historyId = o.optString("historyId", ""),
                    createdAt = o.optLong("createdAt", System.currentTimeMillis())
                )
            }
        }.getOrDefault(emptyList())
    }

    fun saveStagingShelf(list: List<StagingShelfItem>) {
        val arr = JSONArray()
        list.take(40).forEach { s ->
            arr.put(
                JSONObject().apply {
                    put("id", s.id)
                    put("kind", s.kind)
                    put("title", s.title)
                    put("previewText", s.previewText)
                    put("filePath", s.filePath)
                    put("textContent", s.textContent)
                    put("historyId", s.historyId)
                    put("createdAt", s.createdAt)
                }
            )
        }
        prefs.edit().putString("studio_shelf_json", arr.toString()).apply()
    }

    // ---- Pins & Pin Groups ----
    fun loadPinGroups(): List<PinGroupItem> {
        val raw = prefs.getString("studio_pin_groups_json", "") ?: ""
        val defaultGroup = listOf(PinGroupItem("default", "默认分组", true))
        if (raw.isBlank()) return defaultGroup
        return runCatching {
            val arr = JSONArray(raw)
            val parsed = (0 until arr.length()).mapNotNull { i ->
                val o = arr.optJSONObject(i) ?: return@mapNotNull null
                PinGroupItem(
                    id = o.optString("id"),
                    name = o.optString("name", "分组"),
                    visible = o.optBoolean("visible", true),
                    createdAt = o.optLong("createdAt", System.currentTimeMillis())
                )
            }
            if (parsed.any { it.id == "default" }) parsed else defaultGroup + parsed
        }.getOrDefault(defaultGroup)
    }

    fun savePinGroups(groups: List<PinGroupItem>) {
        val arr = JSONArray()
        groups.forEach { g ->
            arr.put(JSONObject().apply {
                put("id", g.id); put("name", g.name); put("visible", g.visible); put("createdAt", g.createdAt)
            })
        }
        prefs.edit().putString("studio_pin_groups_json", arr.toString()).apply()
    }

    fun loadPins(): List<PinCardItem> {
        val raw = prefs.getString("studio_pins_json", "") ?: ""
        if (raw.isBlank()) return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            (0 until arr.length()).mapNotNull { i ->
                val o = arr.optJSONObject(i) ?: return@mapNotNull null
                PinCardItem(
                    id = o.optString("id"),
                    title = o.optString("title", "贴图"),
                    imagePath = o.optString("imagePath", ""),
                    isTextCard = o.optBoolean("isTextCard", false),
                    cardText = o.optString("cardText", ""),
                    groupId = o.optString("groupId", "default"),
                    scale = o.optDouble("scale", 1.0).toFloat(),
                    opacity = o.optDouble("opacity", 1.0).toFloat(),
                    rotationDeg = o.optInt("rotationDeg", 0),
                    flipHorizontal = o.optBoolean("flipHorizontal", false),
                    flipVertical = o.optBoolean("flipVertical", false),
                    grayscale = o.optBoolean("grayscale", false),
                    locked = o.optBoolean("locked", false),
                    clickThrough = o.optBoolean("clickThrough", false),
                    createdAt = o.optLong("createdAt", System.currentTimeMillis())
                )
            }
        }.getOrDefault(emptyList())
    }

    fun savePins(pins: List<PinCardItem>) {
        val arr = JSONArray()
        pins.forEach { p ->
            arr.put(JSONObject().apply {
                put("id", p.id); put("title", p.title); put("imagePath", p.imagePath)
                put("isTextCard", p.isTextCard); put("cardText", p.cardText); put("groupId", p.groupId)
                put("scale", p.scale.toDouble()); put("opacity", p.opacity.toDouble())
                put("rotationDeg", p.rotationDeg); put("flipHorizontal", p.flipHorizontal)
                put("flipVertical", p.flipVertical); put("grayscale", p.grayscale)
                put("locked", p.locked); put("clickThrough", p.clickThrough); put("createdAt", p.createdAt)
            })
        }
        prefs.edit().putString("studio_pins_json", arr.toString()).apply()
    }

    // ---- Smart Clipboard ----
    fun loadClipboardEntries(): List<ClipboardEntryItem> {
        val raw = prefs.getString("studio_clipboard_json", "") ?: ""
        if (raw.isBlank()) return emptyList()
        val parsed = runCatching {
            val arr = JSONArray(raw)
            (0 until arr.length()).mapNotNull { i ->
                val o = arr.optJSONObject(i) ?: return@mapNotNull null
                ClipboardEntryItem(
                    id = o.optString("id"),
                    kind = ClipboardItemKind.entries.firstOrNull { it.id == o.optString("kind") } ?: ClipboardItemKind.TEXT,
                    contentHash = o.optString("contentHash", ""),
                    textContent = o.optString("textContent", ""),
                    previewText = o.optString("previewText", ""),
                    imagePath = o.optString("imagePath", ""),
                    colorHex = o.optString("colorHex", ""),
                    isSensitive = o.optBoolean("isSensitive", false),
                    sensitiveLabel = o.optString("sensitiveLabel", ""),
                    expiresAtMs = o.optLong("expiresAtMs", 0L),
                    pinned = o.optBoolean("pinned", false),
                    note = o.optString("note", ""),
                    createdAt = o.optLong("createdAt", System.currentTimeMillis()),
                    copyCount = o.optInt("copyCount", 1)
                )
            }
        }.getOrDefault(emptyList())
        return ClipboardStudioEngine.purgeExpiredSensitive(parsed)
    }

    fun saveClipboardEntries(entries: List<ClipboardEntryItem>) {
        val arr = JSONArray()
        ClipboardStudioEngine.purgeExpiredSensitive(entries).take(200).forEach { c ->
            arr.put(JSONObject().apply {
                put("id", c.id); put("kind", c.kind.id); put("contentHash", c.contentHash)
                put("textContent", c.textContent); put("previewText", c.previewText)
                put("imagePath", c.imagePath); put("colorHex", c.colorHex)
                put("isSensitive", c.isSensitive); put("sensitiveLabel", c.sensitiveLabel)
                put("expiresAtMs", c.expiresAtMs); put("pinned", c.pinned); put("note", c.note)
                put("createdAt", c.createdAt); put("copyCount", c.copyCount)
            })
        }
        prefs.edit().putString("studio_clipboard_json", arr.toString()).apply()
    }

    // ---- Color Swatches ----
    fun loadSwatches(): List<ColorSwatchItem> {
        val raw = prefs.getString("studio_swatches_json", "") ?: ""
        if (raw.isBlank()) return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            (0 until arr.length()).mapNotNull { i ->
                val o = arr.optJSONObject(i) ?: return@mapNotNull null
                ColorSwatchItem(
                    id = o.optString("id"),
                    hex = o.optString("hex"),
                    rgb = o.optString("rgb"),
                    hsl = o.optString("hsl"),
                    tailwind = o.optString("tailwind"),
                    createdAt = o.optLong("createdAt", System.currentTimeMillis())
                )
            }
        }.getOrDefault(emptyList())
    }

    fun saveSwatches(swatches: List<ColorSwatchItem>) {
        val arr = JSONArray()
        swatches.take(64).forEach { s ->
            arr.put(JSONObject().apply {
                put("id", s.id); put("hex", s.hex); put("rgb", s.rgb)
                put("hsl", s.hsl); put("tailwind", s.tailwind); put("createdAt", s.createdAt)
            })
        }
        prefs.edit().putString("studio_swatches_json", arr.toString()).apply()
    }

    // ---- Cloud Image Host Config (Secret strictly stored in SecureSecretStore) ----
    fun loadCloudUploadConfig(): CloudUploadConfig {
        val raw = prefs.getString("studio_cloud_upload_json", "") ?: ""
        val sec = secretStore.getSecret("studio_cloud_upload_secret")
        if (raw.isBlank()) return CloudUploadConfig(secretKeyOrPass = sec)
        return runCatching {
            val o = JSONObject(raw)
            CloudUploadConfig(
                enabled = o.optBoolean("enabled", false),
                provider = ImageUploadProvider.entries.firstOrNull { it.id == o.optString("provider") } ?: ImageUploadProvider.WEBDAV,
                presetId = o.optString("presetId", "synology_nas"),
                endpoint = o.optString("endpoint", ""),
                bucket = o.optString("bucket", ""),
                region = o.optString("region", "auto"),
                pathPrefix = o.optString("pathPrefix", "PinShot"),
                accessKeyOrUser = o.optString("accessKeyOrUser", ""),
                secretKeyOrPass = sec,
                publicBaseUrl = o.optString("publicBaseUrl", ""),
                customFormField = o.optString("customFormField", "file"),
                customResponsePath = o.optString("customResponsePath", "data.url"),
                customHeaderName = o.optString("customHeaderName", "Authorization"),
                pathStyle = o.optBoolean("pathStyle", true),
                linkFormat = UploadLinkFormat.entries.firstOrNull { it.id == o.optString("linkFormat") } ?: UploadLinkFormat.MARKDOWN,
                autoUploadOnCapture = o.optBoolean("autoUploadOnCapture", false)
            )
        }.getOrDefault(CloudUploadConfig(secretKeyOrPass = sec))
    }

    fun saveCloudUploadConfig(cfg: CloudUploadConfig) {
        secretStore.putSecret("studio_cloud_upload_secret", cfg.secretKeyOrPass)
        val json = JSONObject().apply {
            put("enabled", cfg.enabled); put("provider", cfg.provider.id); put("presetId", cfg.presetId)
            put("endpoint", cfg.endpoint); put("bucket", cfg.bucket); put("region", cfg.region)
            put("pathPrefix", cfg.pathPrefix); put("accessKeyOrUser", cfg.accessKeyOrUser)
            put("publicBaseUrl", cfg.publicBaseUrl); put("customFormField", cfg.customFormField)
            put("customResponsePath", cfg.customResponsePath); put("customHeaderName", cfg.customHeaderName)
            put("pathStyle", cfg.pathStyle); put("linkFormat", cfg.linkFormat.id)
            put("autoUploadOnCapture", cfg.autoUploadOnCapture)
        }.toString()
        prefs.edit().putString("studio_cloud_upload_json", json).apply()
    }

    // ---- Studio Preferences & JSON Backup / Restore ----
    fun loadStudioPrefs(): StudioAppPreferences {
        val raw = prefs.getString("studio_prefs_json", "") ?: ""
        if (raw.isBlank()) return StudioAppPreferences()
        return runCatching {
            val o = JSONObject(raw)
            StudioAppPreferences(
                exportFormat = ExportImageFormat.entries.firstOrNull { it.id == o.optString("exportFormat") } ?: ExportImageFormat.PNG,
                jpegQuality = o.optInt("jpegQuality", 92).coerceIn(50, 100),
                filenameTemplate = o.optString("filenameTemplate", "PinShot_{type}_{yyyyMMdd}_{HHmmss}"),
                filenameSeq = o.optInt("filenameSeq", 1).coerceAtLeast(1),
                clipboardAutoBurnSec = o.optInt("clipboardAutoBurnSec", 300),
                clipboardMaxItems = o.optInt("clipboardMaxItems", 200),
                autoCaptureClipboardOnResume = o.optBoolean("autoCaptureClipboardOnResume", true),
                teleprompterSpeed = o.optDouble("teleprompterSpeed", 48.0).toFloat(),
                teleprompterFontSp = o.optInt("teleprompterFontSp", 28),
                teleprompterMirror = o.optBoolean("teleprompterMirror", false),
                teleprompterOpacity = o.optDouble("teleprompterOpacity", 0.92).toFloat()
            )
        }.getOrDefault(StudioAppPreferences())
    }

    fun saveStudioPrefs(p: StudioAppPreferences) {
        val json = JSONObject().apply {
            put("exportFormat", p.exportFormat.id); put("jpegQuality", p.jpegQuality)
            put("filenameTemplate", p.filenameTemplate); put("filenameSeq", p.filenameSeq)
            put("clipboardAutoBurnSec", p.clipboardAutoBurnSec); put("clipboardMaxItems", p.clipboardMaxItems)
            put("autoCaptureClipboardOnResume", p.autoCaptureClipboardOnResume)
            put("teleprompterSpeed", p.teleprompterSpeed.toDouble()); put("teleprompterFontSp", p.teleprompterFontSp)
            put("teleprompterMirror", p.teleprompterMirror); put("teleprompterOpacity", p.teleprompterOpacity.toDouble())
        }.toString()
        prefs.edit().putString("studio_prefs_json", json).apply()
    }

    fun exportBackupJson(studioPrefs: StudioAppPreferences, swatches: List<ColorSwatchItem>, groups: List<PinGroupItem>): String {
        return JSONObject().apply {
            put("schema", "pinshot-mobile-backup-v1")
            put("exportedAt", System.currentTimeMillis())
            put("studioPrefs", JSONObject(prefs.getString("studio_prefs_json", "{}") ?: "{}"))
            put("swatchesCount", swatches.size)
            put("swatches", JSONArray().apply {
                swatches.forEach { s ->
                    put(JSONObject().apply {
                        put("id", s.id); put("hex", s.hex); put("rgb", s.rgb); put("hsl", s.hsl); put("tailwind", s.tailwind)
                    })
                }
            })
            put("pinGroups", JSONArray().apply {
                groups.forEach { g -> put(JSONObject().apply { put("id", g.id); put("name", g.name); put("visible", g.visible) }) }
            })
        }.toString(2)
    }

    fun importBackupJson(raw: String): Result<String> = runCatching {
        val o = JSONObject(raw)
        if (o.optString("schema") != "pinshot-mobile-backup-v1") {
            error("备份文件格式不匹配，仅支持 PinShot 导出的 JSON 备份")
        }
        o.optJSONObject("studioPrefs")?.let { prefs.edit().putString("studio_prefs_json", it.toString()).apply() }
        o.optJSONArray("swatches")?.let { prefs.edit().putString("studio_swatches_json", it.toString()).apply() }
        o.optJSONArray("pinGroups")?.let { prefs.edit().putString("studio_pin_groups_json", it.toString()).apply() }
        "已成功恢复偏好设置、色板与贴图分组"
    }

    fun clearStudioFiles() {
        runCatching { studioRootDir.deleteRecursively() }
        studioRootDir.mkdirs(); capturesDir.mkdirs(); exportsDir.mkdirs()
    }
}

object OfflineLegalDocuments {
    val PRIVACY_POLICY: String = """
        瞬贴 PinShot 隐私政策（离线内置版）
        生效日期：2026-12-21 · 联系支持：admin@fwpt.cn

        1. 本地离线优先承诺
        瞬贴 PinShot 严格坚持「本地离线优先」原则：
        • 截屏、标注、马赛克/模糊、照片精修、像素取色、离线二维码识别、端侧文字识别与智能脱敏、长图拼接、PDF/GIF/SOP 手册导出及本地影音播放全部在您的设备本地完成，绝不向第三方服务器上传您的图片、视频、屏幕画面或剪贴板记录。
        • 敏感剪贴板内容（如验证码、密码、银行卡号、API 密钥）自动启用阅后即焚定时清理，且不会被写入云端同步文件。

        2. 可选网络功能与凭据安全
        • 个人图床（WebDAV / NAS / S3 / 自定义 HTTP）、云盘片源及自定义大模型翻译仅在您主动配置并触发时，直连您指定的服务端点。
        • 所有图床密钥、NAS 密码、翻译 API Key 均通过系统硬件级安全存储加密保存，绝不明文落盘或打印日志。

        3. 权限最小化原则
        • 屏幕捕获 / 录屏权限仅在您主动发起截屏或录屏时向系统申请。
        • 悬浮窗权限仅在您主动开启跨应用悬浮贴图时使用。
        • 相册与媒体权限仅用于导入待编辑图片/视频及保存您的导出作品。

        4. 数据完全自主控制
        • 您可随时在「设置 → 隐私安全」中一键清除本机全部历史记录、缓存文件、加密凭据与偏好设置。
    """.trimIndent()

    val TERMS_OF_SERVICE: String = """
        瞬贴 PinShot 用户协议与权益说明（离线内置版）
        版本：v1.12.14 · 官方网站：https://fwpt.cn

        1. 永久免费核心能力
        基础截屏/导入、核心标注工具、手动马赛克与模糊打码、5 个贴图、像素取色与色板、离线扫码、多图转 PDF、双图对比、剪贴板管理、悬浮提词器与全格式本地影音播放永久免费，绝无广告与导出强制水印。

        2. Pro 专业版权益
        升级 Pro 专业版可解锁无限贴图与分组、高清录屏与视频转 GIF、滚动长图拼接、端侧离线识字与智能脱敏、标注高阶工具（聚光灯/放大镜/步骤序号/荧光笔）、美化与自定义水印、SOP 操作手册导出、个人图床/云同步、离线双语字幕学习与云盘/NAS 海报墙。

        3. 订阅与购买说明
        应用商店版本通过官方应用内购买完成权益解锁与恢复购买，绝不绕过商店结算规则；您可随时在系统账户设置中管理订阅或点击「恢复购买」同步权益。

        4. 合规使用提示
        请仅对拥有合法权限的内容进行截屏、录屏、文字识别与文档归档，遵守当地法律法规与第三方平台条款。
    """.trimIndent()
}
