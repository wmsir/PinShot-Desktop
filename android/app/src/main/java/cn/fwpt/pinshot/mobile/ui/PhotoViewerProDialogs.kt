package cn.fwpt.pinshot.mobile.ui

import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import cn.fwpt.pinshot.mobile.core.AndroidPhotoViewerBridge
import cn.fwpt.pinshot.mobile.core.ExportImageFormat
import cn.fwpt.pinshot.mobile.core.PhotoColorTag
import cn.fwpt.pinshot.mobile.core.PhotoPrintSizePreset
import cn.fwpt.pinshot.mobile.core.PhotoViewerAlbumItem
import cn.fwpt.pinshot.mobile.core.PhotoViewerAlgorithms
import cn.fwpt.pinshot.mobile.core.StudioBitmapEngine
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.max

/**
 * Offline Vision AI Studio Dialog:
 * 1) 2× / 4× Edge-Preserving Super-Resolution Detail Recovery
 * 2) Old-Photo Smart Colorize & Crease/Scratch Restoration
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MobileVisionAiStudioDialog(
    sourceBitmap: Bitmap,
    onApplyToViewer: (Bitmap, String) -> Unit,
    onSaveToGallery: (Bitmap, String) -> Unit,
    onDismiss: () -> Unit
) {
    val scope = rememberCoroutineScope()
    var tabIndex by remember { mutableIntStateOf(0) } // 0 = 超清细节放大, 1 = 老照片修复上色
    var previewBmp by remember { mutableStateOf(sourceBitmap) }
    var showOriginalCompare by remember { mutableStateOf(false) }
    var processing by remember { mutableStateOf(false) }

    // Super-resolution parameters
    var superScale by remember { mutableIntStateOf(2) }
    var detailStrength by remember { mutableFloatStateOf(0.72f) }

    // Old-photo restoration & colorization parameters
    var removeCreases by remember { mutableStateOf(true) }
    var colorizeStrength by remember { mutableFloatStateOf(0.85f) }
    var contrastRestore by remember { mutableFloatStateOf(0.70f) }

    fun runCurrentTask() {
        if (processing) return
        processing = true
        showOriginalCompare = false
        scope.launch {
            val out = withContext(Dispatchers.Default) {
                if (tabIndex == 0) {
                    AndroidPhotoViewerBridge.superResolveBitmap(
                        source = sourceBitmap,
                        scaleFactor = superScale,
                        detailStrength = detailStrength
                    )
                } else {
                    AndroidPhotoViewerBridge.restoreAndColorizeOldPhotoBitmap(
                        source = sourceBitmap,
                        removeCreasesAndScratches = removeCreases,
                        colorizeStrength = colorizeStrength,
                        contrastRestore = contrastRestore
                    )
                }
            }
            previewBmp = out
            processing = false
        }
    }

    Dialog(onDismissRequest = { if (!processing) onDismiss() }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF0B0E14)) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column {
                        Text("离线影像修复工作室", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                        Text("全程本机离线计算 · 保护照片隐私不出设备", color = Color(0xFF94A3B8), fontSize = 11.sp)
                    }
                    TextButton(onClick = onDismiss, enabled = !processing) { Text("关闭") }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = tabIndex == 0,
                        onClick = { tabIndex = 0; previewBmp = sourceBitmap },
                        label = { Text("2×/4× 超清细节放大", fontSize = 12.sp) }
                    )
                    FilterChip(
                        selected = tabIndex == 1,
                        onClick = { tabIndex = 1; previewBmp = sourceBitmap },
                        label = { Text("老照片去折痕与智能上色", fontSize = 12.sp) }
                    )
                }

                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0xFF141A26))
                        .border(1.dp, Color(0xFF222D40), RoundedCornerShape(10.dp)),
                    contentAlignment = Alignment.Center
                ) {
                    val displayBmp = if (showOriginalCompare) sourceBitmap else previewBmp
                    Image(
                        bitmap = displayBmp.asImageBitmap(),
                        contentDescription = "离线影像修复预览",
                        contentScale = ContentScale.Fit,
                        modifier = Modifier.fillMaxSize()
                    )
                    Surface(
                        color = Color(0xCC0F172A),
                        shape = RoundedCornerShape(6.dp),
                        modifier = Modifier
                            .align(Alignment.TopStart)
                            .padding(8.dp)
                    ) {
                        Text(
                            text = if (showOriginalCompare) {
                                "原图：${sourceBitmap.width}×${sourceBitmap.height}"
                            } else {
                                "当前：${previewBmp.width}×${previewBmp.height}"
                            },
                            color = Color(0xFFBAE6FD),
                            fontSize = 11.sp,
                            fontFamily = FontFamily.Monospace,
                            modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                        )
                    }
                    if (previewBmp !== sourceBitmap) {
                        Surface(
                            color = Color(0xCC1E293B),
                            shape = RoundedCornerShape(6.dp),
                            modifier = Modifier
                                .align(Alignment.TopEnd)
                                .padding(8.dp)
                                .clickable { showOriginalCompare = !showOriginalCompare }
                        ) {
                            Text(
                                text = if (showOriginalCompare) "切回修复图" else "对比原图",
                                color = Color.White,
                                fontSize = 11.sp,
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                            )
                        }
                    }
                    if (processing) {
                        Surface(
                            color = Color(0xDD0B0E14),
                            shape = RoundedCornerShape(10.dp)
                        ) {
                            Text(
                                text = if (tabIndex == 0) "正在重建超清边缘与纹理细节…" else "正在修补折痕划痕并还原自然色彩…",
                                color = Color(0xFF38BDF8),
                                fontSize = 12.5.sp,
                                modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp)
                            )
                        }
                    }
                }

                Column(
                    modifier = Modifier.verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    if (tabIndex == 0) {
                        Text("放大倍率", color = Color(0xFF94A3B8), fontSize = 11.5.sp)
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            FilterChip(
                                selected = superScale == 2,
                                onClick = { superScale = 2 },
                                label = { Text("2× 超清放大（边缘保真）", fontSize = 11.5.sp) }
                            )
                            FilterChip(
                                selected = superScale == 4,
                                onClick = { superScale = 4 },
                                label = { Text("4× 极致超清重建", fontSize = 11.5.sp) }
                            )
                        }
                        Text(
                            "纹理细节增强强度：${(detailStrength * 100).toInt()}%",
                            color = Color(0xFFCBD5E1),
                            fontSize = 11.5.sp
                        )
                        Slider(
                            value = detailStrength,
                            onValueChange = { detailStrength = it },
                            valueRange = 0.15f..1.25f
                        )
                    } else {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text("自动检测并修补折痕与细微划痕", color = Color(0xFFE2E8F0), fontSize = 12.sp)
                            Switch(checked = removeCreases, onCheckedChange = { removeCreases = it })
                        }
                        Text(
                            "自然色彩还原强度：${(colorizeStrength * 100).toInt()}%（调至 0% 仅做黑白去痕翻新）",
                            color = Color(0xFFCBD5E1),
                            fontSize = 11.5.sp
                        )
                        Slider(
                            value = colorizeStrength,
                            onValueChange = { colorizeStrength = it },
                            valueRange = 0f..1f
                        )
                        Text(
                            "褪色层次与通透度恢复：${(contrastRestore * 100).toInt()}%",
                            color = Color(0xFFCBD5E1),
                            fontSize = 11.5.sp
                        )
                        Slider(
                            value = contrastRestore,
                            onValueChange = { contrastRestore = it },
                            valueRange = 0f..1f
                        )
                    }

                    Button(
                        onClick = { runCurrentTask() },
                        enabled = !processing,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text(if (tabIndex == 0) "立即执行 ${superScale}× 超清细节放大" else "立即执行老照片修复与智能上色")
                    }

                    if (previewBmp !== sourceBitmap) {
                        val summaryTag = if (tabIndex == 0) "${superScale}×超清放大" else "老照片修复上色"
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            OutlinedButton(
                                onClick = { onApplyToViewer(previewBmp, summaryTag) },
                                enabled = !processing,
                                modifier = Modifier.weight(1f)
                            ) {
                                Text("应用到画布")
                            }
                            Button(
                                onClick = { onSaveToGallery(previewBmp, summaryTag) },
                                enabled = !processing,
                                modifier = Modifier.weight(1f)
                            ) {
                                Text("保存至相册")
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * 300 DPI Multi-Size A4 Photo Print Layout Composer & System PrintManager Dialog:
 * Supports 1 寸 / 2 寸 / 5 寸 / 6 寸 / 九宫格 with L-shaped crop marks, multi-page A4 preview,
 * 300 DPI PDF export, and direct Android PrintManager printing.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MobileA4PhotoPrintDialog(
    activeBitmap: Bitmap?,
    selectedAlbumItems: List<PhotoViewerAlbumItem>,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var preset by remember { mutableStateOf(PhotoPrintSizePreset.ONE_INCH) }
    var useMultiSelected by remember { mutableStateOf(selectedAlbumItems.size > 1) }
    var fillSheetWhenSingle by remember { mutableStateOf(true) }
    var includeCropMarks by remember { mutableStateOf(true) }
    var previewPageIdx by remember { mutableIntStateOf(0) }

    var loadedBitmaps by remember { mutableStateOf<List<Bitmap>>(emptyList()) }
    var previewSheetBmp by remember { mutableStateOf<Bitmap?>(null) }
    var busy by remember { mutableStateOf(false) }

    // Load target source bitmaps (either current photo or multi-selected gallery photos)
    LaunchedEffect(useMultiSelected, activeBitmap, selectedAlbumItems) {
        busy = true
        val list = withContext(Dispatchers.IO) {
            if (useMultiSelected && selectedAlbumItems.isNotEmpty()) {
                selectedAlbumItems.take(27).mapNotNull { item ->
                    if (item.isPdf) null
                    else StudioBitmapEngine.loadBitmapFromUri(appContext, Uri.parse(item.uriString), 1800)
                }
            } else {
                listOfNotNull(activeBitmap)
            }
        }
        loadedBitmaps = if (list.isNotEmpty()) list else listOfNotNull(activeBitmap)
        previewPageIdx = 0
        busy = false
    }

    val plan = remember(preset, loadedBitmaps.size, fillSheetWhenSingle, includeCropMarks) {
        PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(
            preset = preset,
            photoCount = max(1, loadedBitmaps.size),
            fillFirstPageWhenSingle = fillSheetWhenSingle && loadedBitmaps.size <= 1,
            includeCropMarks = includeCropMarks
        )
    }

    LaunchedEffect(loadedBitmaps, plan, previewPageIdx) {
        if (loadedBitmaps.isEmpty()) {
            previewSheetBmp = null
            return@LaunchedEffect
        }
        val safePage = previewPageIdx.coerceIn(0, max(0, plan.pageCount - 1))
        val rendered = withContext(Dispatchers.Default) {
            AndroidPhotoViewerBridge.renderA4PrintSheetPageBitmap(
                bitmaps = loadedBitmaps,
                plan = plan,
                pageIndex = safePage,
                targetWidthPx = 760
            )
        }
        previewSheetBmp = rendered
    }

    Dialog(onDismissRequest = { if (!busy) onDismiss() }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF0B0E14)) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column {
                        Text("300DPI 多尺寸照片 A4 排版打印", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                        Text(
                            "标准 A4 (2480×3508px · 300DPI) · ${preset.physicalDesc} · 共 ${plan.pageCount} 版",
                            color = Color(0xFF94A3B8),
                            fontSize = 11.sp
                        )
                    }
                    TextButton(onClick = onDismiss, enabled = !busy) { Text("关闭") }
                }

                // Live A4 Paper Sheet Preview
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0xFF141A26))
                        .padding(10.dp),
                    contentAlignment = Alignment.Center
                ) {
                    val sheet = previewSheetBmp
                    if (sheet != null) {
                        Image(
                            bitmap = sheet.asImageBitmap(),
                            contentDescription = "A4 300DPI 排版预览",
                            contentScale = ContentScale.Fit,
                            modifier = Modifier.fillMaxSize()
                        )
                    } else {
                        Text("正在生成 300DPI A4 排版预览…", color = Color(0xFF94A3B8), fontSize = 12.sp)
                    }

                    if (plan.pageCount > 1) {
                        Surface(
                            color = Color(0xDD0F172A),
                            shape = RoundedCornerShape(999.dp),
                            modifier = Modifier
                                .align(Alignment.BottomCenter)
                                .padding(bottom = 4.dp)
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 2.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                TextButton(
                                    onClick = { previewPageIdx = (previewPageIdx - 1).coerceAtLeast(0) },
                                    enabled = previewPageIdx > 0
                                ) { Text("上一版", fontSize = 11.sp) }
                                Text(
                                    "第 ${previewPageIdx + 1} / ${plan.pageCount} 版",
                                    color = Color.White,
                                    fontSize = 11.sp,
                                    fontFamily = FontFamily.Monospace
                                )
                                TextButton(
                                    onClick = { previewPageIdx = (previewPageIdx + 1).coerceAtMost(plan.pageCount - 1) },
                                    enabled = previewPageIdx < plan.pageCount - 1
                                ) { Text("下一版", fontSize = 11.sp) }
                            }
                        }
                    }
                }

                Column(
                    modifier = Modifier.verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Text("选择照片冲印/排版尺寸", color = Color(0xFF94A3B8), fontSize = 11.5.sp)
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        PhotoPrintSizePreset.entries.forEach { p ->
                            FilterChip(
                                selected = preset == p,
                                onClick = { preset = p; previewPageIdx = 0 },
                                label = { Text("${p.label} (每版${PhotoViewerAlgorithms.computeA4PrintLayout300Dpi(p, 1, true, false).slotsPerPage}张)", fontSize = 11.sp) }
                            )
                        }
                    }

                    if (selectedAlbumItems.size > 1) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text("使用图库已选的 ${selectedAlbumItems.size} 张照片混排", color = Color(0xFFE2E8F0), fontSize = 12.sp)
                            Switch(checked = useMultiSelected, onCheckedChange = { useMultiSelected = it })
                        }
                    }

                    if (!useMultiSelected || loadedBitmaps.size <= 1) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text("单张照片自动铺满整版 A4（冲印多张）", color = Color(0xFFE2E8F0), fontSize = 12.sp)
                            Switch(checked = fillSheetWhenSingle, onCheckedChange = { fillSheetWhenSingle = it })
                        }
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text("绘制四角精密裁切辅助线", color = Color(0xFFE2E8F0), fontSize = 12.sp)
                        Switch(checked = includeCropMarks, onCheckedChange = { includeCropMarks = it })
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        OutlinedButton(
                            enabled = !busy && loadedBitmaps.isNotEmpty(),
                            onClick = {
                                busy = true
                                scope.launch {
                                    val res = withContext(Dispatchers.IO) {
                                        AndroidPhotoViewerBridge.exportA4PrintLayoutPdf300Dpi(
                                            context = appContext,
                                            bitmaps = loadedBitmaps,
                                            preset = preset,
                                            fillFirstPageWhenSingle = fillSheetWhenSingle && loadedBitmaps.size <= 1,
                                            includeCropMarks = includeCropMarks
                                        )
                                    }
                                    busy = false
                                    res.onSuccess { savedName ->
                                        onNotify("已导出 300DPI 高清排版 PDF 至下载目录：$savedName")
                                    }.onFailure { err ->
                                        onNotify("导出打印 PDF 失败：${err.message}")
                                    }
                                }
                            },
                            modifier = Modifier.weight(1f)
                        ) {
                            Text("导出300DPI PDF", fontSize = 12.sp)
                        }

                        Button(
                            enabled = !busy && loadedBitmaps.isNotEmpty(),
                            onClick = {
                                AndroidPhotoViewerBridge.printA4PhotoLayout300Dpi(
                                    context = context,
                                    bitmaps = loadedBitmaps,
                                    preset = preset,
                                    fillFirstPageWhenSingle = fillSheetWhenSingle && loadedBitmaps.size <= 1,
                                    includeCropMarks = includeCropMarks
                                ).onFailure { err ->
                                    onNotify("启动系统打印失败：${err.message}")
                                }
                            },
                            modifier = Modifier.weight(1f)
                        ) {
                            Text("调用系统打印", fontSize = 12.sp)
                        }
                    }
                }
            }
        }
    }
}

/**
 * Quick Star Rating (1–5) & Color Tag Picker Dialog for active photo.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MobilePhotoRatingAndTagDialog(
    photoName: String,
    currentRating: Int,
    currentTag: PhotoColorTag,
    onSetRating: (Int) -> Unit,
    onSetColorTag: (PhotoColorTag) -> Unit,
    onDismiss: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("照片星级与颜色标签", fontSize = 15.sp, fontWeight = FontWeight.Bold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(photoName, color = Color(0xFF94A3B8), fontSize = 11.5.sp, maxLines = 1)

                Text("星级评定（点击星号评级，点击 0 星清除）", color = Color(0xFFCBD5E1), fontSize = 12.sp)
                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    FilterChip(
                        selected = currentRating == 0,
                        onClick = { onSetRating(0) },
                        label = { Text("无星", fontSize = 11.sp) }
                    )
                    for (star in 1..5) {
                        val active = star <= currentRating
                        Surface(
                            shape = RoundedCornerShape(8.dp),
                            color = if (active) Color(0x33FBBF24) else Color(0xFF1B2436),
                            border = BorderStroke(1.dp, if (active) Color(0xFFFBBF24) else Color(0xFF334155)),
                            modifier = Modifier.clickable { onSetRating(star) }
                        ) {
                            Text(
                                text = "${star}★",
                                color = if (active) Color(0xFFFBBF24) else Color(0xFF94A3B8),
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier.padding(horizontal = 9.dp, vertical = 6.dp)
                            )
                        }
                    }
                }

                Text("颜色分类标签", color = Color(0xFFCBD5E1), fontSize = 12.sp)
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    PhotoColorTag.entries.forEach { tag ->
                        val selected = currentTag == tag
                        Surface(
                            shape = RoundedCornerShape(8.dp),
                            color = if (selected) Color(tag.badgeHex).copy(alpha = 0.25f) else Color(0xFF1B2436),
                            border = BorderStroke(1.dp, if (selected) Color(tag.badgeHex) else Color(0xFF334155)),
                            modifier = Modifier.clickable { onSetColorTag(tag) }
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp)
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(10.dp)
                                        .clip(CircleShape)
                                        .background(Color(tag.badgeHex))
                                )
                                Text(
                                    text = if (tag == PhotoColorTag.NONE) "无标签" else tag.label,
                                    color = Color(0xFFE2E8F0),
                                    fontSize = 11.5.sp
                                )
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("完成") }
        }
    )
}
