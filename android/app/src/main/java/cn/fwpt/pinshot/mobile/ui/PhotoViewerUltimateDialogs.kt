package cn.fwpt.pinshot.mobile.ui

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Paint
import android.graphics.Typeface
import android.media.MediaPlayer
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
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
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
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
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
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
import cn.fwpt.pinshot.mobile.core.AndroidPhotoViewerBridge
import cn.fwpt.pinshot.mobile.core.ArchiveImageEntry
import cn.fwpt.pinshot.mobile.core.ArchiveInspectionResult
import cn.fwpt.pinshot.mobile.core.BayerCfaPattern
import cn.fwpt.pinshot.mobile.core.CadDocumentV18
import cn.fwpt.pinshot.mobile.core.CadMeasurementResult
import cn.fwpt.pinshot.mobile.core.CadVectorScene
import cn.fwpt.pinshot.mobile.core.ExportImageFormat
import cn.fwpt.pinshot.mobile.core.GifLoopPlaybackMode
import cn.fwpt.pinshot.mobile.core.GifSynthesisConfig
import cn.fwpt.pinshot.mobile.core.MagazineCollageTemplate
import cn.fwpt.pinshot.mobile.core.MultiCompareLayout
import cn.fwpt.pinshot.mobile.core.MultiFrameLayer
import cn.fwpt.pinshot.mobile.core.MultiFrameUnpackResult
import cn.fwpt.pinshot.mobile.core.PhotoColorTag
import cn.fwpt.pinshot.mobile.core.PhotoUltimateV18Engine
import cn.fwpt.pinshot.mobile.core.PhotoViewerAlbumItem
import cn.fwpt.pinshot.mobile.core.PhotoViewerUltimateEngine
import cn.fwpt.pinshot.mobile.core.PsdDocument
import cn.fwpt.pinshot.mobile.core.RgbaImageBuffer
import cn.fwpt.pinshot.mobile.core.SlideshowTransitionStyle
import cn.fwpt.pinshot.mobile.core.SocialGridPreset
import cn.fwpt.pinshot.mobile.core.StudioBitmapEngine
import cn.fwpt.pinshot.mobile.core.SyncCompareTransform
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt

private fun queryUriFileName(context: Context, uri: Uri, fallback: String): String {
    return runCatching {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0)?.takeIf { it.isNotBlank() } else null
        }
    }.getOrNull() ?: uri.lastPathSegment?.substringAfterLast('/')?.ifBlank { fallback } ?: fallback
}

private fun decodeBytesToBitmapSmart(bytes: ByteArray, fileName: String, maxDim: Int = 2048): Bitmap? {
    val lower = fileName.lowercase(Locale.ROOT)
    if (AndroidPhotoViewerBridge.isOpenExrBytes(bytes) || lower.endsWith(".exr") || AndroidPhotoViewerBridge.isPsdOrPsb32BitHdr(bytes)) {
        AndroidPhotoViewerBridge.decodeHdrPsdOrOpenExrBitmapV18(bytes, fileName, 0f).getOrNull()?.let { return it.first }
    }
    if (lower.endsWith(".psd") || lower.endsWith(".psb") || AndroidPhotoViewerBridge.isPsdOrPsbBytes(bytes)) {
        val psd = PhotoViewerUltimateEngine.parsePsdDocument(bytes)
        if (psd != null) {
            val defaultVis = psd.layers.filter { it.visibleByDefault }.map { it.index }.toSet()
                .ifEmpty { psd.layers.map { it.index }.toSet() }
            val comp = PhotoViewerUltimateEngine.compositePsdLayersRgba(psd, defaultVis, checkerboardBackdrop = false)
            return StudioBitmapEngine.rgbaBytesToBitmap(comp.rgba, comp.width, comp.height)
        }
    }
    if (lower.endsWith(".dwg") || lower.endsWith(".dxf")) {
        AndroidPhotoViewerBridge.parseCadDocumentV18(bytes).getOrNull()?.let { cadDoc ->
            val layout = cadDoc.layouts.firstOrNull() ?: "Model"
            val sceneV18 = AndroidPhotoViewerBridge.buildCadSceneForLayoutV18(cadDoc, layout)
            if (sceneV18.entities.isNotEmpty()) {
                val rendered = PhotoViewerUltimateEngine.renderCadSceneRgba(sceneV18, null, min(1400, maxDim))
                return StudioBitmapEngine.rgbaBytesToBitmap(rendered.rgba, rendered.width, rendered.height)
            }
        }
        val scene = PhotoViewerUltimateEngine.parseCadVectorScene(bytes)
        if (scene != null) {
            if (scene.entities.isNotEmpty()) {
                val rendered = PhotoViewerUltimateEngine.renderCadSceneRgba(scene, null, min(1400, maxDim))
                return StudioBitmapEngine.rgbaBytesToBitmap(rendered.rgba, rendered.width, rendered.height)
            }
            scene.embeddedPreviewBytes?.let { emb ->
                BitmapFactory.decodeByteArray(emb, 0, emb.size)?.let { return it }
            }
        }
    }
    if (lower.endsWith(".tif") || lower.endsWith(".tiff") || lower.endsWith(".ico") || lower.endsWith(".cur")) {
        AndroidPhotoViewerBridge.unpackMultiFrameContainerBytes(bytes, fileName).getOrNull()?.frames?.firstOrNull()?.let { f ->
            return StudioBitmapEngine.rgbaBytesToBitmap(f.rgba, f.width, f.height)
        }
    }
    if (lower.endsWith(".dng")) {
        PhotoViewerUltimateEngine.tryDecodeUncompressedDngRgba(bytes)?.let { raw ->
            return StudioBitmapEngine.rgbaBytesToBitmap(raw.rgba, raw.width, raw.height)
        }
    }
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
    var sample = 1
    while (max(bounds.outWidth / sample, bounds.outHeight / sample) > maxDim) {
        sample *= 2
    }
    return BitmapFactory.decodeByteArray(
        bytes,
        0,
        bytes.size,
        BitmapFactory.Options().apply {
            inSampleSize = sample
            inPreferredConfig = Bitmap.Config.ARGB_8888
        }
    )
}

// ============================================================================
// 1. Archive Direct Photo / Comic Reader (.zip / .cbz Zero-Extraction Streaming)
// ============================================================================

