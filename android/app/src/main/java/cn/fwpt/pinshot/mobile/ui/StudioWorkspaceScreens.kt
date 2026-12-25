package cn.fwpt.pinshot.mobile.ui

import android.graphics.Bitmap
import android.net.Uri
import android.util.Base64
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import cn.fwpt.pinshot.mobile.core.AnnotationItem
import cn.fwpt.pinshot.mobile.core.AnnotationToolId
import cn.fwpt.pinshot.mobile.core.BeautifyAspectRatio
import cn.fwpt.pinshot.mobile.core.BeautifyConfig
import cn.fwpt.pinshot.mobile.core.CloudUploadAndTranslateClient
import cn.fwpt.pinshot.mobile.core.CloudUploadConfig
import cn.fwpt.pinshot.mobile.core.ColorCopyFormat
import cn.fwpt.pinshot.mobile.core.ColorSwatchItem
import cn.fwpt.pinshot.mobile.core.ColorToolkit
import cn.fwpt.pinshot.mobile.core.CropAspectPreset
import cn.fwpt.pinshot.mobile.core.DEFAULT_BEAUTIFY_PRESETS
import cn.fwpt.pinshot.mobile.core.EntitlementSnapshot
import cn.fwpt.pinshot.mobile.core.ExportImageFormat
import cn.fwpt.pinshot.mobile.core.FilenameTemplateEngine
import cn.fwpt.pinshot.mobile.core.HistoryItemKind
import cn.fwpt.pinshot.mobile.core.HistoryRecordItem
import cn.fwpt.pinshot.mobile.core.NormalizedCropRect
import cn.fwpt.pinshot.mobile.core.OcrPostFormatter
import cn.fwpt.pinshot.mobile.core.OcrResultData
import cn.fwpt.pinshot.mobile.core.PHOTO_FILTER_PRESETS
import cn.fwpt.pinshot.mobile.core.Pdf14Exporter
import cn.fwpt.pinshot.mobile.core.PdfPageInput
import cn.fwpt.pinshot.mobile.core.PdfPageSizeMode
import cn.fwpt.pinshot.mobile.core.PhotoAdjustments
import cn.fwpt.pinshot.mobile.core.PiiRedactionEngine
import cn.fwpt.pinshot.mobile.core.ProFeatureKey
import cn.fwpt.pinshot.mobile.core.QrDecodedItem
import cn.fwpt.pinshot.mobile.core.QrPayloadKind
import cn.fwpt.pinshot.mobile.core.SopGuideExporter
import cn.fwpt.pinshot.mobile.core.SopStepItem
import cn.fwpt.pinshot.mobile.core.StudioAppPreferences
import cn.fwpt.pinshot.mobile.core.StudioBitmapEngine
import cn.fwpt.pinshot.mobile.core.StudioRepository
import cn.fwpt.pinshot.mobile.core.Vec2F
import cn.fwpt.pinshot.mobile.core.WatermarkConfig
import cn.fwpt.pinshot.mobile.core.WhisperAndEntitlementCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

enum class StudioToolSheet {
    NONE,
    ANNOTATE,
    PHOTO_EDITOR,
    OCR_TRANSLATE,
    COLOR_PICKER,
    QR_SCANNER,
    MULTI_STITCH,
    SCROLL_STITCH,
    PDF_EXPORT,
    SOP_BUILDER,
    SPLIT_COMPARE,
    VIDEO_TO_GIF,
    TELEPROMPTER
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun StudioLaunchpadTabScreen(
    entitlement: EntitlementSnapshot,
    isRecordingScreen: Boolean,
    recordingElapsedSec: Long,
    recentHistory: List<HistoryRecordItem>,
    swatches: List<ColorSwatchItem>,
    pinCount: Int,
    clipboardCount: Int,
    shelfCount: Int,
    onRequestScreenCapture: (delayMs: Long) -> Unit,
    onToggleScreenRecord: (withAudio: Boolean) -> Unit,
    onPickImageForTool: (StudioToolSheet) -> Unit,
    onOpenMultiImageTool: (StudioToolSheet) -> Unit,
    onOpenTeleprompter: () -> Unit,
    onOpenVideoToGif: () -> Unit,
    onOpenHistoryItemInEditor: (HistoryRecordItem, Boolean) -> Unit,
    onCopyText: (String, String) -> Unit,
    onClearSwatches: () -> Unit,
    onJumpTab: (Int) -> Unit,
    onOpenDocScanner: (Int) -> Unit = {}
) {
    var recordMic by remember { mutableStateOf(true) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        // Hero Header
        StudioSectionCard {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        "瞬贴 PinShot 全功能工作台",
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold,
                        color = StudioPalette.TextPrimary
                    )
                    Text(
                        "截屏标注 · 照片精修 · 离线识字脱敏 · 贴图剪贴 · 全格式影音",
                        fontSize = 11.5.sp,
                        color = StudioPalette.TextMuted
                    )
                }
                Surface(
                    shape = RoundedCornerShape(8.dp),
                    color = if (entitlement.isPro) StudioPalette.ProBg else StudioPalette.BrandSoft,
                    border = BorderStroke(1.dp, if (entitlement.isPro) StudioPalette.ProBorder else StudioPalette.BrandRing),
                    modifier = Modifier.clickable { onJumpTab(4) }
                ) {
                    Text(
                        if (entitlement.isPro) "PRO 专业版" else "免费版 · 升 Pro",
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Bold,
                        color = if (entitlement.isPro) StudioPalette.ProText else StudioPalette.BrandText,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                    )
                }
            }

