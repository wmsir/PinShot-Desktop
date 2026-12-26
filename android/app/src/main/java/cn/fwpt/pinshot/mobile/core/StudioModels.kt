package cn.fwpt.pinshot.mobile.core

import org.json.JSONArray
import org.json.JSONObject

enum class AnnotationToolId(val id: String, val label: String, val isPro: Boolean = false) {
    SELECT("select", "选择", false),
    RECT("rect", "矩形", false),
    ELLIPSE("ellipse", "椭圆", false),
    ARROW("arrow", "箭头", false),
    LINE("line", "直线", false),
    PEN("pen", "画笔", false),
    HIGHLIGHT("highlight", "荧光笔", true),
    STEP_NUMBER("stepNumber", "步骤", true),
    TEXT("text", "文字", false),
    MOSAIC("mosaic", "马赛克", false),
    BLUR("blur", "模糊", false),
    SPOTLIGHT("spotlight", "聚光灯", true),
    RULER("ruler", "标尺", false),
    LOUPE("loupe", "放大镜", true),
    ERASER("eraser", "智能擦除", false);

    companion object {
        fun fromId(id: String): AnnotationToolId = entries.firstOrNull { it.id == id } ?: RECT
    }
}

data class Vec2F(val x: Float, val y: Float)

data class RectAreaInt(val x: Int, val y: Int, val width: Int, val height: Int)

data class AnnotationItem(
    val id: String,
    val tool: AnnotationToolId,
    val colorHex: String = "#EF4444",
    val strokeWidth: Float = 5f,
    val startX: Float = 0f,
    val startY: Float = 0f,
    val endX: Float = 0f,
    val endY: Float = 0f,
    val points: List<Vec2F> = emptyList(),
    val text: String = "",
    val stepNumber: Int = 1,
    val fontSize: Float = 26f,
    val backgroundColorHex: String = "transparent",
    val filled: Boolean = false,
    val mosaicBlockSize: Int = 14,
    val blurRadius: Int = 12
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id)
        put("tool", tool.id)
        put("colorHex", colorHex)
        put("strokeWidth", strokeWidth.toDouble())
        put("startX", startX.toDouble())
        put("startY", startY.toDouble())
        put("endX", endX.toDouble())
        put("endY", endY.toDouble())
        put("points", JSONArray().apply {
            points.forEach { p ->
                put(JSONObject().apply {
                    put("x", p.x.toDouble())
                    put("y", p.y.toDouble())
                })
            }
        })
        put("text", text)
        put("stepNumber", stepNumber)
        put("fontSize", fontSize.toDouble())
        put("backgroundColorHex", backgroundColorHex)
        put("filled", filled)
        put("mosaicBlockSize", mosaicBlockSize)
        put("blurRadius", blurRadius)
    }

    companion object {
        fun fromJson(obj: JSONObject): AnnotationItem {
            val ptsArr = obj.optJSONArray("points")
            val pts = buildList {
                if (ptsArr != null) {
                    for (i in 0 until ptsArr.length()) {
                        val p = ptsArr.optJSONObject(i) ?: continue
                        add(Vec2F(p.optDouble("x", 0.0).toFloat(), p.optDouble("y", 0.0).toFloat()))
                    }
                }
            }
            return AnnotationItem(
                id = obj.optString("id", "ann_${System.nanoTime()}"),
                tool = AnnotationToolId.fromId(obj.optString("tool", "rect")),
                colorHex = obj.optString("colorHex", "#EF4444"),
                strokeWidth = obj.optDouble("strokeWidth", 5.0).toFloat(),
                startX = obj.optDouble("startX", 0.0).toFloat(),
                startY = obj.optDouble("startY", 0.0).toFloat(),
                endX = obj.optDouble("endX", 0.0).toFloat(),
                endY = obj.optDouble("endY", 0.0).toFloat(),
                points = pts,
                text = obj.optString("text", ""),
                stepNumber = obj.optInt("stepNumber", 1),
                fontSize = obj.optDouble("fontSize", 26.0).toFloat(),
                backgroundColorHex = obj.optString("backgroundColorHex", "transparent"),
                filled = obj.optBoolean("filled", false),
                mosaicBlockSize = obj.optInt("mosaicBlockSize", 14),
                blurRadius = obj.optInt("blurRadius", 12)
            )
        }

        fun listToJson(list: List<AnnotationItem>): String =
            JSONArray().apply { list.forEach { put(it.toJson()) } }.toString()

        fun listFromJson(raw: String): List<AnnotationItem> {
            if (raw.isBlank()) return emptyList()
            val arr = runCatching { JSONArray(raw) }.getOrNull() ?: return emptyList()
            return buildList {
                for (i in 0 until arr.length()) {
                    val obj = arr.optJSONObject(i) ?: continue
                    add(fromJson(obj))
                }
            }
        }
    }
}