@Composable
fun MobileArchiveComicReaderDialog(
    initialArchiveUri: Uri?,
    onSendBitmapToViewer: (Bitmap, String) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var archiveUri by remember(initialArchiveUri) { mutableStateOf(initialArchiveUri) }
    var inspection by remember { mutableStateOf<ArchiveInspectionResult?>(null) }
    var folderFilter by remember { mutableStateOf("全部") }
    var currentPageIdx by remember { mutableIntStateOf(0) }
    var currentBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var loadingArchive by remember { mutableStateOf(false) }
    var loadingPage by remember { mutableStateOf(false) }
    var errorMsg by remember { mutableStateOf("") }

    var zoom by remember { mutableFloatStateOf(1f) }
    var panX by remember { mutableFloatStateOf(0f) }
    var panY by remember { mutableFloatStateOf(0f) }
    var stageSize by remember { mutableStateOf(IntSize(1, 1)) }

    val pageCache = remember {
        object : LinkedHashMap<String, Bitmap>(8, 0.75f, true) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Bitmap>?): Boolean = size > 6
        }
    }

    val archivePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            runCatching {
                appContext.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            archiveUri = uri
        }
    }

    LaunchedEffect(archiveUri) {
        val target = archiveUri ?: return@LaunchedEffect
        loadingArchive = true
        errorMsg = ""
        pageCache.clear()
        val res = withContext(Dispatchers.IO) {
            runCatching {
                val name = queryUriFileName(appContext, target, "漫画图包.cbz")
                PhotoViewerUltimateEngine.inspectZipArchive(
                    inputStreamProvider = {
                        appContext.contentResolver.openInputStream(target)
                            ?: error("无法读取所选压缩包文件流")
                    },
                    archiveName = name
                )
            }
        }
        loadingArchive = false
        res.onSuccess { info ->
            inspection = info
            folderFilter = "全部"
            currentPageIdx = 0
            if (info.entries.isEmpty()) {
                errorMsg = "该压缩包内未找到支持的图片文件"
            }
        }.onFailure { err ->
            errorMsg = "解析压缩包失败：${err.message}"
        }
    }

    val filteredEntries: List<ArchiveImageEntry> = remember(inspection, folderFilter) {
        val all = inspection?.entries ?: emptyList()
        PhotoViewerUltimateEngine.filterArchiveEntriesByFolder(all, folderFilter)
    }

    val activeEntry = filteredEntries.getOrNull(currentPageIdx.coerceIn(0, max(0, filteredEntries.lastIndex)))

    LaunchedEffect(archiveUri, activeEntry?.entryPath) {
        val uri = archiveUri ?: return@LaunchedEffect
        val entry = activeEntry ?: run {
            currentBitmap = null
            return@LaunchedEffect
        }
        zoom = 1f; panX = 0f; panY = 0f
        val cached = pageCache[entry.entryPath]
        if (cached != null) {
            currentBitmap = cached
            return@LaunchedEffect
        }
        loadingPage = true
        val decoded = withContext(Dispatchers.IO) {
            runCatching {
                val bytes = PhotoViewerUltimateEngine.readZipArchiveEntryBytes(
                    inputStreamProvider = {
                        appContext.contentResolver.openInputStream(uri)
                            ?: error("无法打开压缩包流")
                    },
                    targetEntryPath = entry.entryPath
                ) ?: return@runCatching null
                decodeBytesToBitmapSmart(bytes, entry.fileName, 2048)
            }.getOrNull()
        }
        loadingPage = false
        if (decoded != null) {
            pageCache[entry.entryPath] = decoded
            currentBitmap = decoded
        } else {
            onNotify("无法解码压缩包条目：${entry.fileName}")
        }
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF0B0E14)) {
            Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = inspection?.archiveName ?: "压缩包直读看图 / 漫画阅读器 (.zip / .cbz)",
                            color = Color.White,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.5.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                        Text(
                            text = if (activeEntry != null) {
                                "零解压内存流直读 · 第 ${currentPageIdx + 1}/${filteredEntries.size} 页 · ${activeEntry.fileName}"
                            } else {
                                "免解压直接流式翻阅 .zip / .cbz 图包与漫画，不留任何临时碎片文件"
                            },
                            color = Color(0xFF94A3B8),
                            fontSize = 11.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                    OutlinedButton(
                        onClick = {
                            archivePicker.launch(
                                arrayOf(
                                    "application/zip",
                                    "application/vnd.comicbook+zip",
                                    "application/x-cbz",
                                    "application/octet-stream",
                                    "*/*"
                                )
                            )
                        },
                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                        modifier = Modifier.height(32.dp)
                    ) { Text("选包", fontSize = 11.5.sp) }
                    Spacer(Modifier.width(6.dp))
                    TextButton(onClick = onDismiss) { Text("关闭") }
                }

                // Folder Filter Chips inside archive
                val folders = inspection?.folders ?: emptyList()
                if (folders.size > 2) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        folders.forEach { f ->
                            FilterChip(
                                selected = folderFilter == f,
                                onClick = {
                                    folderFilter = f
                                    currentPageIdx = 0
                                },
                                label = { Text(f, fontSize = 11.sp) }
                            )
                        }
                    }
                }

                // Reader Viewport
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0xFF141A26))
                        .border(1.dp, Color(0xFF222D40), RoundedCornerShape(10.dp))
                        .clipToBounds()
                        .onSizeChanged { stageSize = it }
                        .pointerInput(filteredEntries.size, currentPageIdx, zoom) {
                            detectTapGestures(
                                onDoubleTap = {
                                    if (zoom > 1.1f) {
                                        zoom = 1f; panX = 0f; panY = 0f
                                    } else {
                                        zoom = 2.4f
                                    }
                                },
                                onTap = { tap ->
                                    if (zoom <= 1.08f && filteredEntries.size > 1) {
                                        if (tap.x < stageSize.width * 0.32f && currentPageIdx > 0) {
                                            currentPageIdx -= 1
                                        } else if (tap.x > stageSize.width * 0.68f && currentPageIdx < filteredEntries.lastIndex) {
                                            currentPageIdx += 1
                                        }
                                    }
                                }
                            )
                        }
                        .pointerInput(currentBitmap) {
                            detectTransformGestures { _, pan, z, _ ->
                                val nextScale = (zoom * z).coerceIn(1f, 10f)
                                zoom = nextScale
                                if (nextScale <= 1.02f) {
                                    panX = 0f; panY = 0f
                                } else {
                                    val maxX = stageSize.width * (nextScale - 1f) * 0.52f
                                    val maxY = stageSize.height * (nextScale - 1f) * 0.52f
                                    panX = (panX + pan.x).coerceIn(-maxX, maxX)
                                    panY = (panY + pan.y).coerceIn(-maxY, maxY)
                                }
                            }
                        },
                    contentAlignment = Alignment.Center
                ) {
                    when {
                        loadingArchive -> {
                            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                CircularProgressIndicator(modifier = Modifier.size(26.dp), strokeWidth = 2.5.dp)
                                Text("正在建立压缩包自然序目录…", color = Color(0xFFCBD5E1), fontSize = 12.sp)
                            }
                        }
                        errorMsg.isNotBlank() -> {
                            Text(errorMsg, color = Color(0xFFF87171), fontSize = 12.5.sp, modifier = Modifier.padding(16.dp))
                        }
                        archiveUri == null -> {
                            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                Text("请选择 .zip 或 .cbz 漫画/照片压缩包", color = Color(0xFFCBD5E1), fontSize = 13.5.sp)
                                Button(onClick = {
                                    archivePicker.launch(arrayOf("application/zip", "application/vnd.comicbook+zip", "*/*"))
                                }) { Text("打开 .zip / .cbz 压缩包") }
                            }
                        }
                        loadingPage && currentBitmap == null -> {
                            CircularProgressIndicator(modifier = Modifier.size(26.dp), strokeWidth = 2.5.dp)
                        }
                        currentBitmap != null -> {
                            Image(
                                bitmap = currentBitmap!!.asImageBitmap(),
                                contentDescription = activeEntry?.fileName ?: "页面",
                                contentScale = ContentScale.Fit,
                                modifier = Modifier
                                    .fillMaxSize()
                                    .graphicsLayer(
                                        scaleX = zoom,
                                        scaleY = zoom,
                                        translationX = panX,
                                        translationY = panY
                                    )
                            )
                        }
                    }
                }

                // Scrubber & Actions
                if (filteredEntries.isNotEmpty()) {
                    if (filteredEntries.size > 1) {
                        Slider(
                            value = currentPageIdx.toFloat(),
                            onValueChange = { currentPageIdx = it.roundToInt().coerceIn(0, filteredEntries.lastIndex) },
                            valueRange = 0f..filteredEntries.lastIndex.toFloat()
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        OutlinedButton(
                            enabled = currentPageIdx > 0,
                            onClick = { currentPageIdx = (currentPageIdx - 1).coerceAtLeast(0) },
                            modifier = Modifier.weight(1f)
                        ) { Text("上一页", fontSize = 11.5.sp) }

                        OutlinedButton(
                            enabled = currentPageIdx < filteredEntries.lastIndex,
                            onClick = { currentPageIdx = (currentPageIdx + 1).coerceAtMost(filteredEntries.lastIndex) },
                            modifier = Modifier.weight(1f)
                        ) { Text("下一页", fontSize = 11.5.sp) }

                        OutlinedButton(
                            enabled = currentBitmap != null,
                            onClick = {
                                val bmp = currentBitmap ?: return@OutlinedButton
                                val name = activeEntry?.fileName?.substringBeforeLast('.') ?: "ArchivePage"
                                scope.launch {
                                    val bytes = withContext(Dispatchers.IO) {
                                        StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.PNG, 100)
                                    }
                                    val saved = withContext(Dispatchers.IO) {
                                        StudioBitmapEngine.saveImageToGallery(appContext, bytes, "${name}.png", "image/png")
                                    }
                                    onNotify(if (saved.isSuccess) "已将当前页保存至系统相册" else "保存失败")
                                }
                            },
                            modifier = Modifier.weight(1f)
                        ) { Text("存本页", fontSize = 11.5.sp) }

                        Button(
                            enabled = currentBitmap != null,
                            onClick = {
                                val bmp = currentBitmap ?: return@Button
                                onSendBitmapToViewer(bmp.copy(Bitmap.Config.ARGB_8888, false), activeEntry?.fileName ?: "压缩包图片.png")
                            },
                            modifier = Modifier.weight(1.1f)
                        ) { Text("送入画布", fontSize = 11.5.sp) }
                    }
                }
            }
        }
    }
}