            if (isRecordingScreen) {
                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = Color(0x33EF4444),
                    border = BorderStroke(1.dp, StudioPalette.Danger),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Row(
                        modifier = Modifier.padding(10.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            "● 正在录制高清屏幕 · ${recordingElapsedSec}s",
                            color = StudioPalette.Danger,
                            fontWeight = FontWeight.Bold,
                            fontSize = 13.sp,
                            modifier = Modifier.weight(1f)
                        )
                        Button(
                            onClick = { onToggleScreenRecord(recordMic) },
                            colors = ButtonDefaults.buttonColors(containerColor = StudioPalette.Danger),
                            contentPadding = STUDIO_BTN_PAD
                        ) {
                            Text("停止并保存", fontSize = 12.sp)
                        }
                    }
                }
            }

            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                Button(
                    onClick = { onRequestScreenCapture(350L) },
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text("立即系统截屏", fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                }
                OutlinedButton(
                    onClick = { onPickImageForTool(StudioToolSheet.ANNOTATE) },
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text("导入图片标注", fontSize = 13.sp)
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                OutlinedButton(
                    onClick = { onJumpTab(1) },
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp),
                    contentPadding = STUDIO_BTN_PAD
                ) {
                    Text("极速看图(独立)", fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                }
                OutlinedButton(
                    onClick = { onRequestScreenCapture(3000L) },
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp),
                    contentPadding = STUDIO_BTN_PAD
                ) {
                    Text("3 秒延时截屏", fontSize = 12.sp)
                }
                OutlinedButton(
                    onClick = { onPickImageForTool(StudioToolSheet.PHOTO_EDITOR) },
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp),
                    contentPadding = STUDIO_BTN_PAD
                ) {
                    Text("照片精修调色", fontSize = 12.sp)
                }
            }
        }

        // Featured Document Scanner & Cloud Format Converter Card
        Surface(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(1.dp, StudioPalette.BrandRing),
            color = StudioPalette.Elevated
        ) {
            Column(
                modifier = Modifier.padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            "文档扫描与格式转换",
                            fontSize = 15.5.sp,
                            fontWeight = FontWeight.Bold,
                            color = StudioPalette.TextPrimary
                        )
                        Text(
                            "拍照切边增强 · 证件双面 A4 · 表格识字转 Excel · PDF/Word 互转 · 网盘文档直连",
                            fontSize = 11.sp,
                            color = StudioPalette.TextMuted
                        )
                    }
                    Surface(
                        shape = RoundedCornerShape(8.dp),
                        color = StudioPalette.BrandSoft,
                        border = BorderStroke(1.dp, StudioPalette.BrandRing)
                    ) {
                        Text(
                            "一键直达",
                            fontSize = 10.5.sp,
                            fontWeight = FontWeight.Bold,
                            color = StudioPalette.BrandText,
                            modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                        )
                    }
                }
                Button(
                    onClick = { onOpenDocScanner(0) },
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(10.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = StudioPalette.BrandPrimary)
                ) {
                    Text("拍照扫描文档 / 证件双面 / 格式转换", fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                }
                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    OutlinedButton(
                        onClick = { onOpenDocScanner(0) },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) {
                        Text("文档扫描", fontSize = 11.5.sp, maxLines = 1)
                    }
                    OutlinedButton(
                        onClick = { onOpenDocScanner(1) },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) {
                        Text("识字表格", fontSize = 11.5.sp, maxLines = 1)
                    }
                    OutlinedButton(
                        onClick = { onOpenDocScanner(2) },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) {
                        Text("PDF 转换", fontSize = 11.5.sp, maxLines = 1)
                    }
                    OutlinedButton(
                        onClick = { onOpenDocScanner(3) },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) {
                        Text("网盘文档", fontSize = 11.5.sp, maxLines = 1)
                    }
                }
            }
        }

        // Core Visual Productivity Suite
        StudioSectionCard {
            Text("桌面级全能创作工具箱", fontSize = 14.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText)
            Text(
                "手动马赛克/模糊、像素取色、离线扫码、多图 PDF、双图对比、剪贴板与提词器永久免费",
                fontSize = 11.sp,
                color = StudioPalette.TextMuted
            )
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                StudioChipButton("文档扫描 · Word/Excel") { onOpenDocScanner(0) }
                StudioChipButton("15 项标注·打码·美化") { onPickImageForTool(StudioToolSheet.ANNOTATE) }
                StudioChipButton("12 滤镜照片精修") { onPickImageForTool(StudioToolSheet.PHOTO_EDITOR) }
                StudioChipButton("离线识字·智能脱敏", proBadge = !entitlement.isPro) {
                    onPickImageForTool(StudioToolSheet.OCR_TRANSLATE)
                }
                StudioChipButton("16× 像素取色·WCAG") { onPickImageForTool(StudioToolSheet.COLOR_PICKER) }
                StudioChipButton("离线扫码 · Wi-Fi") { onPickImageForTool(StudioToolSheet.QR_SCANNER) }
                StudioChipButton("多图拼接长图") { onOpenMultiImageTool(StudioToolSheet.MULTI_STITCH) }
                StudioChipButton("滚动长图拼接", proBadge = !entitlement.isPro) {
                    onOpenMultiImageTool(StudioToolSheet.SCROLL_STITCH)
                }
                StudioChipButton("多图转 PDF") { onOpenMultiImageTool(StudioToolSheet.PDF_EXPORT) }
                StudioChipButton("图文 SOP 手册", proBadge = !entitlement.isPro) {
                    onOpenMultiImageTool(StudioToolSheet.SOP_BUILDER)
                }
                StudioChipButton("双图卷帘对比") { onOpenMultiImageTool(StudioToolSheet.SPLIT_COMPARE) }
                StudioChipButton("视频转 GIF / 抽帧", proBadge = !entitlement.isPro) { onOpenVideoToGif() }
                StudioChipButton("悬浮提词器") { onOpenTeleprompter() }
            }
        }

        // System Screen Recording Card
        StudioSectionCard {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("系统高清录屏 (MP4)", fontSize = 14.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary)
                    Text("1080p 30fps H.264 硬件直录，录完可直接抽帧做 SOP 或转 GIF", fontSize = 11.5.sp, color = StudioPalette.TextMuted)
                }
                if (!entitlement.isPro) {
                    Text("PRO", fontSize = 10.sp, fontWeight = FontWeight.Bold, color = StudioPalette.ProText)
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("同步录制麦克风语音", fontSize = 12.5.sp, color = StudioPalette.TextSecondary, modifier = Modifier.weight(1f))
                Switch(checked = recordMic, onCheckedChange = { recordMic = it })
            }
            Button(
                onClick = { onToggleScreenRecord(recordMic) },
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(10.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = if (isRecordingScreen) StudioPalette.Danger else StudioPalette.BrandPrimary
                )
            ) {
                Text(if (isRecordingScreen) "停止录屏并保存到历史" else "开始全屏高清录屏")
            }
        }

        // Quick Workspace Counters
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
            QuickStatTile("极速看图", "独立全能", Modifier.weight(1f)) { onJumpTab(1) }
            QuickStatTile("贴图剪贴", "$pinCount/$clipboardCount", Modifier.weight(1f)) { onJumpTab(2) }
            QuickStatTile("历史/中转", "${recentHistory.size}/$shelfCount", Modifier.weight(1f)) { onJumpTab(2) }
            QuickStatTile("全能影音", "全格式", Modifier.weight(1f)) { onJumpTab(3) }
        }

        // Recent Captures Strip
        if (recentHistory.isNotEmpty()) {
            StudioSectionCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("最近作品 (${recentHistory.size})", fontSize = 14.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                    TextButton(onClick = { onJumpTab(2) }) { Text("查看全部", fontSize = 12.sp) }
                }
                Row(
                    modifier = Modifier.horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    recentHistory.take(8).forEach { item ->
                        Column(
                            modifier = Modifier
                                .width(108.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(StudioPalette.Elevated)
                                .clickable { onOpenHistoryItemInEditor(item, false) }
                                .padding(6.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            AsyncFileThumbnail(
                                filePath = item.filePath,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(74.dp)
                            )
                            Text(
                                item.title,
                                fontSize = 11.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                color = StudioPalette.TextPrimary
                            )
                            Text(item.kind.label, fontSize = 10.sp, color = StudioPalette.BrandText)
                        }
                    }
                }
            }
        }

        // Color Swatches Strip
        if (swatches.isNotEmpty()) {
            StudioSectionCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("最近取色板 (${swatches.size})", fontSize = 14.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                    TextButton(onClick = { onCopyText("CSS 色板", ColorToolkit.exportSwatchesCss(swatches)) }) {
                        Text("复制 CSS", fontSize = 11.5.sp)
                    }
                    TextButton(onClick = onClearSwatches) {
                        Text("清空", fontSize = 11.5.sp, color = StudioPalette.Danger)
                    }
                }
                Row(
                    modifier = Modifier.horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    swatches.take(12).forEach { sw ->
                        Surface(
                            shape = RoundedCornerShape(9.dp),
                            color = StudioPalette.Elevated,
                            border = BorderStroke(1.dp, StudioPalette.BorderStrong),
                            modifier = Modifier.clickable { onCopyText("HEX", sw.hex) }
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp)
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(16.dp)
                                        .clip(CircleShape)
                                        .background(Color(StudioBitmapEngine.parseColorSafe(sw.hex, android.graphics.Color.BLUE)))
                                        .border(1.dp, Color.White.copy(alpha = 0.4f), CircleShape)
                                )
                                Text(sw.hex, fontSize = 11.5.sp, fontFamily = FontFamily.Monospace)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun QuickStatTile(title: String, value: String, modifier: Modifier, onClick: () -> Unit) {
    Surface(
        modifier = modifier
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClick = onClick),
        shape = RoundedCornerShape(12.dp),
        color = StudioPalette.Card,
        border = BorderStroke(1.dp, StudioPalette.BorderSubtle)
    ) {
        Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, fontSize = 11.sp, color = StudioPalette.TextMuted, maxLines = 1)
            Text(value, fontSize = 14.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText, maxLines = 1)
        }
    }
}