data class BeautifyPreset(
    val id: String,
    val name: String,
    val gradientStart: String,
    val gradientEnd: String,
    val angleDeg: Float
)

data class WatermarkConfig(
    val enabled: Boolean = false,
    val text: String = "",
    val opacity: Float = 0.28f,
    val position: String = "tile", // tile, bottom_right, center
    val fontSizePx: Float = 22f,
    val includeTimestamp: Boolean = false
)

enum class BeautifyAspectRatio(val id: String, val label: String, val ratio: Float?) {
    AUTO("auto", "自适应", null),
    R_16_9("16:9", "16:9", 16f / 9f),
    R_4_3("4:3", "4:3", 4f / 3f),
    R_3_4("3:4", "3:4", 3f / 4f),
    R_1_1("1:1", "1:1", 1f)
}

data class BeautifyConfig(
    val enabled: Boolean = false,
    val presetId: String = "glacier_blue",
    val paddingPx: Int = 48,
    val cornerRadiusPx: Int = 18,
    val shadowBlurPx: Int = 26,
    val showWindowChrome: Boolean = false,
    val gradientStart: String = "#38BDF8",
    val gradientEnd: String = "#2563EB",
    val angleDeg: Float = 135f,
    val aspectRatio: BeautifyAspectRatio = BeautifyAspectRatio.AUTO,
    val autoEdgeGradient: Boolean = false,
    val watermark: WatermarkConfig = WatermarkConfig()
)

val DEFAULT_BEAUTIFY_PRESETS: List<BeautifyPreset> = listOf(
    BeautifyPreset("glacier_blue", "冰川蓝", "#38BDF8", "#2563EB", 135f),
    BeautifyPreset("twilight_purple", "暮光紫", "#A855F7", "#4F46E5", 135f),
    BeautifyPreset("mint_teal", "薄荷青", "#2DD4BF", "#0D9488", 135f),
    BeautifyPreset("warm_sunset", "暖阳橙", "#FB923C", "#F43F5E", 135f),
    BeautifyPreset("night_frost", "暗夜磨砂", "#1E293B", "#0F172A", 145f),
    BeautifyPreset("minimal_white", "极简纯白", "#F8FAFC", "#E2E8F0", 180f)
)

enum class CropAspectPreset(val id: String, val label: String, val ratio: Float?) {
    FREE("free", "自由裁剪", null),
    ORIGINAL("original", "原图比例", 0f),
    R_1_1("1:1", "1:1 头像", 1f),
    R_4_3("4:3", "4:3 常规", 4f / 3f),
    R_3_2("3:2", "3:2 相机", 3f / 2f),
    R_16_9("16:9", "16:9 宽屏", 16f / 9f),
    R_9_16("9:16", "9:16 竖屏", 9f / 16f),
    R_3_4("3:4", "3:4 笔记", 3f / 4f),
    R_2_3("2:3", "2:3 证件", 2f / 3f)
}

data class NormalizedCropRect(
    val x: Float = 0f,
    val y: Float = 0f,
    val w: Float = 1f,
    val h: Float = 1f
)

data class PhotoAdjustments(
    val exposure: Float = 0f,      // -100..100
    val brightness: Float = 0f,    // -100..100
    val contrast: Float = 0f,      // -100..100
    val saturation: Float = 0f,    // -100..100
    val temperature: Float = 0f,   // -100..100
    val tint: Float = 0f,          // -100..100
    val highlights: Float = 0f,    // -100..100
    val shadows: Float = 0f,       // -100..100
    val sharpen: Float = 0f,       // 0..100
    val vignette: Float = 0f,      // 0..100
    val blur: Float = 0f,          // 0..20
    val grayscale: Float = 0f,     // 0..1
    val sepia: Float = 0f          // 0..1
)