// ============================================================================
// 2. Animated GIF89a Synthesizer + 2x2/2x3/3x3 Social Grid Slicer + 6 Magazine Collages
// ============================================================================

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MobileGifGridCollageStudioDialog(
    initialTab: Int = 0,
    activeBitmap: Bitmap?,
    selectedItems: List<PhotoViewerAlbumItem>,
    onApplyToViewer: (Bitmap, String) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var tab by remember(initialTab) { mutableIntStateOf(initialTab.coerceIn(0, 2)) }
    var extraPickedUris by remember { mutableStateOf<List<Uri>>(emptyList()) }
    var loadedPhotos by remember { mutableStateOf<List<Bitmap>>(emptyList()) }
    var busy by remember { mutableStateOf(false) }

    // Tab 0: GIF89a Synthesizer State
    var gifFps by remember { mutableIntStateOf(6) }
    var gifMaxDim by remember { mutableIntStateOf(540) }
    var gifMode by remember { mutableStateOf(GifLoopPlaybackMode.LOOP) }
    var gifPreviewIdx by remember { mutableIntStateOf(0) }

    // Tab 1: Social Grid Slicer State
    var gridPreset by remember { mutableStateOf(SocialGridPreset.GRID_3X3) }
    var squareTiles by remember { mutableStateOf(true) }

    // Tab 2: 6 Magazine Collage Templates State
    var magTemplate by remember { mutableStateOf(MagazineCollageTemplate.EDITORIAL_COVER) }
    var magHeadline by remember { mutableStateOf("MOMENTS · 影像画报") }
    var magSubtitle by remember { mutableStateOf(SimpleDateFormat("yyyy.MM.dd", Locale.getDefault()).format(Date())) }
    var magPreviewBmp by remember { mutableStateOf<Bitmap?>(null) }

    val multiPhotoPicker = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { uris ->
        if (uris.isNotEmpty()) {
            extraPickedUris = uris.take(24)
        }
    }

    LaunchedEffect(extraPickedUris, selectedItems, activeBitmap) {
        val list = withContext(Dispatchers.IO) {
            val targetUris = if (extraPickedUris.isNotEmpty()) {
                extraPickedUris
            } else {
                selectedItems.filter { !it.isPdf }.take(18).map { Uri.parse(it.uriString) }
            }
            val decoded = targetUris.mapNotNull { u -> StudioBitmapEngine.loadBitmapFromUri(appContext, u, 1280) }
            if (decoded.isNotEmpty()) decoded else listOfNotNull(activeBitmap)
        }
        loadedPhotos = list
        gifPreviewIdx = 0
    }

    // Animated live preview loop for GIF synthesizer tab
    val previewSequence = remember(loadedPhotos, gifMode) {
        if (loadedPhotos.isEmpty()) emptyList()
        else when (gifMode) {
            GifLoopPlaybackMode.LOOP, GifLoopPlaybackMode.ONCE -> loadedPhotos
            GifLoopPlaybackMode.REVERSE -> loadedPhotos.asReversed()
            GifLoopPlaybackMode.PING_PONG -> {
                if (loadedPhotos.size >= 3) loadedPhotos + loadedPhotos.subList(1, loadedPhotos.size - 1).asReversed()
                else if (loadedPhotos.size == 2) listOf(loadedPhotos[0], loadedPhotos[1], loadedPhotos[0])
                else loadedPhotos
            }
        }
    }

    LaunchedEffect(tab, previewSequence, gifFps) {
        if (tab != 0 || previewSequence.size < 2) return@LaunchedEffect
        while (tab == 0 && previewSequence.size >= 2) {
            delay((1000L / gifFps.coerceIn(1, 24)).coerceAtLeast(40L))
            gifPreviewIdx = (gifPreviewIdx + 1) % previewSequence.size
        }
    }

    // Render live magazine poster preview
    LaunchedEffect(tab, loadedPhotos, magTemplate, magHeadline, magSubtitle) {
        if (tab != 2 || loadedPhotos.isEmpty()) return@LaunchedEffect
        val rendered = withContext(Dispatchers.Default) {
            val buffers = loadedPhotos.take(9).map { b ->
                RgbaImageBuffer(StudioBitmapEngine.bitmapToRgbaBytes(b), b.width, b.height)
            }
            val base = PhotoViewerUltimateEngine.composeMagazineCollageRgba(buffers, magTemplate, 960)
            val bmp = StudioBitmapEngine.rgbaBytesToBitmap(base.rgba, base.width, base.height)
                .copy(Bitmap.Config.ARGB_8888, true)
            val canvas = android.graphics.Canvas(bmp)
            val accent = magTemplate.accentColorRgb
            val titlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = android.graphics.Color.rgb(accent[0], accent[1], accent[2])
                textSize = bmp.width * 0.036f
                typeface = Typeface.create(Typeface.SERIF, Typeface.BOLD)
            }
            val subPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = if (magTemplate == MagazineCollageTemplate.FILM_CONTACT) {
                    android.graphics.Color.rgb(203, 213, 225)
                } else {
                    android.graphics.Color.rgb(100, 116, 139)
                }
                textSize = bmp.width * 0.023f
                typeface = Typeface.MONOSPACE
            }
            if (magHeadline.isNotBlank()) {
                canvas.drawText(magHeadline.trim(), bmp.width * 0.06f, bmp.height * 0.088f, titlePaint)
            }
            if (magSubtitle.isNotBlank()) {
                val tw = subPaint.measureText(magSubtitle.trim())
                canvas.drawText(magSubtitle.trim(), (bmp.width * 0.94f - tw).coerceAtLeast(16f), bmp.height * 0.965f, subPaint)
            }
            bmp
        }
        magPreviewBmp = rendered
    }

    Dialog(onDismissRequest = { if (!busy) onDismiss() }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF0B0E14)) {
            Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text("动图合成 · 九宫切图 · 杂志画报", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                        OutlinedButton(
                            enabled = !busy,
                            onClick = { multiPhotoPicker.launch("image/*") },
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            modifier = Modifier.height(32.dp)
                        ) { Text("选图(${loadedPhotos.size})", fontSize = 11.5.sp) }
                        TextButton(onClick = onDismiss, enabled = !busy) { Text("关闭") }
                    }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    FilterChip(selected = tab == 0, onClick = { tab = 0 }, label = { Text("多图合成动图", fontSize = 11.5.sp) })
                    FilterChip(selected = tab == 1, onClick = { tab = 1 }, label = { Text("社交九宫切图", fontSize = 11.5.sp) })
                    FilterChip(selected = tab == 2, onClick = { tab = 2 }, label = { Text("杂志画报拼图", fontSize = 11.5.sp) })
                }

                // Live Preview Stage
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0xFF141A26))
                        .border(1.dp, Color(0xFF222D40), RoundedCornerShape(10.dp))
                        .padding(8.dp),
                    contentAlignment = Alignment.Center
                ) {
                    when (tab) {
                        0 -> {
                            val curFrame = previewSequence.getOrNull(gifPreviewIdx.coerceIn(0, max(0, previewSequence.lastIndex)))
                            if (curFrame != null) {
                                Image(
                                    bitmap = curFrame.asImageBitmap(),
                                    contentDescription = "动图预览",
                                    contentScale = ContentScale.Fit,
                                    modifier = Modifier.fillMaxSize()
                                )
                                Surface(
                                    color = Color(0xCC0F172A),
                                    shape = RoundedCornerShape(8.dp),
                                    modifier = Modifier.align(Alignment.BottomCenter).padding(6.dp)
                                ) {
                                    Text(
                                        text = "帧 ${(gifPreviewIdx % max(1, previewSequence.size)) + 1}/${previewSequence.size} · ${gifFps}FPS · ≤${gifMaxDim}px · ${gifMode.label}",
                                        color = Color(0xFF38BDF8),
                                        fontSize = 11.sp,
                                        fontFamily = FontFamily.Monospace,
                                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp)
                                    )
                                }
                            } else {
                                Text("请点击右上角「选图」添加 2 张以上图片合成动图", color = Color(0xFF94A3B8), fontSize = 12.sp)
                            }
                        }
                        1 -> {
                            val srcBmp = activeBitmap ?: loadedPhotos.firstOrNull()
                            if (srcBmp != null) {
                                Box(contentAlignment = Alignment.Center, modifier = Modifier.fillMaxSize()) {
                                    Image(
                                        bitmap = srcBmp.asImageBitmap(),
                                        contentDescription = "切图原图",
                                        contentScale = ContentScale.Fit,
                                        modifier = Modifier.fillMaxSize()
                                    )
                                    Canvas(modifier = Modifier.fillMaxSize()) {
                                        val rows = gridPreset.rows
                                        val cols = gridPreset.cols
                                        for (c in 1 until cols) {
                                            val x = size.width * (c.toFloat() / cols)
                                            drawLine(Color(0xEE38BDF8), Offset(x, 0f), Offset(x, size.height), strokeWidth = 3f)
                                        }
                                        for (r in 1 until rows) {
                                            val y = size.height * (r.toFloat() / rows)
                                            drawLine(Color(0xEE38BDF8), Offset(0f, y), Offset(size.width, y), strokeWidth = 3f)
                                        }
                                    }
                                }
                            } else {
                                Text("请先打开或选择一张照片进行宫格切图", color = Color(0xFF94A3B8), fontSize = 12.sp)
                            }
                        }
                        2 -> {
                            val poster = magPreviewBmp
                            if (poster != null) {
                                Image(
                                    bitmap = poster.asImageBitmap(),
                                    contentDescription = "杂志画报预览",
                                    contentScale = ContentScale.Fit,
                                    modifier = Modifier.fillMaxSize()
                                )
                            } else {
                                Text("正在排版杂志画报预览…", color = Color(0xFF94A3B8), fontSize = 12.sp)
                            }
                        }
                    }
                }

                // Controls Panel
                Column(
                    modifier = Modifier.verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    when (tab) {
                        0 -> {
                            Text("帧率：${gifFps} 帧/秒", color = Color(0xFFCBD5E1), fontSize = 12.sp)
                            Slider(value = gifFps.toFloat(), onValueChange = { gifFps = it.roundToInt() }, valueRange = 1f..24f)
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                listOf(360, 540, 720, 1080).forEach { dim ->
                                    FilterChip(
                                        selected = gifMaxDim == dim,
                                        onClick = { gifMaxDim = dim },
                                        label = { Text("长边 ${dim}px", fontSize = 11.sp) }
                                    )
                                }
                            }
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                GifLoopPlaybackMode.entries.forEach { m ->
                                    FilterChip(selected = gifMode == m, onClick = { gifMode = m }, label = { Text(m.label, fontSize = 11.sp) })
                                }
                            }
                            Button(
                                enabled = !busy && loadedPhotos.size >= 2,
                                onClick = {
                                    busy = true
                                    scope.launch {
                                        val res = withContext(Dispatchers.IO) {
                                            runCatching {
                                                val frames = loadedPhotos.map { b ->
                                                    val cap = if (max(b.width, b.height) > gifMaxDim) {
                                                        val s = gifMaxDim.toFloat() / max(b.width, b.height)
                                                        Bitmap.createScaledBitmap(b, max(16, (b.width * s).roundToInt()), max(16, (b.height * s).roundToInt()), true)
                                                    } else b
                                                    val buf = RgbaImageBuffer(StudioBitmapEngine.bitmapToRgbaBytes(cap), cap.width, cap.height)
                                                    if (cap !== b) cap.recycle()
                                                    buf
                                                }
                                                val gifBytes = PhotoViewerUltimateEngine.synthesizeAnimatedGif89a(
                                                    frames = frames,
                                                    config = GifSynthesisConfig(fps = gifFps, maxDimension = gifMaxDim, playbackMode = gifMode)
                                                )
                                                val fname = "PinShot_GIF_${System.currentTimeMillis() / 1000}.gif"
                                                StudioBitmapEngine.saveImageToGallery(appContext, gifBytes, fname, "image/gif").getOrThrow()
                                                fname
                                            }
                                        }
                                        busy = false
                                        res.onSuccess { fn ->
                                            onNotify("已合成 ${loadedPhotos.size} 帧动态 GIF 并保存至相册：$fn")
                                        }.onFailure { err ->
                                            onNotify("合成 GIF 失败：${err.message}")
                                        }
                                    }
                                },
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                Text(if (busy) "正在编码 GIF89a 动图…" else "合成并保存 GIF 动图至相册 (${loadedPhotos.size} 帧)")
                            }
                        }

                        1 -> {
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                SocialGridPreset.entries.forEach { p ->
                                    FilterChip(selected = gridPreset == p, onClick = { gridPreset = p }, label = { Text(p.label, fontSize = 11.5.sp) })
                                }
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Text("自动居中裁切为正方形宫格切片", color = Color(0xFFE2E8F0), fontSize = 12.sp)
                                Switch(checked = squareTiles, onCheckedChange = { squareTiles = it })
                            }
                            val targetBmp = activeBitmap ?: loadedPhotos.firstOrNull()
                            Button(
                                enabled = !busy && targetBmp != null,
                                onClick = {
                                    val src = targetBmp ?: return@Button
                                    busy = true
                                    scope.launch {
                                        val savedCount = withContext(Dispatchers.IO) {
                                            val rgba = StudioBitmapEngine.bitmapToRgbaBytes(src)
                                            val tiles = PhotoViewerUltimateEngine.sliceRgbaIntoSocialGrid(
                                                rgba = rgba,
                                                width = src.width,
                                                height = src.height,
                                                preset = gridPreset,
                                                squareTiles = squareTiles
                                            )
                                            val stamp = System.currentTimeMillis() / 1000L
                                            var ok = 0
                                            for (tile in tiles) {
                                                val png = PhotoViewerUltimateEngine.encodeRgbaToPngBytes(tile.rgba, tile.width, tile.height)
                                                val fn = "PinShot_Grid_${stamp}_${tile.index + 1}.png"
                                                if (StudioBitmapEngine.saveImageToGallery(appContext, png, fn, "image/png").isSuccess) {
                                                    ok++
                                                }
                                            }
                                            ok
                                        }
                                        busy = false
                                        onNotify("已无损切分 $savedCount 张高清宫格切片并按 1..$savedCount 顺序存入相册")
                                    }
                                },
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                Text(if (busy) "正在无损切图…" else "一键导出 ${gridPreset.rows * gridPreset.cols} 张高清切片到相册")
                            }
                        }

                        2 -> {
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                MagazineCollageTemplate.entries.forEach { tpl ->
                                    FilterChip(
                                        selected = magTemplate == tpl,
                                        onClick = { magTemplate = tpl },
                                        label = { Text("${tpl.label}(${tpl.slotCount}图)", fontSize = 11.sp) }
                                    )
                                }
                            }
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                                OutlinedTextField(
                                    value = magHeadline,
                                    onValueChange = { magHeadline = it.take(28) },
                                    singleLine = true,
                                    label = { Text("画报刊头标题", fontSize = 11.sp) },
                                    modifier = Modifier.weight(1.2f)
                                )
                                OutlinedTextField(
                                    value = magSubtitle,
                                    onValueChange = { magSubtitle = it.take(20) },
                                    singleLine = true,
                                    label = { Text("角标日期", fontSize = 11.sp) },
                                    modifier = Modifier.weight(0.8f)
                                )
                            }
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                                OutlinedButton(
                                    enabled = !busy && magPreviewBmp != null,
                                    onClick = {
                                        val bmp = magPreviewBmp ?: return@OutlinedButton
                                        onApplyToViewer(bmp.copy(Bitmap.Config.ARGB_8888, false), magTemplate.label)
                                    },
                                    modifier = Modifier.weight(1f)
                                ) { Text("应用到看图") }

                                Button(
                                    enabled = !busy && magPreviewBmp != null,
                                    onClick = {
                                        val bmp = magPreviewBmp ?: return@Button
                                        busy = true
                                        scope.launch {
                                            val saved = withContext(Dispatchers.IO) {
                                                val bytes = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, 95)
                                                val fn = "PinShot_Poster_${magTemplate.name}_${System.currentTimeMillis() / 1000}.jpg"
                                                StudioBitmapEngine.saveImageToGallery(appContext, bytes, fn, "image/jpeg").map { fn }
                                            }
                                            busy = false
                                            saved.onSuccess { fn -> onNotify("杂志画报已保存至相册：$fn") }
                                                .onFailure { err -> onNotify("保存画报失败：${err.message}") }
                                        }
                                    },
                                    modifier = Modifier.weight(1f)
                                ) { Text("保存画报至相册") }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ============================================================================