// =============================================================================
// Full-Screen 15-Tool Interactive Annotation, Smart PII Redact & Beautify Studio
// =============================================================================
@Composable
fun AnnotationStudioDialog(
    baseBitmap: Bitmap,
    initialAnnotations: List<AnnotationItem>,
    entitlement: EntitlementSnapshot,
    studioPrefs: StudioAppPreferences,
    cloudConfig: CloudUploadConfig,
    repository: StudioRepository,
    onSaveResult: (rendered: Bitmap, annotations: List<AnnotationItem>, kind: HistoryItemKind, title: String, uploadedUrl: String) -> Unit,
    onPinResult: (rendered: Bitmap, title: String) -> Unit,
    onOpenPhotoEditor: (Bitmap) -> Unit,
    onOpenOcr: (Bitmap) -> Unit,
    onRequirePro: (String) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    var annotations by remember { mutableStateOf(initialAnnotations) }
    var redoStack by remember { mutableStateOf<List<AnnotationItem>>(emptyList()) }
    var activeTool by remember { mutableStateOf(AnnotationToolId.RECT) }
    var activeColor by remember { mutableStateOf("#EF4444") }
    var strokeWidth by remember { mutableFloatStateOf(6f) }
    var stepCounter by remember { mutableIntStateOf((initialAnnotations.count { it.tool == AnnotationToolId.STEP_NUMBER }) + 1) }

    var beautify by remember { mutableStateOf(BeautifyConfig()) }
    var showBeautifyPanel by remember { mutableStateOf(false) }
    var pendingTextPos by remember { mutableStateOf<Vec2F?>(null) }
    var pendingTextInput by remember { mutableStateOf("") }
    var busyMessage by remember { mutableStateOf("") }

    var previewBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var draftAnnotation by remember { mutableStateOf<AnnotationItem?>(null) }
    var canvasSize by remember { mutableStateOf(IntSize(1, 1)) }

    // Re-render preview whenever annotations or beautify change
    LaunchedEffect(baseBitmap, annotations, draftAnnotation, beautify) {
        val list = if (draftAnnotation != null) annotations + draftAnnotation!! else annotations
        val rendered = withContext(Dispatchers.Default) {
            val annBmp = StudioBitmapEngine.renderAnnotations(baseBitmap, list)
            if (beautify.enabled || beautify.watermark.enabled) {
                val b = StudioBitmapEngine.renderBeautify(annBmp, beautify)
                annBmp.recycle()
                b
            } else {
                annBmp
            }
        }
        previewBitmap = rendered
    }

    fun screenToImage(offset: Offset): Vec2F {
        val cw = canvasSize.width.coerceAtLeast(1).toFloat()
        val ch = canvasSize.height.coerceAtLeast(1).toFloat()
        val imgW = baseBitmap.width.toFloat()
        val imgH = baseBitmap.height.toFloat()
        val scale = min(cw / imgW, ch / imgH)
        val drawW = imgW * scale
        val drawH = imgH * scale
        val ox = (cw - drawW) / 2f
        val oy = (ch - drawH) / 2f
        val ix = ((offset.x - ox) / scale).coerceIn(0f, imgW)
        val iy = ((offset.y - oy) / scale).coerceIn(0f, imgH)
        return Vec2F(ix, iy)
    }

    val colors = listOf("#EF4444", "#F59E0B", "#22C55E", "#3B82F6", "#A855F7", "#FFFFFF", "#0F172A")

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = StudioPalette.Canvas) {
            Column(modifier = Modifier.fillMaxSize()) {
                // Top Bar
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(StudioPalette.NavBar)
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    TextButton(onClick = onDismiss) { Text("关闭", color = StudioPalette.TextSecondary) }
                    Text("标注与美化 (${annotations.size})", fontWeight = FontWeight.Bold, fontSize = 14.sp, modifier = Modifier.weight(1f))
                    TextButton(
                        enabled = annotations.isNotEmpty(),
                        onClick = {
                            val last = annotations.lastOrNull() ?: return@TextButton
                            annotations = annotations.dropLast(1)
                            redoStack = redoStack + last
                        }
                    ) { Text("撤销", fontSize = 12.sp) }
                    TextButton(
                        enabled = redoStack.isNotEmpty(),
                        onClick = {
                            val item = redoStack.lastOrNull() ?: return@TextButton
                            redoStack = redoStack.dropLast(1)
                            annotations = annotations + item
                        }
                    ) { Text("重做", fontSize = 12.sp) }
                    Button(
                        onClick = {
                            val finalBmp = previewBitmap ?: baseBitmap
                            val title = FilenameTemplateEngine.formatExportFileName(studioPrefs.filenameTemplate, "Annotate", seq = studioPrefs.filenameSeq)
                            onSaveResult(finalBmp, annotations, HistoryItemKind.ANNOTATED, title, "")
                            onDismiss()
                        },
                        contentPadding = STUDIO_BTN_PAD
                    ) { Text("保存", fontSize = 12.sp) }
                }

                if (busyMessage.isNotEmpty()) {
                    Text(
                        busyMessage,
                        fontSize = 12.sp,
                        color = StudioPalette.BrandText,
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(StudioPalette.BrandSoft)
                            .padding(horizontal = 12.dp, vertical = 6.dp)
                    )
                }

                // Interactive Canvas Stage
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .background(StudioPalette.Stage)
                        .onSizeChanged { canvasSize = it }
                        .pointerInput(activeTool, activeColor, strokeWidth, stepCounter) {
                            detectTapGestures { pos ->
                                val pt = screenToImage(pos)
                                when (activeTool) {
                                    AnnotationToolId.STEP_NUMBER -> {
                                        if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.ADVANCED_ANNOTATION, entitlement)) {
                                            onRequirePro("步骤序号标注为 Pro 专业版功能")
                                        } else {
                                            val item = AnnotationItem(
                                                id = "ann_${System.nanoTime()}",
                                                tool = AnnotationToolId.STEP_NUMBER,
                                                colorHex = activeColor,
                                                strokeWidth = strokeWidth,
                                                startX = pt.x,
                                                startY = pt.y,
                                                stepNumber = stepCounter++
                                            )
                                            annotations = annotations + item
                                            redoStack = emptyList()
                                        }
                                    }
                                    AnnotationToolId.TEXT -> {
                                        pendingTextPos = pt
                                        pendingTextInput = ""
                                    }
                                    else -> {}
                                }
                            }
                        }
                        .pointerInput(activeTool, activeColor, strokeWidth) {
                            detectDragGestures(
                                onDragStart = { start ->
                                    if (activeTool == AnnotationToolId.SELECT || activeTool == AnnotationToolId.STEP_NUMBER || activeTool == AnnotationToolId.TEXT) {
                                        return@detectDragGestures
                                    }
                                    if (activeTool.isPro && !WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.ADVANCED_ANNOTATION, entitlement)) {
                                        onRequirePro("${activeTool.label}为 Pro 专业版功能")
                                        return@detectDragGestures
                                    }
                                    val pt = screenToImage(start)
                                    draftAnnotation = AnnotationItem(
                                        id = "ann_${System.nanoTime()}",
                                        tool = activeTool,
                                        colorHex = activeColor,
                                        strokeWidth = strokeWidth,
                                        startX = pt.x,
                                        startY = pt.y,
                                        endX = pt.x,
                                        endY = pt.y,
                                        points = listOf(pt)
                                    )
                                },
                                onDrag = { change, _ ->
                                    val cur = draftAnnotation ?: return@detectDragGestures
                                    val pt = screenToImage(change.position)
                                    draftAnnotation = if (cur.tool == AnnotationToolId.PEN || cur.tool == AnnotationToolId.HIGHLIGHT) {
                                        cur.copy(endX = pt.x, endY = pt.y, points = cur.points + pt)
                                    } else {
                                        cur.copy(endX = pt.x, endY = pt.y)
                                    }
                                },
                                onDragEnd = {
                                    draftAnnotation?.let { finished ->
                                        annotations = annotations + finished
                                        redoStack = emptyList()
                                    }
                                    draftAnnotation = null
                                },
                                onDragCancel = { draftAnnotation = null }
                            )
                        },
                    contentAlignment = Alignment.Center
                ) {
                    val bmp = previewBitmap ?: baseBitmap
                    Image(
                        bitmap = bmp.asImageBitmap(),
                        contentDescription = "标注画布",
                        modifier = Modifier.fillMaxSize(),
                        contentScale = ContentScale.Fit
                    )
                }

                // Optional Beautify & Watermark Panel
                if (showBeautifyPanel) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(StudioPalette.Card)
                            .padding(10.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text("美化背景与水印", fontWeight = FontWeight.Bold, fontSize = 13.sp, modifier = Modifier.weight(1f))
                            Switch(
                                checked = beautify.enabled,
                                onCheckedChange = { enabled ->
                                    if (enabled && !WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.ADVANCED_ANNOTATION, entitlement)) {
                                        onRequirePro("截图美化与自定义水印为 Pro 专业版功能")
                                    } else {
                                        beautify = beautify.copy(enabled = enabled)
                                    }
                                }
                            )
                        }
                        Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            DEFAULT_BEAUTIFY_PRESETS.forEach { preset ->
                                StudioChipButton(
                                    label = preset.name,
                                    selected = beautify.presetId == preset.id && !beautify.autoEdgeGradient
                                ) {
                                    beautify = beautify.copy(
                                        enabled = true,
                                        presetId = preset.id,
                                        gradientStart = preset.gradientStart,
                                        gradientEnd = preset.gradientEnd,
                                        angleDeg = preset.angleDeg,
                                        autoEdgeGradient = false
                                    )
                                }
                            }
                            StudioChipButton("自动边缘取色", selected = beautify.autoEdgeGradient) {
                                beautify = beautify.copy(enabled = true, autoEdgeGradient = !beautify.autoEdgeGradient)
                            }
                            StudioChipButton("窗口圆点栏", selected = beautify.showWindowChrome) {
                                beautify = beautify.copy(enabled = true, showWindowChrome = !beautify.showWindowChrome)
                            }
                        }
                        Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            BeautifyAspectRatio.entries.forEach { ar ->
                                StudioChipButton(ar.label, selected = beautify.aspectRatio == ar) {
                                    beautify = beautify.copy(aspectRatio = ar)
                                }
                            }
                        }
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            OutlinedTextField(
                                value = beautify.watermark.text,
                                onValueChange = { txt ->
                                    beautify = beautify.copy(
                                        watermark = beautify.watermark.copy(text = txt, enabled = txt.isNotBlank())
                                    )
                                },
                                label = { Text("自定义文字水印（平铺防盗图）", fontSize = 11.sp) },
                                modifier = Modifier.weight(1f),
                                singleLine = true
                            )
                            StudioChipButton("带时间戳", selected = beautify.watermark.includeTimestamp) {
                                beautify = beautify.copy(
                                    watermark = beautify.watermark.copy(
                                        includeTimestamp = !beautify.watermark.includeTimestamp,
                                        enabled = true
                                    )
                                )
                            }
                        }
                    }
                }

                // Tool Palette & Smart Actions Bar
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(StudioPalette.NavBar)
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    // 15 Tools Row
                    Row(
                        modifier = Modifier.horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        AnnotationToolId.entries.filter { it != AnnotationToolId.SELECT }.forEach { tool ->
                            StudioChipButton(
                                label = tool.label,
                                selected = activeTool == tool,
                                proBadge = tool.isPro && !entitlement.isPro
                            ) {
                                activeTool = tool
                            }
                        }
                    }

                    // Colors + Stroke Width
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        colors.forEach { hex ->
                            Box(
                                modifier = Modifier
                                    .size(22.dp)
                                    .clip(CircleShape)
                                    .background(Color(StudioBitmapEngine.parseColorSafe(hex)))
                                    .border(
                                        width = if (activeColor == hex) 2.5.dp else 1.dp,
                                        color = if (activeColor == hex) Color.White else StudioPalette.BorderStrong,
                                        shape = CircleShape
                                    )
                                    .clickable { activeColor = hex }
                            )
                        }
                        Spacer(Modifier.width(4.dp))
                        Text("${strokeWidth.roundToInt()}px", fontSize = 11.sp, color = StudioPalette.TextMuted)
                        Slider(
                            value = strokeWidth,
                            onValueChange = { strokeWidth = it },
                            valueRange = 2f..24f,
                            modifier = Modifier.weight(1f)
                        )
                    }

                    // Action Buttons
                    Row(
                        modifier = Modifier.horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        StudioChipButton("一键智能脱敏", proBadge = !entitlement.isPro) {
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.OFFLINE_OCR, entitlement)) {
                                onRequirePro("离线智能脱敏为 Pro 专业版功能（手动马赛克与模糊永久免费）")
                            } else {
                                scope.launch {
                                    busyMessage = "正在离线识别手机号 / 身份证 / 银行卡 / 邮箱 / 密钥…"
                                    StudioBitmapEngine.recognizeOcrOffline(baseBitmap).onSuccess { ocr ->
                                        val hits = PiiRedactionEngine.detectPiiInOcrBlocks(ocr.blocks, baseBitmap.width, baseBitmap.height)
                                        if (hits.isEmpty()) {
                                            onNotify("离线扫描完成：未检测到需要打码的敏感信息")
                                        } else {
                                            val redactions = hits.map { hit ->
                                                AnnotationItem(
                                                    id = "pii_${System.nanoTime()}",
                                                    tool = AnnotationToolId.MOSAIC,
                                                    startX = hit.rect.x.toFloat(),
                                                    startY = hit.rect.y.toFloat(),
                                                    endX = (hit.rect.x + hit.rect.width).toFloat(),
                                                    endY = (hit.rect.y + hit.rect.height).toFloat(),
                                                    mosaicBlockSize = 14
                                                )
                                            }
                                            annotations = annotations + redactions
                                            onNotify("离线智能脱敏已自动为 ${hits.size} 处敏感信息添加马赛克")
                                        }
                                    }.onFailure { err ->
                                        onNotify("离线扫描失败：${err.message}")
                                    }
                                    busyMessage = ""
                                }
                            }
                        }
                        StudioChipButton("美化·水印", selected = showBeautifyPanel, proBadge = !entitlement.isPro) {
                            showBeautifyPanel = !showBeautifyPanel
                        }
                        StudioChipButton("离线识字") { onOpenOcr(previewBitmap ?: baseBitmap) }
                        StudioChipButton("照片精修") { onOpenPhotoEditor(previewBitmap ?: baseBitmap) }
                        StudioChipButton("贴图置顶") {
                            onPinResult(previewBitmap ?: baseBitmap, "标注贴图")
                        }
                        StudioChipButton("存相册") {
                            scope.launch {
                                val bmp = previewBitmap ?: baseBitmap
                                val bytes = withContext(Dispatchers.Default) {
                                    StudioBitmapEngine.encodeBitmapBytes(bmp, studioPrefs.exportFormat, studioPrefs.jpegQuality)
                                }
                                val fname = "${FilenameTemplateEngine.formatExportFileName(studioPrefs.filenameTemplate, "Annotate", seq = studioPrefs.filenameSeq)}.${studioPrefs.exportFormat.ext}"
                                StudioBitmapEngine.saveImageToGallery(context, bytes, fname, studioPrefs.exportFormat.mime)
                                    .onSuccess { onNotify("已保存到系统相册 Pictures/PinShot/$fname") }
                                    .onFailure { onNotify("保存相册失败：${it.message}") }
                            }
                        }
                        StudioChipButton("上传图床", proBadge = !entitlement.isPro) {
                            if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.CLOUD_UPLOAD, entitlement)) {
                                onRequirePro("个人图床上传为 Pro 专业版功能")
                            } else {
                                scope.launch {
                                    busyMessage = "正在上传到个人图床…"
                                    val bmp = previewBitmap ?: baseBitmap
                                    val bytes = withContext(Dispatchers.Default) {
                                        StudioBitmapEngine.encodeBitmapBytes(bmp, studioPrefs.exportFormat, studioPrefs.jpegQuality)
                                    }
                                    val fname = "${FilenameTemplateEngine.formatExportFileName(studioPrefs.filenameTemplate, "Upload", seq = studioPrefs.filenameSeq)}.${studioPrefs.exportFormat.ext}"
                                    CloudUploadAndTranslateClient.uploadImageBytes(cloudConfig, bytes, fname, studioPrefs.exportFormat.mime)
                                        .onSuccess { res ->
                                            onSaveResult(bmp, annotations, HistoryItemKind.ANNOTATED, fname, res.url)
                                            onNotify("已上传到 ${res.providerLabel}，链接已复制：${res.formattedLink}")
                                        }
                                        .onFailure { err -> onNotify("图床上传失败：${err.message}") }
                                    busyMessage = ""
                                }
                            }
                        }
                        StudioChipButton("分享") {
                            scope.launch {
                                val bmp = previewBitmap ?: baseBitmap
                                val f = withContext(Dispatchers.IO) {
                                    repository.writeBitmapFile(bmp, "share", studioPrefs.exportFormat, studioPrefs.jpegQuality)
                                }
                                StudioBitmapEngine.shareFile(context, f, studioPrefs.exportFormat.mime)
                            }
                        }
                    }
                }
            }
        }
    }

    if (pendingTextPos != null) {
        AlertDialog(
            onDismissRequest = { pendingTextPos = null },
            title = { Text("添加文字标注") },
            text = {
                OutlinedTextField(
                    value = pendingTextInput,
                    onValueChange = { pendingTextInput = it },
                    label = { Text("输入标注文字") },
                    modifier = Modifier.fillMaxWidth()
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    val pos = pendingTextPos
                    if (pos != null && pendingTextInput.isNotBlank()) {
                        annotations = annotations + AnnotationItem(
                            id = "txt_${System.nanoTime()}",
                            tool = AnnotationToolId.TEXT,
                            colorHex = activeColor,
                            startX = pos.x,
                            startY = pos.y,
                            text = pendingTextInput,
                            fontSize = max(22f, strokeWidth * 4.5f),
                            backgroundColorHex = "#CC0F172A"
                        )
                        redoStack = emptyList()
                    }
                    pendingTextPos = null
                }) { Text("添加") }
            },
            dismissButton = {
                TextButton(onClick = { pendingTextPos = null }) { Text("取消") }
            }
        )
    }
}