data class PhotoFilterPreset(
    val id: String,
    val name: String,
    val swatchStart: String,
    val swatchEnd: String,
    val adjustments: PhotoAdjustments
)

val PHOTO_FILTER_PRESETS: List<PhotoFilterPreset> = listOf(
    PhotoFilterPreset("none", "原图", "#E2E8F0", "#94A3B8", PhotoAdjustments()),
    PhotoFilterPreset("vivid", "通透增强", "#38BDF8", "#2563EB", PhotoAdjustments(exposure = 8f, contrast = 14f, saturation = 22f, sharpen = 18f, shadows = 10f)),
    PhotoFilterPreset("fresh", "日系清新", "#BAE6FD", "#E0F2FE", PhotoAdjustments(exposure = 12f, brightness = 6f, contrast = -8f, saturation = -10f, temperature = -16f, shadows = 18f)),
    PhotoFilterPreset("fuji", "胶片经典", "#34D399", "#0F766E", PhotoAdjustments(contrast = 12f, saturation = 8f, temperature = -8f, tint = -12f, shadows = 12f, vignette = 18f)),
    PhotoFilterPreset("sunset", "温暖夕阳", "#FB923C", "#EC4899", PhotoAdjustments(exposure = 6f, contrast = 10f, saturation = 18f, temperature = 34f, tint = 8f, vignette = 20f)),
    PhotoFilterPreset("teal_orange", "青橙电影", "#06B6D4", "#F97316", PhotoAdjustments(contrast = 20f, saturation = 14f, temperature = 14f, tint = -14f, shadows = -10f, vignette = 26f)),
    PhotoFilterPreset("mono", "极简黑白", "#F8FAFC", "#475569", PhotoAdjustments(contrast = 16f, sharpen = 12f, grayscale = 1f)),
    PhotoFilterPreset("noir", "高反差黑白", "#64748B", "#020617", PhotoAdjustments(exposure = -6f, contrast = 42f, shadows = -18f, sharpen = 20f, vignette = 35f, grayscale = 1f)),
    PhotoFilterPreset("vintage", "复古怀旧", "#D97706", "#78350F", PhotoAdjustments(contrast = -6f, saturation = -18f, temperature = 22f, vignette = 30f, sepia = 0.42f)),
    PhotoFilterPreset("cool_tech", "冷调科技", "#818CF8", "#0F172A", PhotoAdjustments(contrast = 18f, saturation = 6f, temperature = -28f, tint = 6f, sharpen = 14f)),
    PhotoFilterPreset("soft_portrait", "柔和人像", "#FBCFE8", "#FDE68A", PhotoAdjustments(exposure = 10f, contrast = -10f, saturation = 4f, temperature = 10f, shadows = 22f, highlights = -12f)),
    PhotoFilterPreset("night_lift", "夜景提亮", "#1E3A8A", "#38BDF8", PhotoAdjustments(exposure = 22f, contrast = 12f, shadows = 42f, highlights = -16f, sharpen = 16f))
)

data class OcrTextBlock(
    val id: String,
    val text: String,
    val bounds: RectAreaInt,
    val confidence: Float = 0.95f
)

data class OcrResultData(
    val sourceWidth: Int,
    val sourceHeight: Int,
    val fullText: String,
    val blocks: List<OcrTextBlock>,
    val elapsedMs: Long,
    val engineName: String = "端侧离线识字引擎"
)

enum class PiiCategory(val wireName: String, val label: String) {
    PHONE("phone", "手机号"),
    ID_CARD("id_card", "身份证号"),
    BANK_CARD("bank_card", "银行卡号"),
    EMAIL("email", "邮箱"),
    IPV4("ipv4", "IP地址"),
    API_TOKEN("api_token", "API密钥"),
    AMOUNT("amount", "金额")
}

data class PiiMatchItem(
    val category: PiiCategory,
    val maskedPreview: String,
    val rect: RectAreaInt,
    val confidence: Float
)