// 3. 2/3/4-Up Synchronized Pinch-Zoom & Pan Photo Comparison Dialog
// ============================================================================

@Composable
fun MobileMultiPhotoSyncCompareDialog(
    candidates: List<PhotoViewerAlbumItem>,
    starRatings: Map<String, Int>,
    colorTags: Map<String, PhotoColorTag>,
    onSetStarRating: (String, Int) -> Unit,
    onCycleColorTag: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }

    var layout by remember {
        mutableStateOf(
            when {
                candidates.size >= 4 -> MultiCompareLayout.FOUR_UP
                candidates.size == 3 -> MultiCompareLayout.THREE_UP
                else -> MultiCompareLayout.TWO_UP
            }
        )
    }
    var syncLocked by remember { mutableStateOf(true) }
    var sharedTransform by remember { mutableStateOf(SyncCompareTransform()) }
    var slotFineOffsets by remember { mutableStateOf(List(4) { Offset.Zero }) }
    var slotBitmaps by remember { mutableStateOf<List<Pair<PhotoViewerAlbumItem, Bitmap>>>(emptyList()) }

    LaunchedEffect(candidates, layout) {
        val loaded = withContext(Dispatchers.IO) {
            candidates.filter { !it.isPdf }.take(4).mapNotNull { item ->
                val bmp = StudioBitmapEngine.loadBitmapFromUri(appContext, Uri.parse(item.uriString), 1600)
                if (bmp != null) item to bmp else null
            }
        }
        slotBitmaps = loaded
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF0B0E14)) {
            Column(modifier = Modifier.fillMaxSize().padding(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text("多图联动选片对比 (2 / 3 / 4 图同步缩放)", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 14.5.sp)
                    TextButton(onClick = onDismiss) { Text("完成") }
                }

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    MultiCompareLayout.entries.forEach { mode ->
                        FilterChip(
                            selected = layout == mode,
                            onClick = { layout = mode },
                            label = { Text(mode.label, fontSize = 11.sp) }
                        )
                    }
                    FilterChip(
                        selected = syncLocked,
                        onClick = { syncLocked = !syncLocked },
                        label = { Text(if (syncLocked) "联动锁：开启" else "单格微调", fontSize = 11.sp) }
                    )
                    OutlinedButton(
                        onClick = {
                            sharedTransform = SyncCompareTransform()
                            slotFineOffsets = List(4) { Offset.Zero }
                        },
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                        modifier = Modifier.height(30.dp)
                    ) { Text("重置 ${(sharedTransform.scale * 100).roundToInt()}%", fontSize = 11.sp) }
                }

                val activeSlots = slotBitmaps.take(layout.count)
                if (activeSlots.size < 2) {
                    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Text("请在图库中勾选 2~4 张照片后启动同屏联动对比", color = Color(0xFF94A3B8), fontSize = 13.sp)
                    }
                } else {
                    @Composable
                    fun CompareSlotPane(slotIdx: Int, item: PhotoViewerAlbumItem, bmp: Bitmap, modifier: Modifier) {
                        var paneSize by remember { mutableStateOf(IntSize(1, 1)) }
                        val stars = starRatings[item.uriString] ?: 0
                        val tag = colorTags[item.uriString] ?: PhotoColorTag.NONE
                        val fine = slotFineOffsets.getOrElse(slotIdx) { Offset.Zero }

                        Box(
                            modifier = modifier
                                .clip(RoundedCornerShape(10.dp))
                                .background(Color(0xFF141A26))
                                .border(
                                    1.dp,
                                    if (tag != PhotoColorTag.NONE) Color(tag.badgeHex) else Color(0xFF2B364A),
                                    RoundedCornerShape(10.dp)
                                )
                                .clipToBounds()
                                .onSizeChanged { paneSize = it }
                                .pointerInput(syncLocked, slotIdx) {
                                    detectTransformGestures { _, pan, zoom, _ ->
                                        if (syncLocked) {
                                            sharedTransform = PhotoViewerUltimateEngine.applyCompareGesture(
                                                current = sharedTransform,
                                                zoomFactor = zoom,
                                                panDxPx = pan.x,
                                                panDyPx = pan.y,
                                                paneWidthPx = paneSize.width.toFloat(),
                                                paneHeightPx = paneSize.height.toFloat()
                                            )
                                        } else {
                                            sharedTransform = PhotoViewerUltimateEngine.applyCompareGesture(
                                                current = sharedTransform,
                                                zoomFactor = zoom,
                                                panDxPx = 0f,
                                                panDyPx = 0f,
                                                paneWidthPx = paneSize.width.toFloat(),
                                                paneHeightPx = paneSize.height.toFloat()
                                            )
                                            slotFineOffsets = slotFineOffsets.mapIndexed { idx, old ->
                                                if (idx == slotIdx) Offset(old.x + pan.x, old.y + pan.y) else old
                                            }
                                        }
                                    }
                                },
                            contentAlignment = Alignment.Center
                        ) {
                            Image(
                                bitmap = bmp.asImageBitmap(),
                                contentDescription = item.displayName,
                                contentScale = ContentScale.Fit,
                                modifier = Modifier
                                    .fillMaxSize()
                                    .graphicsLayer(
                                        scaleX = sharedTransform.scale,
                                        scaleY = sharedTransform.scale,
                                        translationX = sharedTransform.panXNorm * paneSize.width + fine.x,
                                        translationY = sharedTransform.panYNorm * paneSize.height + fine.y
                                    )
                            )

                            // Top filename & resolution badge
                            Surface(
                                color = Color(0xBA080C13),
                                shape = RoundedCornerShape(bottomEnd = 8.dp),
                                modifier = Modifier.align(Alignment.TopStart)
                            ) {
                                Text(
                                    text = "#${slotIdx + 1} ${item.displayName}",
                                    color = Color(0xFFE2E8F0),
                                    fontSize = 10.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.padding(horizontal = 6.dp, vertical = 3.dp)
                                )
                            }

                            // Bottom quick rating & color tag bar
                            Surface(
                                color = Color(0xCC080C13),
                                modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 6.dp, vertical = 4.dp),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                                        for (s in 1..5) {
                                            Text(
                                                text = "★",
                                                color = if (s <= stars) Color(0xFFFBBF24) else Color(0x6694A3B8),
                                                fontSize = 11.5.sp,
                                                modifier = Modifier.clickable {
                                                    onSetStarRating(item.uriString, if (stars == s) 0 else s)
                                                }
                                            )
                                        }
                                    }
                                    Box(
                                        modifier = Modifier
                                            .size(16.dp)
                                            .clip(CircleShape)
                                            .background(if (tag == PhotoColorTag.NONE) Color(0xFF475569) else Color(tag.badgeHex))
                                            .border(1.dp, Color.White, CircleShape)
                                            .clickable { onCycleColorTag(item.uriString) }
                                    )
                                }
                            }
                        }
                    }

                    if (layout == MultiCompareLayout.FOUR_UP && activeSlots.size >= 4) {
                        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Row(modifier = Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                CompareSlotPane(0, activeSlots[0].first, activeSlots[0].second, Modifier.weight(1f).fillMaxHeight())
                                CompareSlotPane(1, activeSlots[1].first, activeSlots[1].second, Modifier.weight(1f).fillMaxHeight())
                            }
                            Row(modifier = Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                CompareSlotPane(2, activeSlots[2].first, activeSlots[2].second, Modifier.weight(1f).fillMaxHeight())
                                CompareSlotPane(3, activeSlots[3].first, activeSlots[3].second, Modifier.weight(1f).fillMaxHeight())
                            }
                        }
                    } else {
                        Row(modifier = Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            activeSlots.forEachIndexed { idx, (it, bmp) ->
                                CompareSlotPane(idx, it, bmp, Modifier.weight(1f).fillMaxHeight())
                            }
                        }
                    }
                }
            }
        }
    }
}

// ============================================================================
// 4. Slideshow Local Audio BGM MediaPlayer Lifecycle & 5 Transition Animations
// ============================================================================

@Composable
fun SlideshowBgmAudioEffect(
    playing: Boolean,
    bgmUri: Uri?,
    volume: Float
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    var playerRef by remember { mutableStateOf<MediaPlayer?>(null) }

    DisposableEffect(playing, bgmUri) {
        if (!playing || bgmUri == null) {
            return@DisposableEffect onDispose { }
        }
        val mp = runCatching {
            MediaPlayer().apply {
                setDataSource(appContext, bgmUri)
                isLooping = true
                val v = volume.coerceIn(0f, 1f)
                setVolume(v, v)
                prepare()
                start()
            }
        }.getOrNull()
        playerRef = mp

        onDispose {
            playerRef = null
            runCatching { mp?.stop() }
            runCatching { mp?.release() }
        }
    }

    LaunchedEffect(volume, playerRef) {
        val v = volume.coerceIn(0f, 1f)
        runCatching { playerRef?.setVolume(v, v) }
    }
}