// =============================================================================
// Non-Destructive Photo Editor (12 Filters + 11 Sliders + 9 Crops + Rotate/Flip)
// =============================================================================
@Composable
fun PhotoEditorStudioDialog(
    sourceBitmap: Bitmap,
    studioPrefs: StudioAppPreferences,
    onSavePhoto: (Bitmap, ExportImageFormat, Int) -> Unit,
    onDismiss: () -> Unit
) {
    var activeFilterId by remember { mutableStateOf("none") }
    var adj by remember { mutableStateOf(PhotoAdjustments()) }
    var rotateDeg by remember { mutableIntStateOf(0) }
    var flipH by remember { mutableStateOf(false) }
    var flipV by remember { mutableStateOf(false) }
    var cropPreset by remember { mutableStateOf(CropAspectPreset.FREE) }
    var cropRect by remember { mutableStateOf(NormalizedCropRect()) }
    var exportFmt by remember { mutableStateOf(studioPrefs.exportFormat) }
    var previewBmp by remember { mutableStateOf<Bitmap?>(null) }

    val smallPreviewBase = remember(sourceBitmap) {
        if (max(sourceBitmap.width, sourceBitmap.height) > 1080) {
            val s = 1080f / max(sourceBitmap.width, sourceBitmap.height)
            Bitmap.createScaledBitmap(sourceBitmap, max(1, (sourceBitmap.width * s).roundToInt()), max(1, (sourceBitmap.height * s).roundToInt()), true)
        } else {
            sourceBitmap
        }
    }

    LaunchedEffect(smallPreviewBase, adj, rotateDeg, flipH, flipV, cropRect) {
        previewBmp = withContext(Dispatchers.Default) {
            val geo = StudioBitmapEngine.cropRotateFlip(smallPreviewBase, cropRect, rotateDeg, flipH, flipV)
            val toned = StudioBitmapEngine.applyPhotoAdjustments(geo, adj)
            if (geo !== smallPreviewBase && geo !== toned) geo.recycle()
            toned
        }
    }

    fun applyCropPreset(p: CropAspectPreset) {
        cropPreset = p
        val r = p.ratio
        if (r == null || r <= 0f) {
            cropRect = NormalizedCropRect(0f, 0f, 1f, 1f)
            return
        }
        val imgRatio = sourceBitmap.width.toFloat() / sourceBitmap.height.toFloat()
        cropRect = if (imgRatio > r) {
            val w = (r / imgRatio).coerceIn(0.1f, 1f)
            NormalizedCropRect((1f - w) / 2f, 0f, w, 1f)
        } else {
            val h = (imgRatio / r).coerceIn(0.1f, 1f)
            NormalizedCropRect(0f, (1f - h) / 2f, 1f, h)
        }
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = StudioPalette.Canvas) {
            Column(modifier = Modifier.fillMaxSize()) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(StudioPalette.NavBar)
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    TextButton(onClick = onDismiss) { Text("取消", color = StudioPalette.TextSecondary) }
                    Text("照片精修工作台", fontWeight = FontWeight.Bold, fontSize = 14.5.sp, modifier = Modifier.weight(1f))
                    TextButton(onClick = {
                        activeFilterId = "none"
                        adj = PhotoAdjustments()
                        rotateDeg = 0; flipH = false; flipV = false
                        cropRect = NormalizedCropRect()
                        cropPreset = CropAspectPreset.FREE
                    }) { Text("重置", fontSize = 12.sp) }
                    Button(
                        onClick = {
                            val geo = StudioBitmapEngine.cropRotateFlip(sourceBitmap, cropRect, rotateDeg, flipH, flipV)
                            val finalBmp = StudioBitmapEngine.applyPhotoAdjustments(geo, adj)
                            if (geo !== sourceBitmap && geo !== finalBmp) geo.recycle()
                            onSavePhoto(finalBmp, exportFmt, studioPrefs.jpegQuality)
                            onDismiss()
                        },
                        contentPadding = STUDIO_BTN_PAD
                    ) { Text("导出保存", fontSize = 12.sp) }
                }

                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(270.dp)
                        .background(StudioPalette.Stage),
                    contentAlignment = Alignment.Center
                ) {
                    Image(
                        bitmap = (previewBmp ?: sourceBitmap).asImageBitmap(),
                        contentDescription = "照片精修预览",
                        modifier = Modifier.fillMaxSize(),
                        contentScale = ContentScale.Fit
                    )
                }

                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .verticalScroll(rememberScrollState())
                        .padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Text("12 款影调滤镜预设", fontSize = 13.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText)
                    Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        PHOTO_FILTER_PRESETS.forEach { fp ->
                            StudioChipButton(fp.name, selected = activeFilterId == fp.id) {
                                activeFilterId = fp.id
                                adj = fp.adjustments
                            }
                        }
                    }

                    Text("裁剪比例与旋转翻转", fontSize = 13.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText)
                    Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        CropAspectPreset.entries.forEach { cp ->
                            StudioChipButton(cp.label, selected = cropPreset == cp) { applyCropPreset(cp) }
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        StudioChipButton("旋转 90° ($rotateDeg°)") { rotateDeg = (rotateDeg + 90) % 360 }
                        StudioChipButton("水平翻转", selected = flipH) { flipH = !flipH }
                        StudioChipButton("垂直翻转", selected = flipV) { flipV = !flipV }
                    }

                    Text("专业光影与色彩微调", fontSize = 13.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText)
                    PhotoSliderRow("曝光", adj.exposure, -100f..100f) { adj = adj.copy(exposure = it) }
                    PhotoSliderRow("亮度", adj.brightness, -100f..100f) { adj = adj.copy(brightness = it) }
                    PhotoSliderRow("对比度", adj.contrast, -100f..100f) { adj = adj.copy(contrast = it) }
                    PhotoSliderRow("饱和度", adj.saturation, -100f..100f) { adj = adj.copy(saturation = it) }
                    PhotoSliderRow("色温", adj.temperature, -100f..100f) { adj = adj.copy(temperature = it) }
                    PhotoSliderRow("色调", adj.tint, -100f..100f) { adj = adj.copy(tint = it) }
                    PhotoSliderRow("高光", adj.highlights, -100f..100f) { adj = adj.copy(highlights = it) }
                    PhotoSliderRow("阴影", adj.shadows, -100f..100f) { adj = adj.copy(shadows = it) }
                    PhotoSliderRow("暗角", adj.vignette, 0f..100f) { adj = adj.copy(vignette = it) }
                    PhotoSliderRow("柔焦模糊", adj.blur, 0f..20f) { adj = adj.copy(blur = it) }

                    Text("导出格式", fontSize = 13.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        ExportImageFormat.entries.forEach { fmt ->
                            StudioChipButton(fmt.label, selected = exportFmt == fmt) { exportFmt = fmt }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PhotoSliderRow(label: String, value: Float, range: ClosedFloatingPointRange<Float>, onChange: (Float) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
        Text(label, fontSize = 12.sp, color = StudioPalette.TextSecondary, modifier = Modifier.width(64.dp))
        Slider(value = value, onValueChange = onChange, valueRange = range, modifier = Modifier.weight(1f))
        Text("${value.roundToInt()}", fontSize = 11.5.sp, fontFamily = FontFamily.Monospace, modifier = Modifier.width(36.dp))
    }
}

// =============================================================================
// Offline OCR, Smart PII Redaction, Table/Code Formatter & AI Translation Dialog
// =============================================================================
@Composable
fun OcrAndTranslateStudioDialog(
    bitmap: Bitmap,
    translateEndpoint: String,
    translateApiKey: String,
    translateModel: String,
    onCopyText: (String, String) -> Unit,
    onOpenAnnotatedWithRedactions: (Bitmap, List<AnnotationItem>) -> Unit,
    onSaveOcrToClipboard: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val scope = rememberCoroutineScope()
    var loading by remember { mutableStateOf(true) }
    var ocrResult by remember { mutableStateOf<OcrResultData?>(null) }
    var displayText by remember { mutableStateOf("") }
    var translatedText by remember { mutableStateOf("") }
    var translating by remember { mutableStateOf(false) }
    var formatMode by remember { mutableStateOf("raw") }
    var errorMsg by remember { mutableStateOf("") }

    LaunchedEffect(bitmap) {
        loading = true
        StudioBitmapEngine.recognizeOcrOffline(bitmap)
            .onSuccess { res ->
                ocrResult = res
                displayText = res.fullText
            }
            .onFailure { err -> errorMsg = err.message ?: "离线识字失败" }
        loading = false
    }

    val piiHits = remember(ocrResult) {
        ocrResult?.let { PiiRedactionEngine.detectPiiInOcrBlocks(it.blocks, it.sourceWidth, it.sourceHeight) } ?: emptyList()
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = StudioPalette.Canvas) {
            Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("端侧离线识字与结构化工具", fontSize = 16.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                    TextButton(onClick = onDismiss) { Text("关闭") }
                }
                if (loading) {
                    Text("正在本地离线识别图中中英文文字…", color = StudioPalette.BrandText, fontSize = 13.sp)
                } else if (errorMsg.isNotEmpty()) {
                    Text(errorMsg, color = StudioPalette.Danger, fontSize = 13.sp)
                } else {
                    val res = ocrResult
                    if (res != null) {
                        Text("${res.engineName} · 识别 ${res.blocks.size} 行 · 耗时 ${res.elapsedMs}ms · 检出敏感信息 ${piiHits.size} 处", fontSize = 11.5.sp, color = StudioPalette.TextMuted)
                        Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            StudioChipButton("原文", selected = formatMode == "raw") {
                                formatMode = "raw"; displayText = res.fullText
                            }
                            StudioChipButton("智能去换行", selected = formatMode == "unwrap") {
                                formatMode = "unwrap"; displayText = OcrPostFormatter.smartRemoveNewlines(res.fullText)
                            }
                            StudioChipButton("代码缩进", selected = formatMode == "code") {
                                formatMode = "code"; displayText = OcrPostFormatter.formatOcrAsCode(res.blocks)
                            }
                            StudioChipButton("Excel 表格 (TSV)", selected = formatMode == "tsv") {
                                formatMode = "tsv"; displayText = OcrPostFormatter.formatOcrAsTable(res.blocks).tsv
                            }
                            StudioChipButton("Markdown 表格", selected = formatMode == "md") {
                                formatMode = "md"; displayText = OcrPostFormatter.formatOcrAsTable(res.blocks).markdown
                            }
                        }

                        if (piiHits.isNotEmpty()) {
                            Surface(
                                shape = RoundedCornerShape(10.dp),
                                color = StudioPalette.ProBg,
                                border = BorderStroke(1.dp, StudioPalette.ProBorder),
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                Row(modifier = Modifier.padding(10.dp), verticalAlignment = Alignment.CenterVertically) {
                                    Text("检测到 ${piiHits.size} 处敏感信息（${piiHits.map { it.category.label }.distinct().joinToString("、")}）", fontSize = 12.sp, color = StudioPalette.ProText, modifier = Modifier.weight(1f))
                                    Button(
                                        onClick = {
                                            val redactions = piiHits.map { h ->
                                                AnnotationItem(
                                                    id = "pii_${System.nanoTime()}",
                                                    tool = AnnotationToolId.MOSAIC,
                                                    startX = h.rect.x.toFloat(),
                                                    startY = h.rect.y.toFloat(),
                                                    endX = (h.rect.x + h.rect.width).toFloat(),
                                                    endY = (h.rect.y + h.rect.height).toFloat(),
                                                    mosaicBlockSize = 14
                                                )
                                            }
                                            onOpenAnnotatedWithRedactions(bitmap, redactions)
                                            onDismiss()
                                        },
                                        contentPadding = STUDIO_BTN_PAD
                                    ) { Text("一键脱敏打码", fontSize = 11.5.sp) }
                                }
                            }
                        }

                        OutlinedTextField(
                            value = displayText,
                            onValueChange = { displayText = it },
                            modifier = Modifier.fillMaxWidth().weight(1f),
                            label = { Text("识别文本（可直接编辑）") }
                        )

                        if (translatedText.isNotEmpty()) {
                            OutlinedTextField(
                                value = translatedText,
                                onValueChange = { translatedText = it },
                                modifier = Modifier.fillMaxWidth().heightIn(min = 90.dp, max = 180.dp),
                                label = { Text("译文结果") }
                            )
                        }

                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                            Button(
                                onClick = {
                                    onCopyText("OCR 文本", displayText)
                                    onSaveOcrToClipboard(displayText)
                                },
                                modifier = Modifier.weight(1f)
                            ) { Text("复制文本") }
                            OutlinedButton(
                                enabled = !translating && displayText.isNotBlank(),
                                onClick = {
                                    scope.launch {
                                        translating = true
                                        CloudUploadAndTranslateClient.translateOcrText(
                                            translateEndpoint, translateApiKey, translateModel, displayText
                                        ).onSuccess { translatedText = it }
                                            .onFailure { translatedText = "翻译提示：${it.message}" }
                                        translating = false
                                    }
                                },
                                modifier = Modifier.weight(1f)
                            ) { Text(if (translating) "翻译中…" else "AI 翻译文本") }
                        }
                    }
                }
            }
        }
    }
}