enum class QrPayloadKind(val label: String) {
    URL("网页链接"),
    WIFI("Wi-Fi 网络"),
    EMAIL("电子邮箱"),
    PHONE("电话号码"),
    TEXT("纯文本")
}

data class QrDecodedItem(
    val rawValue: String,
    val kind: QrPayloadKind,
    val scanTypeLabel: String,
    val displayTitle: String,
    val wifiSsid: String = "",
    val wifiPassword: String = "",
    val safeHttpUrl: String = ""
)

enum class ColorCopyFormat(val id: String, val label: String) {
    HEX("hex", "HEX"),
    HEX_NO_HASH("hex_no_hash", "无#"),
    RGB("rgb", "RGB"),
    HSL("hsl", "HSL"),
    TAILWIND("tailwind", "Tailwind")
}

data class ColorSwatchItem(
    val id: String,
    val hex: String,
    val rgb: String,
    val hsl: String,
    val tailwind: String,
    val createdAt: Long = System.currentTimeMillis()
)

enum class ClipboardItemKind(val id: String, val label: String) {
    TEXT("text", "文本"),
    IMAGE("image", "图片"),
    COLOR("color", "色值"),
    LINK("link", "链接"),
    CODE("code", "代码")
}

enum class ClipboardTextTransform(val id: String, val label: String) {
    PLAIN_TEXT("plain_text", "纯文本清理"),
    PDF_MERGE_LINES("pdf_merge_lines", "PDF合并断行"),
    JSON_PRETTY("json_pretty", "JSON格式化"),
    JSON_MINIFY("json_minify", "JSON压缩"),
    REMOVE_EMPTY_LINES("remove_empty_lines", "去空行"),
    UPPERCASE("uppercase", "转大写"),
    LOWERCASE("lowercase", "转小写"),
    BASE64_DECODE("base64_decode", "Base64解码"),
    BASE64_ENCODE("base64_encode", "Base64编码"),
    TIMESTAMP_CONVERT("timestamp_convert", "时间戳转换")
}

data class ClipboardEntryItem(
    val id: String,
    val kind: ClipboardItemKind,
    val contentHash: String,
    val textContent: String,
    val previewText: String,
    val imagePath: String = "",
    val colorHex: String = "",
    val isSensitive: Boolean = false,
    val sensitiveLabel: String = "",
    val expiresAtMs: Long = 0L,
    val pinned: Boolean = false,
    val note: String = "",
    val createdAt: Long = System.currentTimeMillis(),
    val copyCount: Int = 1
)

data class PinGroupItem(
    val id: String,
    val name: String,
    val visible: Boolean = true,
    val createdAt: Long = System.currentTimeMillis()
)

data class PinCardItem(
    val id: String,
    val title: String,
    val imagePath: String = "",
    val isTextCard: Boolean = false,
    val cardText: String = "",
    val groupId: String = "default",
    val scale: Float = 1.0f,
    val opacity: Float = 1.0f,
    val rotationDeg: Int = 0,
    val flipHorizontal: Boolean = false,
    val flipVertical: Boolean = false,
    val grayscale: Boolean = false,
    val locked: Boolean = false,
    val clickThrough: Boolean = false,
    val createdAt: Long = System.currentTimeMillis()
)

enum class HistoryItemKind(val id: String, val label: String) {
    SCREENSHOT("screenshot", "截图"),
    ANNOTATED("annotated", "标注"),
    PHOTO_EDIT("photo_edit", "精修"),
    STITCH("stitch", "长图"),
    VIDEO("video", "录屏"),
    GIF("gif", "GIF"),
    PDF("pdf", "PDF"),
    SOP_GUIDE("sop_guide", "操作手册")
}

data class HistoryRecordItem(
    val id: String,
    val kind: HistoryItemKind,
    val title: String,
    val filePath: String,
    val baseImagePath: String = "",
    val annotationsJson: String = "",
    val width: Int = 0,
    val height: Int = 0,
    val fileSizeBytes: Long = 0L,
    val starred: Boolean = false,
    val ocrText: String = "",
    val uploadedUrl: String = "",
    val createdAt: Long = System.currentTimeMillis()
)