@Composable
fun SlideshowTransitionImageStage(
    bitmap: Bitmap,
    itemKey: String,
    slideshowActive: Boolean,
    transitionStyle: SlideshowTransitionStyle,
    modifier: Modifier = Modifier
) {
    val progress = remember(itemKey, slideshowActive, transitionStyle) { Animatable(if (slideshowActive) 0f else 1f) }
    LaunchedEffect(itemKey, slideshowActive, transitionStyle) {
        if (slideshowActive) {
            progress.snapTo(0f)
            progress.animateTo(1f, animationSpec = tween(durationMillis = 680, easing = LinearEasing))
        } else {
            progress.snapTo(1f)
        }
    }
    val p = progress.value.coerceIn(0f, 1f)

    if (slideshowActive && transitionStyle == SlideshowTransitionStyle.LOUVER_BLINDS && p < 0.99f) {
        Box(modifier = modifier) {
            Image(
                bitmap = bitmap.asImageBitmap(),
                contentDescription = "幻灯片画面",
                contentScale = ContentScale.Fit,
                modifier = Modifier.fillMaxSize()
            )
            Canvas(modifier = Modifier.fillMaxSize()) {
                val slats = 10
                val slatW = size.width / slats
                val closedW = (slatW * (1f - p)).coerceAtLeast(0f)
                if (closedW > 0.5f) {
                    for (i in 0 until slats) {
                        val slatLeft = i * slatW + (slatW - closedW)
                        drawRect(
                            color = Color(0xFF0E1117),
                            topLeft = Offset(slatLeft, 0f),
                            size = Size(closedW, size.height)
                        )
                    }
                }
            }
        }
    } else {
        val alpha = when {
            !slideshowActive -> 1f
            transitionStyle == SlideshowTransitionStyle.FADE -> p
            else -> (0.25f + 0.75f * p).coerceIn(0f, 1f)
        }
        val tx = if (slideshowActive && transitionStyle == SlideshowTransitionStyle.SLIDE_HORIZONTAL) {
            (1f - p) * 260f
        } else 0f
        val scale = if (slideshowActive && transitionStyle == SlideshowTransitionStyle.KEN_BURNS_ZOOM) {
            1.0f + p * 0.08f
        } else 1f
        val rotY = if (slideshowActive && transitionStyle == SlideshowTransitionStyle.FLIP_3D) {
            (1f - p) * 82f
        } else 0f

        Image(
            bitmap = bitmap.asImageBitmap(),
            contentDescription = "幻灯片画面",
            contentScale = ContentScale.Fit,
            modifier = modifier.graphicsLayer(
                alpha = alpha,
                translationX = tx,
                scaleX = scale,
                scaleY = scale,
                rotationY = rotY
            )
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MobileSlideshowSettingsDialog(
    slideshowActive: Boolean,
    intervalSec: Int,
    transitionStyle: SlideshowTransitionStyle,
    bgmUri: Uri?,
    bgmName: String,
    bgmVolume: Float,
    onUpdateSettings: (Boolean, Int, SlideshowTransitionStyle, Uri?, String, Float) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }

    var active by remember { mutableStateOf(slideshowActive) }
    var sec by remember { mutableIntStateOf(intervalSec.coerceIn(2, 15)) }
    var style by remember { mutableStateOf(transitionStyle) }
    var uri by remember { mutableStateOf(bgmUri) }
    var name by remember { mutableStateOf(bgmName) }
    var vol by remember { mutableFloatStateOf(bgmVolume) }

    val audioPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { picked ->
        if (picked != null) {
            runCatching {
                appContext.contentResolver.takePersistableUriPermission(picked, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            uri = picked
            name = queryUriFileName(appContext, picked, "背景音乐.mp3")
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("幻灯片放映 · 配乐与转场", fontSize = 15.sp, fontWeight = FontWeight.Bold) },
        text = {
            Column(
                modifier = Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Text("切换间隔：每张停留 $sec 秒", fontSize = 12.sp, color = Color(0xFFCBD5E1))
                Slider(value = sec.toFloat(), onValueChange = { sec = it.roundToInt() }, valueRange = 2f..12f)

                Text("5 种电影级转场动画", fontSize = 12.sp, color = Color(0xFF94A3B8))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    SlideshowTransitionStyle.entries.forEach { st ->
                        FilterChip(
                            selected = style == st,
                            onClick = { style = st },
                            label = { Text(st.label, fontSize = 11.sp) }
                        )
                    }
                }

                Text("本地背景音乐 (.mp3 / .flac / .m4a / .wav)", fontSize = 12.sp, color = Color(0xFF94A3B8))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    OutlinedButton(
                        onClick = { audioPicker.launch(arrayOf("audio/*")) },
                        modifier = Modifier.weight(1f)
                    ) {
                        Text(if (uri == null) "选择本地音乐" else name, fontSize = 11.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    if (uri != null) {
                        TextButton(onClick = { uri = null; name = "" }) { Text("清除", fontSize = 11.sp) }
                    }
                }

                if (uri != null) {
                    Text("配乐音量：${(vol * 100).roundToInt()}%", fontSize = 11.5.sp, color = Color(0xFFCBD5E1))
                    Slider(value = vol, onValueChange = { vol = it }, valueRange = 0.05f..1f)
                }
            }
        },
        confirmButton = {
            Button(onClick = {
                active = true
                onUpdateSettings(active, sec, style, uri, name, vol)
                onDismiss()
            }) { Text("开始配乐放映") }
        },
        dismissButton = {
            Row {
                if (slideshowActive) {
                    TextButton(onClick = {
                        onUpdateSettings(false, sec, style, uri, name, vol)
                        onDismiss()
                    }) { Text("停止放映", color = Color(0xFFF87171)) }
                }
                TextButton(onClick = onDismiss) { Text("取消") }
            }
        }
    )
}

// ============================================================================
// 5. CAD (.dwg AC1012-AC1015 / .dxf), PSD Layer Compositor & 16-bit DNG Workbench
// ============================================================================

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MobileCadPsdRawProDialog(
    initialUri: Uri? = null,
    initialMode: Int = 0, // 0 = CAD (.dwg/.dxf), 1 = PSD Layers, 2 = 16-bit DNG RAW
    onSendToViewer: (Bitmap, String) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var mode by remember(initialMode) { mutableIntStateOf(initialMode.coerceIn(0, 2)) }
    var fileUri by remember(initialUri) { mutableStateOf(initialUri) }
    var fileName by remember { mutableStateOf("") }
    var rawBytes by remember { mutableStateOf<ByteArray?>(null) }
    var loading by remember { mutableStateOf(false) }

    // CAD v1.18 state (Multi-Layout Model/Paper-Space Tabs + Layer Visibility + Vector SVG/PDF)
    var cadDocV18 by remember { mutableStateOf<CadDocumentV18?>(null) }
    var cadActiveLayout by remember { mutableStateOf("Model") }
    var cadScene by remember { mutableStateOf<CadVectorScene?>(null) }
    var cadVisibleLayers by remember { mutableStateOf<Set<String>>(emptySet()) }
    var cadBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var cadMeasureMode by remember { mutableStateOf(false) }
    var cadPt1 by remember { mutableStateOf<Offset?>(null) }
    var cadPt2 by remember { mutableStateOf<Offset?>(null) }
    var cadMeasurement by remember { mutableStateOf<CadMeasurementResult?>(null) }
    var cadStageSize by remember { mutableStateOf(IntSize(1, 1)) }

    // PSD/PSB & 32-bit Float HDR / EXR state (#7)
    var isHdr32OrExr by remember { mutableStateOf(false) }
    var hdrSummaryLabel by remember { mutableStateOf("") }
    var hdrExposureEv by remember { mutableFloatStateOf(0f) }
    var psdDoc by remember { mutableStateOf<PsdDocument?>(null) }
    var psdVisibleIndices by remember { mutableStateOf<Set<Int>>(emptySet()) }
    var psdCompositeBmp by remember { mutableStateOf<Bitmap?>(null) }

    // 16-bit DNG RAW state
    var rawExposureEv by remember { mutableFloatStateOf(0f) }
    var rawTempK by remember { mutableFloatStateOf(5500f) }
    var rawTint by remember { mutableFloatStateOf(0f) }
    var rawPattern by remember { mutableStateOf(BayerCfaPattern.RGGB) }
    var rawPreviewBmp by remember { mutableStateOf<Bitmap?>(null) }

    val filePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            fileUri = uri
        }
    }

    LaunchedEffect(fileUri) {
        val target = fileUri ?: return@LaunchedEffect
        loading = true
        val loaded = withContext(Dispatchers.IO) {
            val name = queryUriFileName(appContext, target, "工程文件")
            val bytes = runCatching {
                appContext.contentResolver.openInputStream(target)?.use { it.readBytes() }
            }.getOrNull()
            name to bytes
        }
        fileName = loaded.first
        val bytes = loaded.second
        rawBytes = bytes
        if (bytes != null) {
            val lower = fileName.lowercase(Locale.ROOT)
            when {
                AndroidPhotoViewerBridge.isOpenExrBytes(bytes) || lower.endsWith(".exr") ||
                    AndroidPhotoViewerBridge.isPsdOrPsb32BitHdr(bytes) -> {
                    mode = 1
                    isHdr32OrExr = true
                    psdDoc = null
                    hdrExposureEv = 0f
                    val hdrRes = withContext(Dispatchers.Default) {
                        AndroidPhotoViewerBridge.decodeHdrPsdOrOpenExrBitmapV18(bytes, fileName, 0f)
                    }
                    hdrRes.onSuccess { (bmp, summary) ->
                        psdCompositeBmp = bmp
                        hdrSummaryLabel = summary
                    }.onFailure { err ->
                        onNotify("解析高动态影像失败：${err.message}")
                    }
                }
                lower.endsWith(".psd") || lower.endsWith(".psb") || AndroidPhotoViewerBridge.isPsdOrPsbBytes(bytes) -> {
                    mode = 1
                    isHdr32OrExr = false
                    hdrSummaryLabel = ""
                    val parsed = withContext(Dispatchers.Default) { PhotoViewerUltimateEngine.parsePsdDocument(bytes) }
                    psdDoc = parsed
                    if (parsed != null) {
                        psdVisibleIndices = parsed.layers.filter { it.visibleByDefault }.map { it.index }.toSet()
                            .ifEmpty { parsed.layers.map { it.index }.toSet() }
                    } else {
                        onNotify("未能解析该 PSD/PSB 图层文件")
                    }
                }
                lower.endsWith(".dwg") || lower.endsWith(".dxf") || (bytes.size >= 6 && String(bytes, 0, 4, Charsets.US_ASCII) == "AC10") -> {
                    mode = 0
                    val docRes = withContext(Dispatchers.Default) { AndroidPhotoViewerBridge.parseCadDocumentV18(bytes) }
                    val v18Doc = docRes.getOrNull()
                    cadDocV18 = v18Doc
                    cadPt1 = null; cadPt2 = null; cadMeasurement = null
                    if (v18Doc != null && (v18Doc.entities.isNotEmpty() || v18Doc.layers.isNotEmpty())) {
                        val firstLayout = v18Doc.layouts.firstOrNull() ?: "Model"
                        cadActiveLayout = firstLayout
                        val allLayers = v18Doc.layers.map { it.name }.toSet()
                        cadVisibleLayers = allLayers
                        cadScene = AndroidPhotoViewerBridge.buildCadSceneForLayoutV18(v18Doc, firstLayout, allLayers)
                    } else {
                        val parsed = withContext(Dispatchers.Default) { PhotoViewerUltimateEngine.parseCadVectorScene(bytes) }
                        cadScene = parsed
                        if (parsed != null) {
                            cadVisibleLayers = parsed.layers.map { it.name }.toSet()
                        } else {
                            onNotify("未能解析 CAD 几何实体或预览")
                        }
                    }
                }
                else -> {
                    mode = 2
                }
            }
        }
        loading = false
    }

    // Re-render CAD scene when active layout or visible layers change (#10)
    LaunchedEffect(cadDocV18, cadActiveLayout, cadVisibleLayers) {
        val doc = cadDocV18
        if (doc != null) {
            val sceneForLayout = withContext(Dispatchers.Default) {
                AndroidPhotoViewerBridge.buildCadSceneForLayoutV18(doc, cadActiveLayout, cadVisibleLayers)
            }
            cadScene = sceneForLayout
            val bmp = withContext(Dispatchers.Default) {
                if (sceneForLayout.entities.isNotEmpty()) {
                    val buf = PhotoViewerUltimateEngine.renderCadSceneRgba(sceneForLayout, cadVisibleLayers, 1280)
                    StudioBitmapEngine.rgbaBytesToBitmap(buf.rgba, buf.width, buf.height)
                } else null
            }
            cadBitmap = bmp
        } else {
            val sc = cadScene ?: return@LaunchedEffect
            val bmp = withContext(Dispatchers.Default) {
                if (sc.entities.isNotEmpty()) {
                    val buf = PhotoViewerUltimateEngine.renderCadSceneRgba(sc, cadVisibleLayers, 1280)
                    StudioBitmapEngine.rgbaBytesToBitmap(buf.rgba, buf.width, buf.height)
                } else {
                    sc.embeddedPreviewBytes?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }
                }
            }
            cadBitmap = bmp
        }
    }

    // Re-decode 32-bit Float HDR PSD/PSB or EXR when exposure EV slider moves (#7)
    LaunchedEffect(isHdr32OrExr, rawBytes, hdrExposureEv) {
        if (!isHdr32OrExr) return@LaunchedEffect
        val bytes = rawBytes ?: return@LaunchedEffect
        val decoded = withContext(Dispatchers.Default) {
            AndroidPhotoViewerBridge.decodeHdrPsdOrOpenExrBitmapV18(bytes, fileName, hdrExposureEv).getOrNull()
        }
        if (decoded != null) {
            psdCompositeBmp = decoded.first
            hdrSummaryLabel = decoded.second
        }
    }

    // Re-composite standard 8/16-bit PSD when layer visibility toggles change
    LaunchedEffect(isHdr32OrExr, psdDoc, psdVisibleIndices) {
        if (isHdr32OrExr) return@LaunchedEffect
        val doc = psdDoc ?: return@LaunchedEffect
        val bmp = withContext(Dispatchers.Default) {
            val comp = PhotoViewerUltimateEngine.compositePsdLayersRgba(doc, psdVisibleIndices, checkerboardBackdrop = true)
            StudioBitmapEngine.rgbaBytesToBitmap(comp.rgba, comp.width, comp.height)
        }
        psdCompositeBmp = bmp
    }

    // Re-develop 16-bit DNG / RAW when sliders change
    LaunchedEffect(mode, rawBytes, rawExposureEv, rawTempK, rawTint, rawPattern) {
        if (mode != 2) return@LaunchedEffect
        val bytes = rawBytes ?: return@LaunchedEffect
        val bmp = withContext(Dispatchers.Default) {
            val cfaDecoded = PhotoViewerUltimateEngine.tryDecodeUncompressedDngRgba(
                bytes = bytes,
                exposureEv = rawExposureEv,
                temperatureK = rawTempK,
                tint = rawTint
            )
            if (cfaDecoded != null) {
                StudioBitmapEngine.rgbaBytesToBitmap(cfaDecoded.rgba, cfaDecoded.width, cfaDecoded.height)
            } else {
                // Fallback linear WB + EV grading for compressed DNG preview stream
                val base = decodeBytesToBitmapSmart(bytes, fileName, 1400) ?: return@withContext null
                val rgba = StudioBitmapEngine.bitmapToRgbaBytes(base)
                val wb = PhotoViewerUltimateEngine.kelvinToWbMultipliers(rawTempK, rawTint)
                val evGain = 2.0.pow(rawExposureEv.toDouble()).toFloat()
                for (i in 0 until base.width * base.height) {
                    val o = i * 4
                    rgba[o] = ((rgba[o].toInt() and 0xFF) * wb[0] * evGain).roundToInt().coerceIn(0, 255).toByte()
                    rgba[o + 1] = ((rgba[o + 1].toInt() and 0xFF) * wb[1] * evGain).roundToInt().coerceIn(0, 255).toByte()
                    rgba[o + 2] = ((rgba[o + 2].toInt() and 0xFF) * wb[2] * evGain).roundToInt().coerceIn(0, 255).toByte()
                }
                val out = StudioBitmapEngine.rgbaBytesToBitmap(rgba, base.width, base.height)
                base.recycle()
                out
            }
        }
        rawPreviewBmp = bmp
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF0B0E14)) {
            Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("专业工程与分层格式工作台", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                        Text(
                            text = fileName.ifBlank { "支持 CAD (.dwg / .dxf) · PSD 图层 · 16位 DNG 原始显影" },
                            color = Color(0xFF94A3B8),
                            fontSize = 11.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                    OutlinedButton(
                        onClick = { filePicker.launch(arrayOf("*/*")) },
                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                        modifier = Modifier.height(32.dp)
                    ) { Text("打开文件", fontSize = 11.5.sp) }
                    Spacer(Modifier.width(4.dp))
                    TextButton(onClick = onDismiss) { Text("关闭") }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    FilterChip(selected = mode == 0, onClick = { mode = 0 }, label = { Text("CAD 图纸/布局", fontSize = 11.sp) })
                    FilterChip(selected = mode == 1, onClick = { mode = 1 }, label = { Text("PSD/PSB · 高动态 EXR", fontSize = 11.sp) })
                    FilterChip(selected = mode == 2, onClick = { mode = 2 }, label = { Text("16位 DNG 显影", fontSize = 11.sp) })
                }

                if (loading) {
                    Box(modifier = Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator()
                    }
                } else {
                    when (mode) {
                        0 -> {
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(Color(0xFF0B1220))
                                    .border(1.dp, Color(0xFF1E293B), RoundedCornerShape(10.dp))
                                    .onSizeChanged { cadStageSize = it }
                                    .pointerInput(cadMeasureMode, cadScene) {
                                        if (cadMeasureMode && cadScene != null) {
                                            detectTapGestures { pos ->
                                                if (cadPt1 == null || cadPt2 != null) {
                                                    cadPt1 = pos
                                                    cadPt2 = null
                                                    cadMeasurement = null
                                                } else {
                                                    val p1 = cadPt1!!
                                                    cadPt2 = pos
                                                    val sw = max(1, cadStageSize.width).toFloat()
                                                    val sh = max(1, cadStageSize.height).toFloat()
                                                    cadMeasurement = PhotoViewerUltimateEngine.measureCadTwoPoints(
                                                        scene = cadScene!!,
                                                        normX1 = p1.x / sw,
                                                        normY1 = p1.y / sh,
                                                        normX2 = pos.x / sw,
                                                        normY2 = pos.y / sh,
                                                        snapToEndpoints = true
                                                    )
                                                }
                                            }
                                        }
                                    },
                                contentAlignment = Alignment.Center
                            ) {
                                val bmp = cadBitmap
                                if (bmp != null) {
                                    Image(
                                        bitmap = bmp.asImageBitmap(),
                                        contentDescription = "CAD 图纸",
                                        contentScale = ContentScale.Fit,
                                        modifier = Modifier.fillMaxSize()
                                    )
                                    Canvas(modifier = Modifier.fillMaxSize()) {
                                        cadPt1?.let { p1 ->
                                            drawCircle(Color(0xFF38BDF8), radius = 10f, center = p1)
                                            cadPt2?.let { p2 ->
                                                drawCircle(Color(0xFF34D399), radius = 10f, center = p2)
                                                drawLine(Color(0xFF38BDF8), p1, p2, strokeWidth = 3f)
                                            }
                                        }
                                    }
                                    cadMeasurement?.let { m ->
                                        Surface(
                                            color = Color(0xDD0F172A),
                                            shape = RoundedCornerShape(8.dp),
                                            modifier = Modifier.align(Alignment.TopCenter).padding(8.dp)
                                        ) {
                                            Text(
                                                text = String.format(Locale.US, "测距：%.2f · 角度：%.1f° (ΔX=%.2f, ΔY=%.2f)", m.distanceWorld, m.angleDeg, m.dx, m.dy),
                                                color = Color(0xFF38BDF8),
                                                fontSize = 11.5.sp,
                                                fontFamily = FontFamily.Monospace,
                                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp)
                                            )
                                        }
                                    }
                                } else {
                                    Button(onClick = { filePicker.launch(arrayOf("*/*")) }) {
                                        Text("选择 .dwg 或 .dxf 工程图纸")
                                    }
                                }
                            }

                            val sc = cadScene
                            val v18Doc = cadDocV18
                            if (sc != null) {
                                Text(
                                    text = "版本：${sc.formatVersion} · 当前布局：$cadActiveLayout · 可见图元：${sc.entities.size} 个 · 图层：${sc.layers.size} 层",
                                    color = Color(0xFF94A3B8),
                                    fontSize = 11.sp
                                )

                                // Model / Paper-Space Multi-Layout Tabs (#10)
                                if (v18Doc != null && v18Doc.layouts.isNotEmpty()) {
                                    Row(
                                        modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                                        verticalAlignment = Alignment.CenterVertically
                                    ) {
                                        Text("布局空间：", color = Color(0xFFCBD5E1), fontSize = 11.sp)
                                        v18Doc.layouts.forEach { layoutName ->
                                            val countInTab = v18Doc.entities.count { it.layoutName == layoutName }
                                            val displayTab = if (layoutName.equals("Model", ignoreCase = true)) {
                                                "模型空间 ($countInTab)"
                                            } else {
                                                "图纸布局 $layoutName ($countInTab)"
                                            }
                                            FilterChip(
                                                selected = cadActiveLayout == layoutName,
                                                onClick = {
                                                    cadActiveLayout = layoutName
                                                    cadPt1 = null; cadPt2 = null; cadMeasurement = null
                                                },
                                                label = { Text(displayTab, fontSize = 11.sp) }
                                            )
                                        }
                                    }
                                }

                                // Interactive CAD Layer Visibility Manager (#10)
                                Row(
                                    modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    FilterChip(
                                        selected = cadMeasureMode,
                                        onClick = { cadMeasureMode = !cadMeasureMode; cadPt1 = null; cadPt2 = null },
                                        label = { Text(if (cadMeasureMode) "测距中(点两点)" else "两点测距标尺", fontSize = 11.sp) }
                                    )
                                    val allLayerNames = sc.layers.map { it.name }.toSet()
                                    FilterChip(
                                        selected = cadVisibleLayers.size == allLayerNames.size,
                                        onClick = { cadVisibleLayers = allLayerNames },
                                        label = { Text("全部图层", fontSize = 11.sp) }
                                    )
                                    sc.layers.forEach { layer ->
                                        val on = layer.name in cadVisibleLayers
                                        FilterChip(
                                            selected = on,
                                            onClick = {
                                                cadVisibleLayers = if (on && cadVisibleLayers.size > 1) {
                                                    cadVisibleLayers - layer.name
                                                } else {
                                                    cadVisibleLayers + layer.name
                                                }
                                            },
                                            label = {
                                                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                                                    Box(
                                                        modifier = Modifier
                                                            .size(8.dp)
                                                            .clip(CircleShape)
                                                            .background(
                                                                Color(
                                                                    layer.colorRgb.getOrElse(0) { 200 },
                                                                    layer.colorRgb.getOrElse(1) { 220 },
                                                                    layer.colorRgb.getOrElse(2) { 255 }
                                                                )
                                                            )
                                                    )
                                                    Text("${layer.name}(${layer.entityCount})", fontSize = 11.sp)
                                                }
                                            }
                                        )
                                    }
                                }

                                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                                    OutlinedButton(
                                        enabled = cadBitmap != null,
                                        onClick = {
                                            val b = cadBitmap ?: return@OutlinedButton
                                            onSendToViewer(b.copy(Bitmap.Config.ARGB_8888, false), fileName.ifBlank { "CAD图纸.png" })
                                        },
                                        modifier = Modifier.weight(1f)
                                    ) { Text("送入画布", fontSize = 11.5.sp) }
                                    Button(
                                        enabled = cadBitmap != null,
                                        onClick = {
                                            val b = cadBitmap ?: return@Button
                                            scope.launch {
                                                val png = withContext(Dispatchers.IO) { StudioBitmapEngine.encodeBitmapBytes(b, ExportImageFormat.PNG, 100) }
                                                val fn = "PinShot_CAD_${System.currentTimeMillis() / 1000}.png"
                                                val res = withContext(Dispatchers.IO) { StudioBitmapEngine.saveImageToGallery(appContext, png, fn, "image/png") }
                                                onNotify(if (res.isSuccess) "CAD 图纸已导出至相册：$fn" else "导出失败")
                                            }
                                        },
                                        modifier = Modifier.weight(1f)
                                    ) { Text("导出 PNG", fontSize = 11.5.sp) }
                                }

                                if (v18Doc != null) {
                                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                                        OutlinedButton(
                                            onClick = {
                                                scope.launch {
                                                    val res = withContext(Dispatchers.IO) {
                                                        AndroidPhotoViewerBridge.exportCadVectorSvgToDownloadsV18(
                                                            context = appContext,
                                                            doc = v18Doc,
                                                            activeLayout = cadActiveLayout,
                                                            visibleLayers = cadVisibleLayers,
                                                            baseName = fileName.ifBlank { "PinShot_CAD" }
                                                        )
                                                    }
                                                    res.onSuccess { fn -> onNotify("已导出无损矢量 SVG 至下载目录：$fn") }
                                                        .onFailure { err -> onNotify("导出矢量 SVG 失败：${err.message}") }
                                                }
                                            },
                                            modifier = Modifier.weight(1f)
                                        ) { Text("导出无损矢量 SVG", fontSize = 11.5.sp) }
                                        OutlinedButton(
                                            onClick = {
                                                scope.launch {
                                                    val res = withContext(Dispatchers.IO) {
                                                        AndroidPhotoViewerBridge.exportCadVectorPdfToDownloadsV18(
                                                            context = appContext,
                                                            doc = v18Doc,
                                                            activeLayout = cadActiveLayout,
                                                            visibleLayers = cadVisibleLayers,
                                                            baseName = fileName.ifBlank { "PinShot_CAD" }
                                                        )
                                                    }
                                                    res.onSuccess { fn -> onNotify("已导出无损矢量 PDF 至下载目录：$fn") }
                                                        .onFailure { err -> onNotify("导出矢量 PDF 失败：${err.message}") }
                                                }
                                            },
                                            modifier = Modifier.weight(1f)
                                        ) { Text("导出无损矢量 PDF", fontSize = 11.5.sp) }
                                    }
                                }
                            }
                        }

                        1 -> {
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(Color(0xFF141A26))
                                    .border(1.dp, Color(0xFF222D40), RoundedCornerShape(10.dp)),
                                contentAlignment = Alignment.Center
                            ) {
                                val bmp = psdCompositeBmp
                                if (bmp != null) {
                                    Image(
                                        bitmap = bmp.asImageBitmap(),
                                        contentDescription = "PSD / HDR 预览",
                                        contentScale = ContentScale.Fit,
                                        modifier = Modifier.fillMaxSize()
                                    )
                                } else {
                                    Button(onClick = { filePicker.launch(arrayOf("*/*")) }) {
                                        Text("选择 .psd / .psb 或 .exr 高动态影像")
                                    }
                                }
                            }

                            if (isHdr32OrExr) {
                                Text(
                                    text = hdrSummaryLabel.ifBlank { "32 位浮点高动态影像 · ACES 电影级色调映射" },
                                    color = Color(0xFF38BDF8),
                                    fontSize = 11.5.sp
                                )
                                Text(
                                    text = String.format(Locale.US, "高动态曝光增益：%+.2f EV", hdrExposureEv),
                                    color = Color(0xFFCBD5E1),
                                    fontSize = 11.5.sp
                                )
                                Slider(
                                    value = hdrExposureEv,
                                    onValueChange = { hdrExposureEv = it },
                                    valueRange = -4f..4f
                                )
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                                    OutlinedButton(
                                        enabled = psdCompositeBmp != null,
                                        onClick = {
                                            val b = psdCompositeBmp ?: return@OutlinedButton
                                            onSendToViewer(b.copy(Bitmap.Config.ARGB_8888, false), fileName.ifBlank { "HDR影像.png" })
                                        },
                                        modifier = Modifier.weight(1f)
                                    ) { Text("送入看图画布") }
                                    Button(
                                        enabled = psdCompositeBmp != null,
                                        onClick = {
                                            val b = psdCompositeBmp ?: return@Button
                                            scope.launch {
                                                val png = withContext(Dispatchers.IO) { StudioBitmapEngine.encodeBitmapBytes(b, ExportImageFormat.PNG, 100) }
                                                val fn = "PinShot_HDR_${System.currentTimeMillis() / 1000}.png"
                                                val res = withContext(Dispatchers.IO) { StudioBitmapEngine.saveImageToGallery(appContext, png, fn, "image/png") }
                                                onNotify(if (res.isSuccess) "高动态显影成品已保存至相册：$fn" else "保存失败")
                                            }
                                        },
                                        modifier = Modifier.weight(1f)
                                    ) { Text("导出无损 PNG") }
                                }
                            }

                            val doc = psdDoc
                            if (doc != null) {
                                Text(
                                    text = "画布 ${doc.canvasWidth}×${doc.canvasHeight} · ${doc.bitDepth}位 · 共 ${doc.layers.size} 个图层",
                                    color = Color(0xFF94A3B8),
                                    fontSize = 11.sp
                                )
                                Column(
                                    modifier = Modifier
                                        .height(170.dp)
                                        .fillMaxWidth()
                                        .verticalScroll(rememberScrollState()),
                                    verticalArrangement = Arrangement.spacedBy(4.dp)
                                ) {
                                    doc.layers.asReversed().forEach { layer ->
                                        val checked = layer.index in psdVisibleIndices
                                        Surface(
                                            shape = RoundedCornerShape(8.dp),
                                            color = Color(0xFF141A26),
                                            border = BorderStroke(1.dp, Color(0xFF222D40))
                                        ) {
                                            Row(
                                                modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp),
                                                verticalAlignment = Alignment.CenterVertically,
                                                horizontalArrangement = Arrangement.spacedBy(6.dp)
                                            ) {
                                                Checkbox(
                                                    checked = checked,
                                                    onCheckedChange = { on ->
                                                        psdVisibleIndices = if (on) psdVisibleIndices + layer.index else psdVisibleIndices - layer.index
                                                    }
                                                )
                                                Column(modifier = Modifier.weight(1f)) {
                                                    Text(layer.name, color = Color.White, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                                    Text(
                                                        "${layer.width}×${layer.height} · 不透明度 ${(layer.opacity * 100) / 255}%",
                                                        color = Color(0xFF94A3B8),
                                                        fontSize = 10.sp
                                                    )
                                                }
                                                OutlinedButton(
                                                    onClick = {
                                                        scope.launch {
                                                            val saved = withContext(Dispatchers.IO) {
                                                                val single = PhotoViewerUltimateEngine.extractSinglePsdLayerRgba(doc, layer.index, cropToLayerBounds = true)
                                                                    ?: return@withContext Result.failure<String>(IllegalStateException("该图层为空"))
                                                                val pngBytes = PhotoViewerUltimateEngine.encodeRgbaToPngBytes(single.rgba, single.width, single.height)
                                                                val safeLayer = layer.name.replace(Regex("""[\\/:*?"<>|]"""), "_").ifBlank { "Layer${layer.index + 1}" }
                                                                val fn = "PinShot_PSD_${safeLayer}_${System.currentTimeMillis() / 1000}.png"
                                                                StudioBitmapEngine.saveImageToGallery(appContext, pngBytes, fn, "image/png").map { fn }
                                                            }
                                                            saved.onSuccess { fn -> onNotify("已单独导出透明图层 PNG：$fn") }
                                                                .onFailure { err -> onNotify("导出单层失败：${err.message}") }
                                                        }
                                                    },
                                                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                                                    modifier = Modifier.height(28.dp)
                                                ) { Text("导单层PNG", fontSize = 10.5.sp) }
                                            }
                                        }
                                    }
                                }
                                Button(
                                    enabled = psdCompositeBmp != null,
                                    onClick = {
                                        val b = psdCompositeBmp ?: return@Button
                                        onSendToViewer(b.copy(Bitmap.Config.ARGB_8888, false), fileName.ifBlank { "PSD合成.png" })
                                    },
                                    modifier = Modifier.fillMaxWidth()
                                ) { Text("应用当前可见图层合成结果到看图") }
                            }
                        }

                        2 -> {
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(Color(0xFF141A26))
                                    .border(1.dp, Color(0xFF222D40), RoundedCornerShape(10.dp)),
                                contentAlignment = Alignment.Center
                            ) {
                                val bmp = rawPreviewBmp
                                if (bmp != null) {
                                    Image(
                                        bitmap = bmp.asImageBitmap(),
                                        contentDescription = "DNG 显影预览",
                                        contentScale = ContentScale.Fit,
                                        modifier = Modifier.fillMaxSize()
                                    )
                                } else {
                                    Button(onClick = { filePicker.launch(arrayOf("image/x-adobe-dng", "*/*")) }) {
                                        Text("选择 16位 .dng 原始底片")
                                    }
                                }
                            }

                            if (rawBytes != null) {
                                Text(
                                    String.format(Locale.US, "曝光补偿：%+.1f EV · 色温：%d K · 色调：%+.0f", rawExposureEv, rawTempK.roundToInt(), rawTint),
                                    color = Color(0xFFCBD5E1),
                                    fontSize = 11.5.sp
                                )
                                Slider(value = rawExposureEv, onValueChange = { rawExposureEv = it }, valueRange = -3f..3f)
                                Slider(value = rawTempK, onValueChange = { rawTempK = it }, valueRange = 2400f..9500f)
                                Slider(value = rawTint, onValueChange = { rawTint = it }, valueRange = -60f..60f)
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                                    OutlinedButton(
                                        enabled = rawPreviewBmp != null,
                                        onClick = {
                                            val b = rawPreviewBmp ?: return@OutlinedButton
                                            onSendToViewer(b.copy(Bitmap.Config.ARGB_8888, false), fileName.ifBlank { "RAW显影.png" })
                                        },
                                        modifier = Modifier.weight(1f)
                                    ) { Text("送入看图画布") }
                                    Button(
                                        enabled = rawPreviewBmp != null,
                                        onClick = {
                                            val b = rawPreviewBmp ?: return@Button
                                            scope.launch {
                                                val png = withContext(Dispatchers.IO) { StudioBitmapEngine.encodeBitmapBytes(b, ExportImageFormat.PNG, 100) }
                                                val fn = "PinShot_RAW_${System.currentTimeMillis() / 1000}.png"
                                                val res = withContext(Dispatchers.IO) { StudioBitmapEngine.saveImageToGallery(appContext, png, fn, "image/png") }
                                                onNotify(if (res.isSuccess) "16位显影成品已保存至相册：$fn" else "保存失败")
                                            }
                                        },
                                        modifier = Modifier.weight(1f)
                                    ) { Text("导出无损 PNG") }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ============================================================================
// 6. Multi-Page TIFF, Multi-Size .ico/.cur & Animated HEIC/AVIF Unpacker + ICO Packer (#5)
// ============================================================================

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MobileMultiFrameContainerUnpackDialog(
    initialUri: Uri? = null,
    activeBitmapForIcoPack: Bitmap? = null,
    onSendFrameToViewer: (Bitmap, String) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var targetUri by remember(initialUri) { mutableStateOf(initialUri) }
    var fileName by remember { mutableStateOf("") }
    var unpackResult by remember { mutableStateOf<MultiFrameUnpackResult?>(null) }
    var frameBitmaps by remember { mutableStateOf<List<Bitmap>>(emptyList()) }
    var selectedIdx by remember { mutableIntStateOf(0) }
    var loading by remember { mutableStateOf(false) }
    var errorMsg by remember { mutableStateOf("") }
    var icoSelectedSizes by remember { mutableStateOf(setOf(16, 32, 48, 64, 128, 256)) }

    val containerPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            runCatching {
                appContext.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            targetUri = uri
        }
    }

    LaunchedEffect(targetUri) {
        val u = targetUri ?: return@LaunchedEffect
        loading = true
        errorMsg = ""
        val loaded = withContext(Dispatchers.IO) {
            val name = queryUriFileName(appContext, u, "多帧图像")
            name to AndroidPhotoViewerBridge.unpackMultiFrameFromUri(appContext, u, name)
        }
        fileName = loaded.first
        loading = false
        loaded.second.onSuccess { (unpack, bitmaps) ->
            unpackResult = unpack
            frameBitmaps = bitmaps
            selectedIdx = 0
        }.onFailure { err ->
            unpackResult = null
            frameBitmaps = emptyList()
            errorMsg = err.message ?: "无法拆解该多帧/多页文件"
        }
    }

    val activeLayer: MultiFrameLayer? = unpackResult?.frames?.getOrNull(selectedIdx)
    val activeFrameBmp: Bitmap? = frameBitmaps.getOrNull(selectedIdx)

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = StudioPalette.Canvas) {
            Column(
                modifier = Modifier.fillMaxSize().padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = unpackResult?.containerLabel ?: "多页 TIFF · 多尺寸 ICO/CUR · 动态 HEIC/AVIF 拆帧",
                            color = StudioPalette.TextPrimary,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.5.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                        Text(
                            text = if (activeLayer != null) {
                                "${activeLayer.label} · ${activeLayer.width}×${activeLayer.height} · ${activeLayer.bitDepth}bit" +
                                    if (activeLayer.hotspotX > 0 || activeLayer.hotspotY > 0) " · 热点(${activeLayer.hotspotX},${activeLayer.hotspotY})" else ""
                            } else {
                                "支持拆解多页 .tiff、多尺寸 .ico/.cur 图标光标、动态 .heic/.avif 与 .apng，并支持一键打包多尺寸 .ico"
                            },
                            color = StudioPalette.TextMuted,
                            fontSize = 11.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                    OutlinedButton(
                        onClick = {
                            containerPicker.launch(
                                arrayOf("image/tiff", "image/x-icon", "image/heic", "image/avif", "image/png", "*/*")
                            )
                        },
                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                        modifier = Modifier.height(32.dp)
                    ) { Text("选文件", fontSize = 11.5.sp) }
                    Spacer(Modifier.width(4.dp))
                    TextButton(onClick = onDismiss) { Text("关闭") }
                }

                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(StudioPalette.Stage)
                        .border(1.dp, StudioPalette.BorderSubtle, RoundedCornerShape(10.dp)),
                    contentAlignment = Alignment.Center
                ) {
                    when {
                        loading -> CircularProgressIndicator(modifier = Modifier.size(28.dp), strokeWidth = 2.5.dp)
                        activeFrameBmp != null -> {
                            Image(
                                bitmap = activeFrameBmp.asImageBitmap(),
                                contentDescription = activeLayer?.label ?: "帧预览",
                                contentScale = ContentScale.Fit,
                                modifier = Modifier.fillMaxSize().padding(12.dp)
                            )
                        }
                        errorMsg.isNotBlank() -> {
                            Column(
                                horizontalAlignment = Alignment.CenterHorizontally,
                                verticalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier.padding(16.dp)
                            ) {
                                Text(errorMsg, color = StudioPalette.Danger, fontSize = 12.5.sp)
                                Button(onClick = { containerPicker.launch(arrayOf("*/*")) }) {
                                    Text("选择多页 TIFF / ICO / CUR / 动态 HEIC·AVIF")
                                }
                            }
                        }
                        else -> {
                            Button(onClick = { containerPicker.launch(arrayOf("*/*")) }) {
                                Text("打开多页 TIFF / 多尺寸 ICO·CUR / 动态 HEIC·AVIF")
                            }
                        }
                    }
                }

                val unpack = unpackResult
                if (unpack != null && unpack.frames.isNotEmpty()) {
                    Row(
                        modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        unpack.frames.forEachIndexed { idx, layer ->
                            FilterChip(
                                selected = idx == selectedIdx,
                                onClick = { selectedIdx = idx },
                                label = { Text("#${idx + 1} ${layer.width}×${layer.height}", fontSize = 11.sp) }
                            )
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                        OutlinedButton(
                            enabled = activeFrameBmp != null,
                            onClick = {
                                val bmp = activeFrameBmp ?: return@OutlinedButton
                                onSendFrameToViewer(bmp.copy(Bitmap.Config.ARGB_8888, false), activeLayer?.label ?: fileName)
                            },
                            modifier = Modifier.weight(1f)
                        ) { Text("送入画布", fontSize = 11.5.sp) }

                        OutlinedButton(
                            enabled = activeLayer != null,
                            onClick = {
                                val layer = activeLayer ?: return@OutlinedButton
                                scope.launch {
                                    val res = withContext(Dispatchers.IO) {
                                        AndroidPhotoViewerBridge.exportSingleUnpackedFrameToGallery(
                                            appContext,
                                            layer,
                                            fileName.substringBeforeLast('.').ifBlank { "PinShot_Layer" }
                                        )
                                    }
                                    res.onSuccess { fn -> onNotify("已导出当前帧/图层至相册：$fn") }
                                        .onFailure { err -> onNotify("导出失败：${err.message}") }
                                }
                            },
                            modifier = Modifier.weight(1f)
                        ) { Text("存当前帧", fontSize = 11.5.sp) }

                        Button(
                            onClick = {
                                scope.launch {
                                    val batch = withContext(Dispatchers.IO) {
                                        AndroidPhotoViewerBridge.exportAllUnpackedFramesToGallery(
                                            appContext,
                                            unpack,
                                            fileName.substringBeforeLast('.').ifBlank { "PinShot_Unpack" }
                                        )
                                    }
                                    onNotify(batch.summaryMessage)
                                }
                            },
                            modifier = Modifier.weight(1.15f)
                        ) { Text("全部导出(${unpack.frames.size})", fontSize = 11.5.sp) }
                    }
                }

                // Companion Multi-Size .ico Packer right alongside Unpacker (#5)
                val packSourceBmp = activeFrameBmp ?: activeBitmapForIcoPack
                if (packSourceBmp != null) {
                    Surface(
                        shape = RoundedCornerShape(10.dp),
                        color = StudioPalette.Card,
                        border = BorderStroke(1.dp, StudioPalette.BorderSubtle),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text("由当前画面打包生成标准多尺寸 .ico 图标", color = StudioPalette.TextSecondary, fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold)
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                listOf(16, 32, 48, 64, 128, 256).forEach { sz ->
                                    val on = sz in icoSelectedSizes
                                    FilterChip(
                                        selected = on,
                                        onClick = {
                                            icoSelectedSizes = if (on && icoSelectedSizes.size > 1) icoSelectedSizes - sz else icoSelectedSizes + sz
                                        },
                                        label = { Text("${sz}px", fontSize = 10.5.sp) }
                                    )
                                }
                            }
                            OutlinedButton(
                                onClick = {
                                    scope.launch {
                                        val res = withContext(Dispatchers.IO) {
                                            AndroidPhotoViewerBridge.exportMultiSizeIcoFromBitmapV18(
                                                appContext,
                                                packSourceBmp,
                                                icoSelectedSizes.sorted()
                                            )
                                        }
                                        res.onSuccess { fn -> onNotify("已生成多尺寸 ICO 图标至下载目录：$fn") }
                                            .onFailure { err -> onNotify("打包 ICO 失败：${err.message}") }
                                    }
                                },
                                modifier = Modifier.fillMaxWidth()
                            ) { Text("打包导出多尺寸 .ico (${icoSelectedSizes.size} 层)", fontSize = 11.5.sp) }
                        }
                    }
                }
            }
        }
    }
}