// =============================================================================
// Interactive 16x Color Picker + WCAG 2.1 + Tailwind + 9-Step Scale Dialog
// =============================================================================
@Composable
fun ColorPickerStudioDialog(
    bitmap: Bitmap,
    onSaveSwatch: (ColorSwatchItem) -> Unit,
    onCopyText: (String, String) -> Unit,
    onDismiss: () -> Unit
) {
    var normX by remember { mutableFloatStateOf(0.5f) }
    var normY by remember { mutableFloatStateOf(0.5f) }
    var boxSize by remember { mutableStateOf(IntSize(1, 1)) }
    val info = remember(bitmap, normX, normY) { StudioBitmapEngine.samplePixelColor(bitmap, normX, normY) }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = StudioPalette.Canvas) {
            Column(modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("16× 像素取色与 WCAG 对比度分析（免费）", fontSize = 15.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                    TextButton(onClick = onDismiss) { Text("关闭") }
                }
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(260.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(StudioPalette.Stage)
                        .onSizeChanged { boxSize = it }
                        .pointerInput(Unit) {
                            detectTapGestures { off ->
                                normX = (off.x / boxSize.width.coerceAtLeast(1)).coerceIn(0f, 1f)
                                normY = (off.y / boxSize.height.coerceAtLeast(1)).coerceIn(0f, 1f)
                            }
                        }
                        .pointerInput(Unit) {
                            detectDragGestures { change, _ ->
                                normX = (change.position.x / boxSize.width.coerceAtLeast(1)).coerceIn(0f, 1f)
                                normY = (change.position.y / boxSize.height.coerceAtLeast(1)).coerceIn(0f, 1f)
                            }
                        }
                ) {
                    Image(bitmap = bitmap.asImageBitmap(), contentDescription = "取色画布", modifier = Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
                    Canvas(modifier = Modifier.fillMaxSize()) {
                        val cx = normX * size.width
                        val cy = normY * size.height
                        drawCircle(Color.White, radius = 16f, center = Offset(cx, cy), style = androidx.compose.ui.graphics.drawscope.Stroke(3f))
                        drawCircle(Color(info.r, info.g, info.b), radius = 11f, center = Offset(cx, cy))
                    }
                }

                StudioSectionCard {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Box(
                            modifier = Modifier
                                .size(54.dp)
                                .clip(RoundedCornerShape(12.dp))
                                .background(Color(info.r, info.g, info.b))
                                .border(1.5.dp, Color.White.copy(alpha = 0.4f), RoundedCornerShape(12.dp))
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Text(info.hex, fontSize = 18.sp, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace)
                            Text("${info.rgb} · ${info.hsl}", fontSize = 11.5.sp, color = StudioPalette.TextMuted)
                            Text("Tailwind: ${info.tailwind.className} · 白字 ${info.wcag.onWhite}:1 (${info.wcag.whiteLevel}) · 黑字 ${info.wcag.onBlack}:1 (${info.wcag.blackLevel})", fontSize = 11.sp, color = StudioPalette.BrandText)
                        }
                    }
                    Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        val sw = ColorToolkit.makeSwatch(info.r, info.g, info.b)
                        ColorCopyFormat.entries.forEach { fmt ->
                            val value = ColorToolkit.formatColorValue(sw, fmt)
                            StudioChipButton("复制 ${fmt.label}") { onCopyText(fmt.label, value) }
                        }
                        Button(onClick = { onSaveSwatch(sw) }, contentPadding = STUDIO_BTN_PAD) {
                            Text("加入色板", fontSize = 12.sp)
                        }
                    }
                    Text("9 阶明暗配色阶", fontSize = 12.sp, color = StudioPalette.TextMuted)
                    Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        info.scale.forEach { st ->
                            Column(
                                horizontalAlignment = Alignment.CenterHorizontally,
                                modifier = Modifier.clickable { onCopyText("色阶 ${st.label}", st.hex) }
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(34.dp)
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(Color(StudioBitmapEngine.parseColorSafe(st.hex)))
                                )
                                Text(st.label, fontSize = 10.sp, color = StudioPalette.TextMuted)
                            }
                        }
                    }
                }
            }
        }
    }
}