data class StagingShelfItem(
    val id: String,
    val kind: String, // image, video, text
    val title: String,
    val previewText: String,
    val filePath: String = "",
    val textContent: String = "",
    val historyId: String = "",
    val createdAt: Long = System.currentTimeMillis()
)

data class SopStepItem(
    val id: String,
    val stepNumber: Int,
    val title: String,
    val note: String,
    val imagePath: String,
    val uploadedUrl: String = "",
    val width: Int = 0,
    val height: Int = 0
)

enum class ImageUploadProvider(val id: String, val label: String) {
    NONE("none", "未启用"),
    WEBDAV("webdav", "WebDAV / NAS"),
    S3_COMPATIBLE("s3_compatible", "S3 兼容对象存储"),
    CUSTOM_HTTP("custom_http", "自定义 HTTP 接口")
}

enum class UploadLinkFormat(val id: String, val label: String) {
    MARKDOWN("markdown", "Markdown"),
    HTML("html", "HTML"),
    URL("url", "纯链接")
}

data class CloudUploadConfig(
    val enabled: Boolean = false,
    val provider: ImageUploadProvider = ImageUploadProvider.WEBDAV,
    val presetId: String = "synology_nas",
    val endpoint: String = "",
    val bucket: String = "",
    val region: String = "auto",
    val pathPrefix: String = "PinShot",
    val accessKeyOrUser: String = "",
    val secretKeyOrPass: String = "",
    val publicBaseUrl: String = "",
    val customFormField: String = "file",
    val customResponsePath: String = "data.url",
    val customHeaderName: String = "Authorization",
    val pathStyle: Boolean = true,
    val linkFormat: UploadLinkFormat = UploadLinkFormat.MARKDOWN,
    val autoUploadOnCapture: Boolean = false
)

enum class ExportImageFormat(val id: String, val ext: String, val mime: String, val label: String) {
    PNG("png", "png", "image/png", "PNG 无损"),
    JPEG("jpeg", "jpg", "image/jpeg", "JPEG 通用"),
    WEBP("webp", "webp", "image/webp", "WebP 轻量化")
}

data class StudioAppPreferences(
    val exportFormat: ExportImageFormat = ExportImageFormat.PNG,
    val jpegQuality: Int = 92,
    val filenameTemplate: String = "PinShot_{type}_{yyyyMMdd}_{HHmmss}",
    val filenameSeq: Int = 1,
    val clipboardAutoBurnSec: Int = 300,
    val clipboardMaxItems: Int = 200,
    val autoCaptureClipboardOnResume: Boolean = true,
    val teleprompterSpeed: Float = 48f,
    val teleprompterFontSp: Int = 28,
    val teleprompterMirror: Boolean = false,
    val teleprompterOpacity: Float = 0.92f
)

const val FREE_PIN_LIMIT = 5
const val MAX_HISTORY_ITEMS = 1000

data class CloudDriveQuickPreset(
    val id: String,
    val title: String,
    val kindWireName: String,
    val defaultEndpoint: String,
    val defaultRootPath: String,
    val accountLabel: String,
    val secretLabel: String,
    val setupGuide: String,
    val usesBearerToken: Boolean = false
)