// =============================================================================
// Offline ZXing QR & Barcode Scanner Dialog (100% Free)
// =============================================================================
@Composable
fun QrScannerStudioDialog(
    bitmap: Bitmap,
    onCopyText: (String, String) -> Unit,
    onOpenUrl: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val results = remember(bitmap) { StudioBitmapEngine.scanQrFromBitmap(bitmap) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("离线二维码 / 条码识别（免费）") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (results.isEmpty()) {
                    Text("未在所选图片中检测到二维码或条形码，请裁切清晰区域后重试。", fontSize = 13.sp, color = StudioPalette.TextMuted)
                } else {
                    results.forEach { item: QrDecodedItem ->
                        Text("${item.scanTypeLabel} · ${item.displayTitle}", fontWeight = FontWeight.Bold, color = StudioPalette.BrandText, fontSize = 13.sp)
                        if (item.kind == QrPayloadKind.WIFI) {
                            Text("Wi-Fi 名称：${item.wifiSsid}", fontSize = 13.sp)
                            Text("Wi-Fi 密码：${item.wifiPassword.ifBlank { "(无密码)" }}", fontSize = 13.sp)
                        } else {
                            Text(item.rawValue, fontSize = 12.5.sp)
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(onClick = { onCopyText("扫码结果", if (item.kind == QrPayloadKind.WIFI && item.wifiPassword.isNotBlank()) item.wifiPassword else item.rawValue) }) {
                                Text(if (item.kind == QrPayloadKind.WIFI) "复制密码" else "复制内容", fontSize = 12.sp)
                            }
                            if (item.safeHttpUrl.isNotBlank()) {
                                OutlinedButton(onClick = { onOpenUrl(item.safeHttpUrl) }) {
                                    Text("打开网页", fontSize = 12.sp)
                                }
                            }
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("完成") } }
    )
}

// =============================================================================
// Multi-Stitch / Scroll-Stitch / PDF 1.4 / SOP Guide / Split Compare / Video-to-GIF / Teleprompter
// =============================================================================
@Composable
fun MultiToolStudioDialog(
    sheet: StudioToolSheet,
    selectedFiles: List<File>,
    selectedVideoUri: Uri?,
    studioPrefs: StudioAppPreferences,
    repository: StudioRepository,
    onSaveHistoryRecord: (HistoryRecordItem) -> Unit,
    onCopyText: (String, String) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }

    // Stitch & PDF states
    var stitchDir by remember { mutableStateOf("vertical") }
    var stitchGap by remember { mutableIntStateOf(12) }
    var pdfMode by remember { mutableStateOf(PdfPageSizeMode.FIT_IMAGE) }

    // SOP Guide states
    var sopTitle by remember { mutableStateOf("瞬贴操作指南手册") }
    var sopSubtitle by remember { mutableStateOf("由瞬贴 PinShot 自动汇编") }
    var sopNotes by remember(selectedFiles) { mutableStateOf(List(selectedFiles.size) { "" }) }

    // Split Compare state
    var curtainRatio by remember { mutableFloatStateOf(0.5f) }

    // Video-to-GIF states
    var gifStartSec by remember { mutableFloatStateOf(0f) }
    var gifDurSec by remember { mutableFloatStateOf(4f) }
    var gifFps by remember { mutableIntStateOf(8) }

    // Teleprompter states
    var prompterText by remember { mutableStateOf("欢迎使用瞬贴 PinShot 悬浮提词器！\n\n支持平滑自动滚屏、字号调节、镜像显示与一键暂停，录屏讲解不卡壳。") }
    var prompterRunning by remember { mutableStateOf(false) }
    var prompterFontSp by remember { mutableIntStateOf(studioPrefs.teleprompterFontSp) }
    var prompterSpeed by remember { mutableFloatStateOf(studioPrefs.teleprompterSpeed) }
    var prompterMirror by remember { mutableStateOf(studioPrefs.teleprompterMirror) }
    val prompterScroll = rememberScrollState()

    LaunchedEffect(sheet, prompterRunning, prompterSpeed) {
        if (sheet == StudioToolSheet.TELEPROMPTER && prompterRunning) {
            while (prompterRunning && prompterScroll.value < prompterScroll.maxValue) {
                prompterScroll.scrollTo((prompterScroll.value + (prompterSpeed / 25f).roundToInt().coerceAtLeast(1)).coerceAtMost(prompterScroll.maxValue))
                delay(32)
            }
            prompterRunning = false
        }
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = StudioPalette.Canvas) {
            Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val heading = when (sheet) {
                        StudioToolSheet.MULTI_STITCH -> "多图拼接长图 (${selectedFiles.size} 张)"
                        StudioToolSheet.SCROLL_STITCH -> "滚动长图智能拼接 (${selectedFiles.size} 帧)"
                        StudioToolSheet.PDF_EXPORT -> "多图导出 PDF 1.4 (${selectedFiles.size} 页)"
                        StudioToolSheet.SOP_BUILDER -> "图文 SOP 操作手册 (${selectedFiles.size} 步)"
                        StudioToolSheet.SPLIT_COMPARE -> "双图分屏卷帘对比"
                        StudioToolSheet.VIDEO_TO_GIF -> "视频转循环 GIF89a & 抽帧"
                        StudioToolSheet.TELEPROMPTER -> "全屏自动滚屏提词器（免费）"
                        else -> "PinShot 创作工具"
                    }
                    Text(heading, fontSize = 15.5.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                    TextButton(onClick = onDismiss) { Text("关闭") }
                }

                when (sheet) {
                    StudioToolSheet.MULTI_STITCH, StudioToolSheet.SCROLL_STITCH -> {
                        if (sheet == StudioToolSheet.MULTI_STITCH) {
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                StudioChipButton("纵向长图", selected = stitchDir == "vertical") { stitchDir = "vertical" }
                                StudioChipButton("横向拼接", selected = stitchDir == "horizontal") { stitchDir = "horizontal" }
                                StudioChipButton("双列网格", selected = stitchDir == "grid2") { stitchDir = "grid2" }
                            }
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text("间距 ${stitchGap}px", fontSize = 12.sp, modifier = Modifier.width(72.dp))
                                Slider(value = stitchGap.toFloat(), onValueChange = { stitchGap = it.roundToInt() }, valueRange = 0f..48f, modifier = Modifier.weight(1f))
                            }
                        } else {
                            Text("使用重叠区域自动对齐算法（NCC+SAD），自动去除固定顶栏与底栏并无缝拼接。", fontSize = 12.sp, color = StudioPalette.TextMuted)
                        }
                        Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            selectedFiles.forEach { f ->
                                AsyncFileThumbnail(f.absolutePath, modifier = Modifier.size(92.dp, 128.dp))
                            }
                        }
                        Spacer(Modifier.weight(1f))
                        Button(
                            enabled = !busy && selectedFiles.isNotEmpty(),
                            modifier = Modifier.fillMaxWidth(),
                            onClick = {
                                scope.launch {
                                    busy = true
                                    val res = withContext(Dispatchers.Default) {
                                        val bmps = selectedFiles.mapNotNull { StudioBitmapEngine.loadBitmapFromFile(it.absolutePath, 1600) }
                                        val outBmp = if (sheet == StudioToolSheet.SCROLL_STITCH) {
                                            StudioBitmapEngine.stitchScrollBitmaps(bmps).getOrNull()
                                        } else {
                                            StudioBitmapEngine.stitchBitmaps(bmps, stitchDir, stitchGap)
                                        }
                                        bmps.forEach { it.recycle() }
                                        outBmp
                                    }
                                    if (res != null) {
                                        val savedFile = withContext(Dispatchers.IO) {
                                            repository.writeBitmapFile(res, "stitch", studioPrefs.exportFormat, studioPrefs.jpegQuality)
                                        }
                                        val bytes = withContext(Dispatchers.Default) {
                                            StudioBitmapEngine.encodeBitmapBytes(res, studioPrefs.exportFormat, studioPrefs.jpegQuality)
                                        }
                                        val name = "${FilenameTemplateEngine.formatExportFileName(studioPrefs.filenameTemplate, "Stitch", seq = studioPrefs.filenameSeq)}.${studioPrefs.exportFormat.ext}"
                                        StudioBitmapEngine.saveImageToGallery(context, bytes, name, studioPrefs.exportFormat.mime)
                                        onSaveHistoryRecord(
                                            HistoryRecordItem(
                                                id = "h_${UUID.randomUUID().toString().take(8)}",
                                                kind = HistoryItemKind.STITCH,
                                                title = name,
                                                filePath = savedFile.absolutePath,
                                                width = res.width,
                                                height = res.height,
                                                fileSizeBytes = savedFile.length()
                                            )
                                        )
                                        res.recycle()
                                        onNotify("长图拼接完成并已保存到相册：$name")
                                        onDismiss()
                                    } else {
                                        onNotify("拼接失败，请确认已选择有效图片")
                                    }
                                    busy = false
                                }
                            }
                        ) { Text(if (busy) "正在拼接处理…" else "一键生成拼接长图并保存") }
                    }

                    StudioToolSheet.PDF_EXPORT -> {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            PdfPageSizeMode.entries.forEach { m ->
                                StudioChipButton(m.label, selected = pdfMode == m) { pdfMode = m }
                            }
                        }
                        Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            selectedFiles.forEach { f ->
                                AsyncFileThumbnail(f.absolutePath, modifier = Modifier.size(92.dp, 128.dp))
                            }
                        }
                        Spacer(Modifier.weight(1f))
                        Button(
                            enabled = !busy && selectedFiles.isNotEmpty(),
                            modifier = Modifier.fillMaxWidth(),
                            onClick = {
                                scope.launch {
                                    busy = true
                                    val pdfRes = withContext(Dispatchers.Default) {
                                        val pages = selectedFiles.mapNotNull { f ->
                                            val bmp = StudioBitmapEngine.loadBitmapFromFile(f.absolutePath, 2000) ?: return@mapNotNull null
                                            val jpg = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, 88)
                                            val p = PdfPageInput(bmp.width, bmp.height, jpg)
                                            bmp.recycle()
                                            p
                                        }
                                        Pdf14Exporter.buildPdfFromJpegs(pages, pdfMode)
                                    }
                                    pdfRes.onSuccess { bytes ->
                                        val fname = "${FilenameTemplateEngine.formatExportFileName(studioPrefs.filenameTemplate, "Document", seq = studioPrefs.filenameSeq)}.pdf"
                                        val saved = withContext(Dispatchers.IO) { repository.writeExportFile(bytes, fname) }
                                        StudioBitmapEngine.saveFileToDownloads(context, bytes, fname, "application/pdf")
                                        onSaveHistoryRecord(
                                            HistoryRecordItem(
                                                id = "h_${UUID.randomUUID().toString().take(8)}",
                                                kind = HistoryItemKind.PDF,
                                                title = fname,
                                                filePath = saved.absolutePath,
                                                fileSizeBytes = saved.length()
                                            )
                                        )
                                        StudioBitmapEngine.shareFile(context, saved, "application/pdf", "分享 PDF 文档")
                                        onNotify("已生成 ${selectedFiles.size} 页 PDF：$fname")
                                        onDismiss()
                                    }.onFailure { err -> onNotify("PDF 生成失败：${err.message}") }
                                    busy = false
                                }
                            }
                        ) { Text(if (busy) "正在生成 PDF 1.4…" else "导出多页 PDF 并分享") }
                    }

                    StudioToolSheet.SOP_BUILDER -> {
                        OutlinedTextField(value = sopTitle, onValueChange = { sopTitle = it }, label = { Text("手册标题") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
                        OutlinedTextField(value = sopSubtitle, onValueChange = { sopSubtitle = it }, label = { Text("副标题说明") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
                        Column(modifier = Modifier.weight(1f).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            selectedFiles.forEachIndexed { idx, f ->
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                                    AsyncFileThumbnail(f.absolutePath, modifier = Modifier.size(64.dp))
                                    OutlinedTextField(
                                        value = sopNotes.getOrElse(idx) { "" },
                                        onValueChange = { v -> sopNotes = sopNotes.toMutableList().also { if (idx < it.size) it[idx] = v } },
                                        label = { Text("步骤 ${idx + 1} 说明") },
                                        modifier = Modifier.weight(1f),
                                        singleLine = true
                                    )
                                }
                            }
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                            Button(
                                enabled = !busy && selectedFiles.isNotEmpty(),
                                modifier = Modifier.weight(1f),
                                contentPadding = STUDIO_BTN_PAD,
                                onClick = {
                                    scope.launch {
                                        busy = true
                                        val html = withContext(Dispatchers.Default) {
                                            val stepInputs = selectedFiles.mapIndexed { i, f ->
                                                val bmp = StudioBitmapEngine.loadBitmapFromFile(f.absolutePath, 1280)
                                                val dataUrl = if (bmp != null) {
                                                    val jpg = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, 82)
                                                    bmp.recycle()
                                                    "data:image/jpeg;base64,${Base64.encodeToString(jpg, Base64.NO_WRAP)}"
                                                } else ""
                                                SopGuideExporter.GuideStepInput(i + 1, "第 ${i + 1} 步", sopNotes.getOrElse(i) { "" }, dataUrl)
                                            }
                                            val dt = SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.getDefault()).format(Date())
                                            SopGuideExporter.renderGuideHtml(sopTitle, sopSubtitle, dt, stepInputs)
                                        }
                                        val fname = "${FilenameTemplateEngine.formatExportFileName(studioPrefs.filenameTemplate, "SOP", seq = studioPrefs.filenameSeq)}.html"
                                        val saved = withContext(Dispatchers.IO) { repository.writeExportFile(html.toByteArray(Charsets.UTF_8), fname) }
                                        StudioBitmapEngine.saveFileToDownloads(context, html.toByteArray(Charsets.UTF_8), fname, "text/html")
                                        onSaveHistoryRecord(HistoryRecordItem("h_${UUID.randomUUID().toString().take(8)}", HistoryItemKind.SOP_GUIDE, fname, saved.absolutePath, fileSizeBytes = saved.length()))
                                        StudioBitmapEngine.shareFile(context, saved, "text/html", "分享 HTML 操作手册")
                                        onNotify("已导出离线 HTML 操作手册：$fname")
                                        busy = false
                                        onDismiss()
                                    }
                                }
                            ) { Text("导出 HTML", fontSize = 12.sp) }

                            OutlinedButton(
                                enabled = !busy && selectedFiles.isNotEmpty(),
                                modifier = Modifier.weight(1f),
                                contentPadding = STUDIO_BTN_PAD,
                                onClick = {
                                    val stepInputs = selectedFiles.mapIndexed { i, f ->
                                        SopGuideExporter.GuideStepInput(i + 1, "第 ${i + 1} 步", sopNotes.getOrElse(i) { "" }, "./${f.name}")
                                    }
                                    val dt = SimpleDateFormat("yyyy-MM-dd", Locale.getDefault()).format(Date())
                                    val md = SopGuideExporter.renderGuideMarkdown(sopTitle, sopSubtitle, dt, stepInputs)
                                    onCopyText("SOP Markdown", md)
                                    onNotify("已复制 SOP Markdown 操作手册到剪贴板")
                                }
                            ) { Text("复制 MD", fontSize = 12.sp) }

                            OutlinedButton(
                                enabled = !busy && selectedFiles.isNotEmpty(),
                                modifier = Modifier.weight(1f),
                                contentPadding = STUDIO_BTN_PAD,
                                onClick = {
                                    scope.launch {
                                        busy = true
                                        val longBmp = withContext(Dispatchers.Default) {
                                            val pairs = selectedFiles.mapIndexedNotNull { i, f ->
                                                val bmp = StudioBitmapEngine.loadBitmapFromFile(f.absolutePath, 1200) ?: return@mapIndexedNotNull null
                                                SopStepItem("s_$i", i + 1, "第 ${i + 1} 步", sopNotes.getOrElse(i) { "" }, f.absolutePath) to bmp
                                            }
                                            val res = StudioBitmapEngine.renderSopLongImage(sopTitle, sopSubtitle, pairs)
                                            pairs.forEach { it.second.recycle() }
                                            res
                                        }
                                        if (longBmp != null) {
                                            val bytes = withContext(Dispatchers.Default) { StudioBitmapEngine.encodeBitmapBytes(longBmp, ExportImageFormat.PNG, 95) }
                                            val fname = "${FilenameTemplateEngine.formatExportFileName(studioPrefs.filenameTemplate, "SOP_Long", seq = studioPrefs.filenameSeq)}.png"
                                            val saved = withContext(Dispatchers.IO) { repository.writeBitmapFile(longBmp, "sop") }
                                            StudioBitmapEngine.saveImageToGallery(context, bytes, fname, "image/png")
                                            onSaveHistoryRecord(HistoryRecordItem("h_${UUID.randomUUID().toString().take(8)}", HistoryItemKind.SOP_GUIDE, fname, saved.absolutePath, width = longBmp.width, height = longBmp.height, fileSizeBytes = saved.length()))
                                            longBmp.recycle()
                                            onNotify("已导出 SOP 长图到相册：$fname")
                                            onDismiss()
                                        }
                                        busy = false
                                    }
                                }
                            ) { Text("导出长图", fontSize = 12.sp) }
                        }
                    }

                    StudioToolSheet.SPLIT_COMPARE -> {
                        val leftBmp = remember(selectedFiles) { selectedFiles.getOrNull(0)?.let { StudioBitmapEngine.loadBitmapFromFile(it.absolutePath, 1440) } }
                        val rightBmp = remember(selectedFiles) { selectedFiles.getOrNull(1)?.let { StudioBitmapEngine.loadBitmapFromFile(it.absolutePath, 1440) } }
                        if (leftBmp == null || rightBmp == null) {
                            Text("请选择 2 张图片以进行双图卷帘对比。", color = StudioPalette.TextMuted)
                        } else {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .weight(1f)
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(StudioPalette.Stage)
                                    .clipToBounds()
                            ) {
                                Image(bitmap = rightBmp.asImageBitmap(), contentDescription = "右图", modifier = Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
                                Box(modifier = Modifier.fillMaxSize().graphicsLayer {
                                    clip = true
                                    shape = androidx.compose.foundation.shape.GenericShape { size, _ ->
                                        addRect(androidx.compose.ui.geometry.Rect(0f, 0f, size.width * curtainRatio, size.height))
                                    }
                                }) {
                                    Image(bitmap = leftBmp.asImageBitmap(), contentDescription = "左图", modifier = Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
                                }
                                Canvas(modifier = Modifier.fillMaxSize()) {
                                    val x = size.width * curtainRatio
                                    drawLine(Color(0xFF60A5FA), Offset(x, 0f), Offset(x, size.height), strokeWidth = 4f)
                                }
                            }
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text("卷帘位置 ${(curtainRatio * 100).roundToInt()}%", fontSize = 12.sp)
                                Slider(value = curtainRatio, onValueChange = { curtainRatio = it }, valueRange = 0.05f..0.95f, modifier = Modifier.weight(1f))
                            }
                        }
                    }

                    StudioToolSheet.VIDEO_TO_GIF -> {
                        if (selectedVideoUri == null) {
                            Text("未选择视频文件。", color = StudioPalette.TextMuted)
                        } else {
                            PhotoSliderRow("起始(秒)", gifStartSec, 0f..120f) { gifStartSec = it }
                            PhotoSliderRow("时长(秒)", gifDurSec, 1f..10f) { gifDurSec = it }
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                listOf(6, 8, 10, 12).forEach { f ->
                                    StudioChipButton("$f FPS", selected = gifFps == f) { gifFps = f }
                                }
                            }
                            Spacer(Modifier.weight(1f))
                            Button(
                                enabled = !busy,
                                modifier = Modifier.fillMaxWidth(),
                                onClick = {
                                    scope.launch {
                                        busy = true
                                        val startMs = (gifStartSec * 1000).toLong()
                                        val endMs = startMs + (gifDurSec * 1000).toLong()
                                        val gifRes = withContext(Dispatchers.Default) {
                                            StudioBitmapEngine.convertVideoSegmentToGif(context, selectedVideoUri, startMs, endMs, gifFps)
                                        }
                                        gifRes.onSuccess { bytes ->
                                            val fname = "${FilenameTemplateEngine.formatExportFileName(studioPrefs.filenameTemplate, "GIF", seq = studioPrefs.filenameSeq)}.gif"
                                            val saved = withContext(Dispatchers.IO) { repository.writeExportFile(bytes, fname) }
                                            StudioBitmapEngine.saveImageToGallery(context, bytes, fname, "image/gif")
                                            onSaveHistoryRecord(HistoryRecordItem("h_${UUID.randomUUID().toString().take(8)}", HistoryItemKind.GIF, fname, saved.absolutePath, fileSizeBytes = saved.length()))
                                            onNotify("已生成 256 色循环 GIF 动图：$fname (${bytes.size / 1024} KB)")
                                            onDismiss()
                                        }.onFailure { err -> onNotify("GIF 导出失败：${err.message}") }
                                        busy = false
                                    }
                                }
                            ) { Text(if (busy) "正在编码 256 色循环 GIF…" else "导出循环 GIF89a 并存相册") }
                        }
                    }

                    StudioToolSheet.TELEPROMPTER -> {
                        if (!prompterRunning) {
                            OutlinedTextField(
                                value = prompterText,
                                onValueChange = { prompterText = it },
                                label = { Text("提词稿件（支持粘贴讲解脚本）") },
                                modifier = Modifier.fillMaxWidth().height(130.dp)
                            )
                        }
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .weight(1f)
                                .clip(RoundedCornerShape(12.dp))
                                .background(Color(0xFF05070B))
                                .border(1.dp, StudioPalette.BorderStrong, RoundedCornerShape(12.dp))
                                .padding(16.dp)
                        ) {
                            Column(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .verticalScroll(prompterScroll)
                                    .graphicsLayer { scaleX = if (prompterMirror) -1f else 1f }
                            ) {
                                Spacer(Modifier.height(40.dp))
                                Text(
                                    prompterText,
                                    fontSize = prompterFontSp.sp,
                                    lineHeight = (prompterFontSp * 1.45f).sp,
                                    color = Color.White,
                                    fontWeight = FontWeight.Medium
                                )
                                Spacer(Modifier.height(220.dp))
                            }
                        }
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(onClick = { prompterRunning = !prompterRunning }, contentPadding = STUDIO_BTN_PAD) {
                                Text(if (prompterRunning) "暂停滚屏" else "开始滚屏")
                            }
                            StudioChipButton("A-") { prompterFontSp = (prompterFontSp - 2).coerceAtLeast(16) }
                            StudioChipButton("A+") { prompterFontSp = (prompterFontSp + 2).coerceAtMost(54) }
                            StudioChipButton("镜像", selected = prompterMirror) { prompterMirror = !prompterMirror }
                            Slider(value = prompterSpeed, onValueChange = { prompterSpeed = it }, valueRange = 15f..150f, modifier = Modifier.weight(1f))
                        }
                    }

                    else -> {}
                }
            }
        }
    }
}