val DEFAULT_CLOUD_DRIVE_QUICK_PRESETS: List<CloudDriveQuickPreset> = listOf(
    CloudDriveQuickPreset(
        id = "doc_aliyun_direct",
        title = "阿里云盘（官方直连）",
        kindWireName = "aliyun_drive",
        defaultEndpoint = "https://openapi.alipan.com",
        defaultRootPath = "/",
        accountLabel = "空间 ID（可选，留空自动获取资源库）",
        secretLabel = "阿里云盘授权访问令牌（Access Token）",
        setupGuide = "输入阿里云盘授权 Access Token 即可免桥接直连浏览、下载转换并回传扫描文档（凭据采用本机硬件安全加密存储）",
        usesBearerToken = true
    ),
    CloudDriveQuickPreset(
        id = "doc_baidu_direct",
        title = "百度网盘（官方直连）",
        kindWireName = "baidu_netdisk",
        defaultEndpoint = "https://pan.baidu.com",
        defaultRootPath = "/apps/PinShot",
        accountLabel = "备注名称（选填）",
        secretLabel = "百度网盘授权访问令牌（Access Token）",
        setupGuide = "输入百度网盘授权 Access Token 或使用上方安全登录获取令牌，即可直连浏览网盘文档目录并双向同步（默认目录 /apps/PinShot）",
        usesBearerToken = true
    ),
    CloudDriveQuickPreset(
        id = "doc_onedrive_direct",
        title = "OneDrive（官方直连）",
        kindWireName = "one_drive",
        defaultEndpoint = "https://graph.microsoft.com/v1.0",
        defaultRootPath = "/PinShot-DocVault",
        accountLabel = "账号备注（选填）",
        secretLabel = "OneDrive 授权访问令牌（Access Token）",
        setupGuide = "支持通过 OAuth 2.0 安全授权登录自动续期或填入访问令牌，一键双向同步 /PinShot-DocVault/ 文档库",
        usesBearerToken = true
    ),
    CloudDriveQuickPreset(
        id = "doc_quark_bridge",
        title = "夸克网盘（官方直连 / WebDAV）",
        kindWireName = "quark_drive",
        defaultEndpoint = "https://drive-pc.quark.cn",
        defaultRootPath = "/",
        accountLabel = "WebDAV 用户名（使用官方令牌直连时留空）",
        secretLabel = "授权令牌（Access Token / Cookie）或 WebDAV 密码",
        setupGuide = "支持夸克开放接口令牌直连，也可改填 OpenList / AList WebDAV 地址双向同步文档",
        usesBearerToken = false
    ),
    CloudDriveQuickPreset(
        id = "doc_tianyi_direct",
        title = "天翼云盘（官方直连 / WebDAV）",
        kindWireName = "tianyi_cloud",
        defaultEndpoint = "https://cloud.189.cn",
        defaultRootPath = "/",
        accountLabel = "账号备注（可选）",
        secretLabel = "天翼云盘访问令牌（Access Token）或 WebDAV 密码",
        setupGuide = "支持天翼云盘 OAuth 访问令牌直连或标准 WebDAV 网关双向同步文档",
        usesBearerToken = true
    ),
    CloudDriveQuickPreset(
        id = "doc_115_direct",
        title = "115 网盘（官方直连 / WebDAV）",
        kindWireName = "drive_115",
        defaultEndpoint = "https://proapi.115.com",
        defaultRootPath = "/",
        accountLabel = "账号备注（可选）",
        secretLabel = "115 开放平台 Access Token 或 WebDAV 密码",
        setupGuide = "支持 115 开放平台 Access Token 直连浏览、下载转换与回传扫描文档",
        usesBearerToken = true
    ),
    CloudDriveQuickPreset(
        id = "doc_google_drive",
        title = "Google Drive（官方直连）",
        kindWireName = "google_drive",
        defaultEndpoint = "https://www.googleapis.com/drive/v3",
        defaultRootPath = "/",
        accountLabel = "Google 账号备注（可选）",
        secretLabel = "Google Drive OAuth Access Token",
        setupGuide = "支持 OAuth 2.0 授权登录与自动续期，直连 Google Drive 浏览、下载与回传文档",
        usesBearerToken = true
    ),
    CloudDriveQuickPreset(
        id = "doc_dropbox",
        title = "Dropbox（官方直连）",
        kindWireName = "dropbox",
        defaultEndpoint = "https://api.dropboxapi.com/2",
        defaultRootPath = "/",
        accountLabel = "Dropbox 账号备注（可选）",
        secretLabel = "Dropbox OAuth Access Token",
        setupGuide = "支持 OAuth 2.0 PKCE 安全登录与自动续期，直连 Dropbox 双向同步文档",
        usesBearerToken = true
    ),
    CloudDriveQuickPreset(
        id = "doc_webdav_nas",
        title = "NAS / WebDAV（群晖·飞牛·极空间）",
        kindWireName = "web_dav",
        defaultEndpoint = "https://nas.local:5006",
        defaultRootPath = "/Documents",
        accountLabel = "NAS 账号",
        secretLabel = "NAS 密码",
        setupGuide = "支持群晖、威联通、飞牛 fnOS、极空间、坚果云等标准 WebDAV 文档库，手机与电脑无缝同步",
        usesBearerToken = false
    )
)
