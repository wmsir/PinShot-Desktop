package cn.fwpt.pinshot.mobile.ui

import android.Manifest
import android.app.WallpaperManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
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
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.outlined.StarBorder
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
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
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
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
import androidx.core.content.ContextCompat
import cn.fwpt.pinshot.mobile.core.AndroidBatchMode
import cn.fwpt.pinshot.mobile.core.AndroidPhotoViewerBridge
import cn.fwpt.pinshot.mobile.core.AnimatedGifSequence
import cn.fwpt.pinshot.mobile.core.CollageTemplateId
import cn.fwpt.pinshot.mobile.core.CutoutBackdropPreset
import cn.fwpt.pinshot.mobile.core.DuplicateCluster
import cn.fwpt.pinshot.mobile.core.EraserBrushStroke
import cn.fwpt.pinshot.mobile.core.ExportImageFormat
import cn.fwpt.pinshot.mobile.core.GpsLocationCluster
import cn.fwpt.pinshot.mobile.core.IdPhotoPreset
import cn.fwpt.pinshot.mobile.core.NormalizedBrushPoint
import cn.fwpt.pinshot.mobile.core.PhotoColorTag
import cn.fwpt.pinshot.mobile.core.PhotoExifInfo
import cn.fwpt.pinshot.mobile.core.PhotoHistogram
import cn.fwpt.pinshot.mobile.core.PhotoViewerAlbumItem
import cn.fwpt.pinshot.mobile.core.PhotoViewerAlgorithms
import cn.fwpt.pinshot.mobile.core.SlideshowTransitionStyle
import cn.fwpt.pinshot.mobile.core.StudioBitmapEngine
import cn.fwpt.pinshot.mobile.core.StudioRepository
import cn.fwpt.pinshot.mobile.core.PhotoUltimateV17Engine
import cn.fwpt.pinshot.mobile.core.ViewerBackdropMode
import cn.fwpt.pinshot.mobile.core.ViewerSortField
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import kotlin.math.max
import kotlin.math.min

private enum class MobileViewerSubMode {
    SINGLE,
    GALLERY
}

private enum class MobileViewerSheet {
    NONE,
    INFO_EXIF,
    VISION_AI_STUDIO,
    CUTOUT_ID,
    MAGIC_ERASER,
    BATCH_TOOLKIT,
    DUPLICATES,
    PRINT_SHEET,
    RATING_TAG,
    ARCHIVE_READER,
    GIF_GRID_COLLAGE,
    MULTI_COMPARE,
    SLIDESHOW_SETTINGS,
    CAD_PSD_RAW,
    MULTI_FRAME_UNPACK,
    ULTIMATE_V17_TOOLKIT
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PhotoViewerScreen(
    studioRepo: StudioRepository,
    standaloneMode: Boolean,
    initialUri: Uri?,
    initialIsPdf: Boolean,
    onExitStandaloneToMain: () -> Unit,
    onOpenInAnnotateStudio: (Bitmap, String) -> Unit,
    onOpenInProPhotoEditor: (Bitmap, String) -> Unit,
    onOpenOcrTool: (Bitmap) -> Unit,
    onOpenQrTool: (Bitmap) -> Unit,
    onOpenSplitCompare: (List<File>) -> Unit,
    onCopyText: (String, String) -> Unit,
    onNotify: (String) -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val prefs = remember { appContext.getSharedPreferences("pinshot_photo_viewer_v1", Context.MODE_PRIVATE) }
    val scope = rememberCoroutineScope()

    var subMode by remember { mutableStateOf(MobileViewerSubMode.SINGLE) }
    var albumItems by remember { mutableStateOf<List<PhotoViewerAlbumItem>>(emptyList()) }
    var openTabs by remember { mutableStateOf<List<PhotoViewerAlbumItem>>(emptyList()) }
    var activeItem by remember { mutableStateOf<PhotoViewerAlbumItem?>(null) }
    var favoriteUris by remember {
        mutableStateOf(prefs.getStringSet("favorite_uris", emptySet())?.toSet() ?: emptySet())
    }

    // Active loaded media state
    var activeBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var activeExif by remember { mutableStateOf(PhotoExifInfo()) }
    var activeHistogram by remember { mutableStateOf<PhotoHistogram?>(null) }
    var loading by remember { mutableStateOf(false) }

    // GIF animation state
    var gifSeq by remember { mutableStateOf<AnimatedGifSequence?>(null) }
    var gifPlaying by remember { mutableStateOf(true) }
    var gifFrameIdx by remember { mutableIntStateOf(0) }
    var gifSpeed by remember { mutableFloatStateOf(1.0f) }

    // PDF reader state
    var pdfPageCount by remember { mutableIntStateOf(0) }
    var pdfPageIdx by remember { mutableIntStateOf(0) }

    // Zoom, Pan, Rotation, Flip, Backdrop (defaults to FOLLOW_APP unified studio theme), Slideshow, Eyedropper
    var zoomScale by remember { mutableFloatStateOf(1f) }
    var offsetX by remember { mutableFloatStateOf(0f) }
    var offsetY by remember { mutableFloatStateOf(0f) }
    var rotationDeg by remember { mutableIntStateOf(0) }
    var flipH by remember { mutableStateOf(false) }
    var backdrop by remember {
        mutableStateOf(
            ViewerBackdropMode.fromPersistedName(
                prefs.getString(ViewerBackdropMode.PREF_KEY_V2, null)
            )
        )
    }

    fun updateBackdropMode(next: ViewerBackdropMode) {
        backdrop = next
        prefs.edit().putString(ViewerBackdropMode.PREF_KEY_V2, next.name).apply()
    }
    var showFilmstrip by remember { mutableStateOf(true) }
    var fullscreenChromeHidden by remember { mutableStateOf(false) }
    var slideshowActive by remember { mutableStateOf(false) }
    var slideshowSec by remember { mutableIntStateOf(3) }
    var slideshowTransition by remember { mutableStateOf(SlideshowTransitionStyle.FADE) }
    var slideshowBgmUri by remember { mutableStateOf<Uri?>(null) }
    var slideshowBgmName by remember { mutableStateOf("") }
    var slideshowBgmVol by remember { mutableFloatStateOf(0.75f) }
    var pendingSpecialUri by remember { mutableStateOf<Uri?>(null) }
    var pendingProFormatMode by remember { mutableIntStateOf(0) }
    var pendingGifStudioTab by remember { mutableIntStateOf(0) }
    var eyedropperMode by remember { mutableStateOf(false) }
    var pickedColorText by remember { mutableStateOf("") }
    var stageSize by remember { mutableStateOf(IntSize(1, 1)) }

    // Gallery filter, star ratings, color tags, EXIF GPS location clusters & multi-select
    var gallerySearch by remember { mutableStateOf("") }
    var galleryBucket by remember { mutableStateOf("全部") }
    var gallerySort by remember { mutableStateOf(ViewerSortField.MODIFIED) }
    var galleryAsc by remember { mutableStateOf(false) }
    var galleryFavOnly by remember { mutableStateOf(false) }
    var galleryMinStars by remember { mutableIntStateOf(0) }
    var galleryColorTag by remember { mutableStateOf(PhotoColorTag.NONE) }
    var galleryGpsClusterId by remember { mutableStateOf("") }
    var starRatings by remember { mutableStateOf(AndroidPhotoViewerBridge.loadStarRatings(prefs)) }
    var colorTags by remember { mutableStateOf(AndroidPhotoViewerBridge.loadColorTags(prefs)) }
    var gpsClusters by remember { mutableStateOf<List<GpsLocationCluster>>(emptyList()) }
    var selectedUris by remember { mutableStateOf<Set<String>>(emptySet()) }

    // Active modal sheet
    var activeSheet by remember { mutableStateOf(MobileViewerSheet.NONE) }
    var dupClusters by remember { mutableStateOf<List<DuplicateCluster>>(emptyList()) }
    var dupScanning by remember { mutableStateOf(false) }
    var dupMaxHamming by remember { mutableIntStateOf(6) }
    var dupSelectedForDelete by remember { mutableStateOf<Set<String>>(emptySet()) }

    // Thumbnail micro-cache for filmstrip & gallery
    val thumbCache = remember { object : LinkedHashMap<String, Bitmap>(64, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Bitmap>?): Boolean = size > 72
    } }

    LaunchedEffect(albumItems) {
        if (albumItems.isNotEmpty()) {
            val clusters = withContext(Dispatchers.IO) {
                AndroidPhotoViewerBridge.indexAlbumGpsClusters(appContext, albumItems)
            }
            gpsClusters = clusters
            if (galleryGpsClusterId.isNotEmpty() && clusters.none { it.clusterId == galleryGpsClusterId }) {
                galleryGpsClusterId = ""
            }
        } else {
            gpsClusters = emptyList()
        }
    }

    val activeGpsFilterUris = remember(gpsClusters, galleryGpsClusterId) {
        if (galleryGpsClusterId.isBlank()) null
        else gpsClusters.firstOrNull { it.clusterId == galleryGpsClusterId }?.uriStrings
    }

    val filteredAlbum = remember(
        albumItems,
        gallerySort,
        galleryAsc,
        gallerySearch,
        galleryBucket,
        galleryFavOnly,
        favoriteUris,
        galleryMinStars,
        starRatings,
        galleryColorTag,
        colorTags,
        activeGpsFilterUris
    ) {
        PhotoViewerAlgorithms.sortAndFilterAlbum(
            items = albumItems,
            sortField = gallerySort,
            ascending = galleryAsc,
            query = gallerySearch,
            bucketFilter = galleryBucket,
            favoritesOnly = galleryFavOnly,
            favoriteUris = favoriteUris,
            minStarRating = galleryMinStars,
            ratingsByUri = starRatings,
            colorTagFilter = galleryColorTag,
            colorTagsByUri = colorTags,
            gpsClusterUris = activeGpsFilterUris
        )
    }

    val buckets = remember(albumItems) {
        listOf("全部") + albumItems.map { it.bucketName }.distinct().sorted()
    }

    fun setPhotoStarRating(uriStr: String, stars: Int) {
        val clamped = stars.coerceIn(0, 5)
        val next = LinkedHashMap(starRatings)
        if (clamped == 0) next.remove(uriStr) else next[uriStr] = clamped
        starRatings = next
        AndroidPhotoViewerBridge.saveStarRatings(prefs, next)
    }

    fun setPhotoColorTag(uriStr: String, tag: PhotoColorTag) {
        val next = LinkedHashMap(colorTags)
        if (tag == PhotoColorTag.NONE) next.remove(uriStr) else next[uriStr] = tag
        colorTags = next
        AndroidPhotoViewerBridge.saveColorTags(prefs, next)
    }

    fun cyclePhotoColorTag(uriStr: String) {
        val entries = PhotoColorTag.entries
        val cur = colorTags[uriStr] ?: PhotoColorTag.NONE
        val nextTag = entries[(entries.indexOf(cur) + 1) % entries.size]
        setPhotoColorTag(uriStr, nextTag)
    }

    fun toggleFavorite(uriStr: String) {
        val next = if (uriStr in favoriteUris) favoriteUris - uriStr else favoriteUris + uriStr
        favoriteUris = next
        prefs.edit().putStringSet("favorite_uris", next).apply()
        onNotify(if (uriStr in next) "已加入极速看图收藏夹" else "已移出收藏夹")
    }

    fun resetTransform() {
        zoomScale = 1f
        offsetX = 0f
        offsetY = 0f
        rotationDeg = 0
        flipH = false
        pickedColorText = ""
    }

    fun openAlbumItem(item: PhotoViewerAlbumItem) {
        activeItem = item
        if (openTabs.none { it.uriString == item.uriString }) {
            openTabs = (openTabs + item).takeLast(12)
        }
        subMode = MobileViewerSubMode.SINGLE
        resetTransform()
        gifSeq = null
        gifFrameIdx = 0
        gifPlaying = true
        pdfPageCount = 0
        pdfPageIdx = 0
        activeExif = PhotoExifInfo()
        activeHistogram = null
        loading = true

        scope.launch {
            val uri = Uri.parse(item.uriString)
            if (item.isPdf || item.formatLabel.equals("PDF", ignoreCase = true)) {
                val pages = withContext(Dispatchers.IO) { AndroidPhotoViewerBridge.getPdfPageCount(appContext, uri) }
                pdfPageCount = max(1, pages)
                val firstPage = withContext(Dispatchers.IO) { AndroidPhotoViewerBridge.renderPdfPageBitmap(appContext, uri, 0) }
                activeBitmap = firstPage
                loading = false
                if (firstPage == null) onNotify("无法渲染该 PDF 页面")
            } else {
                val loaded = withContext(Dispatchers.IO) {
                    val fmtUpper = item.formatLabel.uppercase()
                    val anim = if (fmtUpper in setOf("GIF", "WEBP", "TIF", "TIFF", "ICO", "CUR", "HEIC", "HEIF", "AVIF", "PNG", "APNG")) {
                        AndroidPhotoViewerBridge.decodeAnimatedImageFrames(appContext, uri)
                    } else null
                    val rawBmp = StudioBitmapEngine.loadBitmapFromUri(appContext, uri, 2400)
                        ?: anim?.frames?.firstOrNull()
                        ?: runCatching {
                            val bytes = appContext.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                            if (bytes != null) {
                                AndroidPhotoViewerBridge.decodeHdrPsdOrOpenExrBitmapV18(bytes, item.displayName, 0f).getOrNull()?.first
                                    ?: AndroidPhotoViewerBridge.unpackMultiFrameContainerBytes(bytes, item.displayName).getOrNull()
                                        ?.frames?.firstOrNull()?.let { f -> StudioBitmapEngine.rgbaBytesToBitmap(f.rgba, f.width, f.height) }
                            } else null
                        }.getOrNull()
                    val exif = AndroidPhotoViewerBridge.readExifFromUri(appContext, uri)
                    val hist = rawBmp?.let {
                        val rgba = StudioBitmapEngine.bitmapToRgbaBytes(
                            if (max(it.width, it.height) > 480) Bitmap.createScaledBitmap(it, 320, max(1, (it.height * 320f / max(1, it.width)).toInt()), true) else it
                        )
                        PhotoViewerAlgorithms.computeHistogramFromRgba(rgba, if (max(it.width, it.height) > 480) 320 else it.width, if (max(it.width, it.height) > 480) max(1, (it.height * 320f / max(1, it.width)).toInt()) else it.height)
                    }
                    Triple(rawBmp, exif, Pair(anim, hist))
                }
                activeBitmap = loaded.first
                activeExif = loaded.second
                gifSeq = loaded.third.first
                activeHistogram = loaded.third.second
                loading = false
                if (loaded.first == null) onNotify("无法解码所选图片文件")
            }
        }
    }

    fun scanDeviceAlbumNow() {
        scope.launch {
            val scanned = withContext(Dispatchers.IO) { AndroidPhotoViewerBridge.scanDeviceAlbums(appContext) }
            albumItems = scanned
            if (activeItem == null && scanned.isNotEmpty() && initialUri == null) {
                openAlbumItem(scanned.first())
            }
        }
    }

    val imagePermLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        if (granted) {
            scanDeviceAlbumNow()
        } else {
            onNotify("未授予相册权限，仍可点击「打开图片/PDF」手动浏览任意文件")
        }
    }

    val openDocPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            runCatching {
                appContext.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val mime = appContext.contentResolver.getType(uri).orEmpty()
            val name = uri.lastPathSegment?.substringAfterLast('/')?.ifBlank { "文件" } ?: "文件"
            val lower = name.lowercase()
            when {
                lower.endsWith(".zip") || lower.endsWith(".cbz") || mime.contains("zip", ignoreCase = true) -> {
                    pendingSpecialUri = uri
                    activeSheet = MobileViewerSheet.ARCHIVE_READER
                }
                lower.endsWith(".dwg") || lower.endsWith(".dxf") -> {
                    pendingSpecialUri = uri
                    pendingProFormatMode = 0
                    activeSheet = MobileViewerSheet.CAD_PSD_RAW
                }
                lower.endsWith(".psd") || lower.endsWith(".psb") || lower.endsWith(".exr") -> {
                    pendingSpecialUri = uri
                    pendingProFormatMode = 1
                    activeSheet = MobileViewerSheet.CAD_PSD_RAW
                }
                lower.endsWith(".ico") || lower.endsWith(".cur") -> {
                    pendingSpecialUri = uri
                    activeSheet = MobileViewerSheet.MULTI_FRAME_UNPACK
                }
                lower.endsWith(".dng") -> {
                    pendingSpecialUri = uri
                    pendingProFormatMode = 2
                    activeSheet = MobileViewerSheet.CAD_PSD_RAW
                }
                else -> {
                    val isPdf = mime.equals("application/pdf", ignoreCase = true) || lower.endsWith(".pdf")
                    val item = PhotoViewerAlbumItem(
                        id = "doc_${System.currentTimeMillis()}",
                        uriString = uri.toString(),
                        displayName = name,
                        bucketName = "本地文件",
                        formatLabel = if (isPdf) "PDF" else name.substringAfterLast('.', "IMG").uppercase(),
                        isPdf = isPdf
                    )
                    openAlbumItem(item)
                }
            }
        }
    }

    SlideshowBgmAudioEffect(
        playing = slideshowActive,
        bgmUri = slideshowBgmUri,
        volume = slideshowBgmVol
    )

    // Initial load: check permissions & load incoming image/PDF if launched externally
    LaunchedEffect(initialUri, initialIsPdf) {
        if (initialUri != null) {
            val name = initialUri.lastPathSegment?.substringAfterLast('/')?.ifBlank { if (initialIsPdf) "文档.pdf" else "图片.jpg" } ?: "图片.jpg"
            openAlbumItem(
                PhotoViewerAlbumItem(
                    id = "in_${System.currentTimeMillis()}",
                    uriString = initialUri.toString(),
                    displayName = name,
                    bucketName = "外部打开",
                    formatLabel = if (initialIsPdf) "PDF" else name.substringAfterLast('.', "IMG").uppercase(),
                    isPdf = initialIsPdf
                )
            )
        }
        val perm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Manifest.permission.READ_MEDIA_IMAGES
        } else {
            Manifest.permission.READ_EXTERNAL_STORAGE
        }
        if (ContextCompat.checkSelfPermission(appContext, perm) == PackageManager.PERMISSION_GRANTED) {
            scanDeviceAlbumNow()
        }
    }

    // Animated GIF playback loop
    LaunchedEffect(gifSeq, gifPlaying, gifSpeed) {
        val seq = gifSeq ?: return@LaunchedEffect
        if (!gifPlaying || seq.frames.size <= 1) return@LaunchedEffect
        while (gifPlaying) {
            val delayMs = (seq.delaysMs.getOrElse(gifFrameIdx) { 100 } / gifSpeed.coerceIn(0.25f, 3f)).toLong().coerceAtLeast(30L)
            delay(delayMs)
            gifFrameIdx = (gifFrameIdx + 1) % seq.frames.size
        }
    }

    // Slideshow auto-advance loop
    LaunchedEffect(slideshowActive, slideshowSec, activeItem, filteredAlbum) {
        if (!slideshowActive || filteredAlbum.size < 2) return@LaunchedEffect
        while (slideshowActive) {
            delay(slideshowSec.coerceIn(1, 15) * 1000L)
            val idx = filteredAlbum.indexOfFirst { it.uriString == activeItem?.uriString }
            val nextIdx = if (idx < 0) 0 else (idx + 1) % filteredAlbum.size
            openAlbumItem(filteredAlbum[nextIdx])
        }
    }

    // Step PDF page
    fun jumpPdfPage(targetIdx: Int) {
        val item = activeItem ?: return
        if (pdfPageCount <= 0) return
        val clamped = targetIdx.coerceIn(0, pdfPageCount - 1)
        pdfPageIdx = clamped
        scope.launch {
            val bmp = withContext(Dispatchers.IO) {
                AndroidPhotoViewerBridge.renderPdfPageBitmap(appContext, Uri.parse(item.uriString), clamped)
            }
            if (bmp != null) {
                activeBitmap = bmp
                resetTransform()
            }
        }
    }

    fun stepSibling(delta: Int) {
        if (filteredAlbum.isEmpty()) return
        val curIdx = filteredAlbum.indexOfFirst { it.uriString == activeItem?.uriString }
        val nextIdx = if (curIdx < 0) 0 else ((curIdx + delta) % filteredAlbum.size + filteredAlbum.size) % filteredAlbum.size
        openAlbumItem(filteredAlbum[nextIdx])
    }

    val displayedBitmap: Bitmap? = remember(activeBitmap, gifSeq, gifFrameIdx) {
        val seq = gifSeq
        if (seq != null && seq.frames.isNotEmpty()) {
            seq.frames[gifFrameIdx.coerceIn(0, seq.frames.size - 1)]
        } else {
            activeBitmap
        }
    }

    val resolvedStageBackdropColor = when (backdrop) {
        ViewerBackdropMode.FOLLOW_APP -> StudioPalette.Stage
        ViewerBackdropMode.OBSIDIAN -> Color(ViewerBackdropMode.OBSIDIAN.bgHex)
        ViewerBackdropMode.NEUTRAL -> Color(ViewerBackdropMode.NEUTRAL.bgHex)
        ViewerBackdropMode.LIGHT -> Color(ViewerBackdropMode.LIGHT.bgHex)
        ViewerBackdropMode.CHECKER -> Color(ViewerBackdropMode.CHECKER.bgHex)
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(StudioPalette.Canvas)
    ) {
        // Top Header Bar
        if (!fullscreenChromeHidden) {
            Surface(color = StudioPalette.Card, tonalElevation = 0.dp) {
                Column(modifier = Modifier.fillMaxWidth()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 10.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        if (standaloneMode) {
                            OutlinedButton(
                                onClick = onExitStandaloneToMain,
                                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                                modifier = Modifier.height(32.dp)
                            ) {
                                Text("主工作台", fontSize = 11.sp)
                            }
                        }
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = activeItem?.displayName ?: "瞬贴极速看图",
                                color = Color(0xFFF1F5F9),
                                fontWeight = FontWeight.SemiBold,
                                fontSize = 13.5.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            Text(
                                text = buildString {
                                    if (activeItem != null) {
                                        append(activeItem!!.formatLabel)
                                        if (pdfPageCount > 0) append(" · 第 ${pdfPageIdx + 1}/$pdfPageCount 页")
                                        else if (displayedBitmap != null) append(" · ${displayedBitmap.width}×${displayedBitmap.height}")
                                        if (gifSeq != null) append(" · 动图 ${gifSeq!!.frames.size} 帧")
                                        val curStars = starRatings[activeItem!!.uriString] ?: 0
                                        if (curStars > 0) append(" · ${"★".repeat(curStars)}")
                                        val curTag = colorTags[activeItem!!.uriString] ?: PhotoColorTag.NONE
                                        if (curTag != PhotoColorTag.NONE) append(" · ${curTag.label}")
                                    } else {
                                        append("全格式看图 · 超清与老照修复 · 抠图证件照 · 300DPI排版打印")
                                    }
                                },
                                color = Color(0xFF94A3B8),
                                fontSize = 11.sp,
                                maxLines = 1
                            )
                        }
                        FilterChip(
                            selected = subMode == MobileViewerSubMode.SINGLE,
                            onClick = { subMode = MobileViewerSubMode.SINGLE },
                            label = { Text("看图", fontSize = 11.sp) }
                        )
                        FilterChip(
                            selected = subMode == MobileViewerSubMode.GALLERY,
                            onClick = {
                                subMode = MobileViewerSubMode.GALLERY
                                if (albumItems.isEmpty()) {
                                    val perm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                                        Manifest.permission.READ_MEDIA_IMAGES
                                    } else {
                                        Manifest.permission.READ_EXTERNAL_STORAGE
                                    }
                                    if (ContextCompat.checkSelfPermission(appContext, perm) == PackageManager.PERMISSION_GRANTED) {
                                        scanDeviceAlbumNow()
                                    } else {
                                        imagePermLauncher.launch(perm)
                                    }
                                }
                            },
                            label = { Text("图库", fontSize = 11.sp) }
                        )
                        Button(
                            onClick = { openDocPicker.launch(arrayOf("image/*", "application/pdf", "application/zip", "*/*")) },
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            modifier = Modifier.height(32.dp)
                        ) {
                            Text("打开", fontSize = 11.sp)
                        }
                    }

                    // Multi-Tab Strip
                    if (openTabs.size > 1 && subMode == MobileViewerSubMode.SINGLE) {
                        LazyRow(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(Color(0xFF0E131D))
                                .padding(horizontal = 8.dp, vertical = 4.dp),
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            items(openTabs, key = { it.uriString }) { tab ->
                                val isCur = tab.uriString == activeItem?.uriString
                                Surface(
                                    shape = RoundedCornerShape(8.dp),
                                    color = if (isCur) Color(0xFF2563EB).copy(alpha = 0.24f) else Color(0xFF141A26),
                                    border = BorderStroke(1.dp, if (isCur) Color(0xFF60A5FA) else Color(0xFF222D40)),
                                    modifier = Modifier.clickable { openAlbumItem(tab) }
                                ) {
                                    Row(
                                        modifier = Modifier.padding(start = 8.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                                    ) {
                                        Text(
                                            text = tab.displayName,
                                            color = if (isCur) Color.White else Color(0xFFCBD5E1),
                                            fontSize = 11.sp,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier.width(86.dp)
                                        )
                                        Icon(
                                            Icons.Default.Close,
                                            contentDescription = "关闭标签",
                                            tint = Color(0xFF94A3B8),
                                            modifier = Modifier
                                                .size(14.dp)
                                                .clickable {
                                                    openTabs = openTabs.filterNot { it.uriString == tab.uriString }
                                                    if (isCur) {
                                                        openTabs.lastOrNull()?.let { openAlbumItem(it) }
                                                    }
                                                }
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if (subMode == MobileViewerSubMode.GALLERY) {
            // Album Gallery Grid Mode
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    OutlinedTextField(
                        value = gallerySearch,
                        onValueChange = { gallerySearch = it },
                        placeholder = { Text("搜索文件名 / 格式 / 相册…", fontSize = 12.sp) },
                        singleLine = true,
                        modifier = Modifier.weight(1f)
                    )
                    FilterChip(
                        selected = galleryFavOnly,
                        onClick = { galleryFavOnly = !galleryFavOnly },
                        label = { Text("★收藏", fontSize = 11.sp) }
                    )
                }

                // Album Bucket Chips & Tools
                // Star Rating (1–5) & Color Tag Filter Row
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    listOf(0 to "全部星级", 1 to "1★+", 3 to "3★+", 4 to "4★+", 5 to "5★").forEach { (st, lbl) ->
                        FilterChip(
                            selected = galleryMinStars == st,
                            onClick = { galleryMinStars = st },
                            label = { Text(lbl, fontSize = 11.sp) }
                        )
                    }
                    PhotoColorTag.entries.forEach { tag ->
                        val selected = galleryColorTag == tag
                        Surface(
                            shape = RoundedCornerShape(999.dp),
                            color = if (selected) Color(tag.badgeHex).copy(alpha = 0.28f) else Color(0xFF141A26),
                            border = BorderStroke(1.dp, if (selected) Color(tag.badgeHex) else Color(0xFF2B364A)),
                            modifier = Modifier.clickable { galleryColorTag = tag }
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 5.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(4.dp)
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(8.dp)
                                        .clip(CircleShape)
                                        .background(Color(tag.badgeHex))
                                )
                                Text(tag.shortLabel, color = Color(0xFFE2E8F0), fontSize = 10.5.sp)
                            }
                        }
                    }
                }

                // EXIF GPS Location Cluster Filter Row
                if (gpsClusters.isNotEmpty()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text("地点聚类：", color = Color(0xFF94A3B8), fontSize = 11.sp)
                        FilterChip(
                            selected = galleryGpsClusterId.isEmpty(),
                            onClick = { galleryGpsClusterId = "" },
                            label = { Text("全部地点", fontSize = 11.sp) }
                        )
                        gpsClusters.forEach { cluster ->
                            FilterChip(
                                selected = galleryGpsClusterId == cluster.clusterId,
                                onClick = {
                                    galleryGpsClusterId = if (galleryGpsClusterId == cluster.clusterId) "" else cluster.clusterId
                                },
                                label = { Text(cluster.label, fontSize = 11.sp) }
                            )
                        }
                    }
                }

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    buckets.forEach { b ->
                        FilterChip(
                            selected = galleryBucket == b,
                            onClick = { galleryBucket = b },
                            label = { Text(b, fontSize = 11.sp) }
                        )
                    }
                }

                // Star Rating (1–5) & Color Tag Filter Row
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    listOf(0 to "全部星级", 1 to "1★+", 3 to "3★+", 4 to "4★+", 5 to "5★").forEach { (st, lbl) ->
                        FilterChip(
                            selected = galleryMinStars == st,
                            onClick = { galleryMinStars = st },
                            label = { Text(lbl, fontSize = 11.sp) }
                        )
                    }
                    PhotoColorTag.entries.forEach { tag ->
                        val selected = galleryColorTag == tag
                        Surface(
                            shape = RoundedCornerShape(999.dp),
                            color = if (selected) Color(tag.badgeHex).copy(alpha = 0.28f) else Color(0xFF141A26),
                            border = BorderStroke(1.dp, if (selected) Color(tag.badgeHex) else Color(0xFF2B364A)),
                            modifier = Modifier.clickable { galleryColorTag = tag }
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 5.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(4.dp)
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(8.dp)
                                        .clip(CircleShape)
                                        .background(Color(tag.badgeHex))
                                )
                                Text(tag.shortLabel, color = Color(0xFFE2E8F0), fontSize = 10.5.sp)
                            }
                        }
                    }
                }

                // EXIF GPS Location Cluster Filter Row
                if (gpsClusters.isNotEmpty()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text("地点聚类：", color = Color(0xFF94A3B8), fontSize = 11.sp)
                        FilterChip(
                            selected = galleryGpsClusterId.isEmpty(),
                            onClick = { galleryGpsClusterId = "" },
                            label = { Text("全部地点", fontSize = 11.sp) }
                        )
                        gpsClusters.forEach { cluster ->
                            FilterChip(
                                selected = galleryGpsClusterId == cluster.clusterId,
                                onClick = {
                                    galleryGpsClusterId = if (galleryGpsClusterId == cluster.clusterId) "" else cluster.clusterId
                                },
                                label = { Text(cluster.label, fontSize = 11.sp) }
                            )
                        }
                    }
                }

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    ViewerSortField.entries.forEach { sf ->
                        FilterChip(
                            selected = gallerySort == sf,
                            onClick = {
                                if (gallerySort == sf) galleryAsc = !galleryAsc else gallerySort = sf
                            },
                            label = { Text("${sf.label}${if (gallerySort == sf) (if (galleryAsc) "↑" else "↓") else ""}", fontSize = 11.sp) }
                        )
                    }
                    OutlinedButton(
                        onClick = {
                            activeSheet = MobileViewerSheet.DUPLICATES
                            dupScanning = true
                            dupSelectedForDelete = emptySet()
                            scope.launch {
                                dupClusters = withContext(Dispatchers.IO) {
                                    AndroidPhotoViewerBridge.scanAlbumDuplicates(appContext, filteredAlbum, dupMaxHamming)
                                }
                                dupScanning = false
                            }
                        },
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                        modifier = Modifier.height(32.dp)
                    ) { Text("相似去重", fontSize = 11.sp) }
                    Button(
                        onClick = {
                            if (selectedUris.isEmpty()) {
                                selectedUris = filteredAlbum.take(9).map { it.uriString }.toSet()
                            }
                            activeSheet = MobileViewerSheet.BATCH_TOOLKIT
                        },
                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 2.dp),
                        modifier = Modifier.height(32.dp)
                    ) { Text("批量/拼图/合GIF(${selectedUris.size})", fontSize = 11.sp) }
                    if (selectedUris.size in 2..4) {
                        OutlinedButton(
                            onClick = { activeSheet = MobileViewerSheet.MULTI_COMPARE },
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                            modifier = Modifier.height(32.dp)
                        ) { Text("${selectedUris.size}图联动对比", fontSize = 11.sp) }
                    }
                    OutlinedButton(
                        onClick = {
                            pendingSpecialUri = null
                            activeSheet = MobileViewerSheet.ARCHIVE_READER
                        },
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                        modifier = Modifier.height(32.dp)
                    ) { Text("看图包(.zip/.cbz)", fontSize = 11.sp) }
                    OutlinedButton(
                        onClick = {
                            pendingGifStudioTab = 2
                            activeSheet = MobileViewerSheet.GIF_GRID_COLLAGE
                        },
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                        modifier = Modifier.height(32.dp)
                    ) { Text("动图/九宫/画报", fontSize = 11.sp) }
                    OutlinedButton(
                        onClick = { activeSheet = MobileViewerSheet.ULTIMATE_V17_TOOLKIT },
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                        modifier = Modifier.height(32.dp)
                    ) { Text("7Z/RAR/APNG/CR3", fontSize = 11.sp) }
                }

                if (filteredAlbum.isEmpty()) {
                    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text("未扫描到相册照片", color = Color(0xFFCBD5E1), fontSize = 14.sp)
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(onClick = {
                                    val perm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                                        Manifest.permission.READ_MEDIA_IMAGES
                                    } else {
                                        Manifest.permission.READ_EXTERNAL_STORAGE
                                    }
                                    imagePermLauncher.launch(perm)
                                }) { Text("授权扫描本机相册") }
                                OutlinedButton(onClick = { openDocPicker.launch(arrayOf("image/*", "application/pdf")) }) {
                                    Text("手动打开文件")
                                }
                            }
                        }
                    }
                } else {
                    LazyVerticalGrid(
                        columns = GridCells.Fixed(3),
                        modifier = Modifier.fillMaxSize(),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        items(filteredAlbum, key = { it.uriString }) { item ->
                            val isSel = item.uriString in selectedUris
                            val isFav = item.uriString in favoriteUris
                            val itemStars = starRatings[item.uriString] ?: 0
                            val itemTag = colorTags[item.uriString] ?: PhotoColorTag.NONE
                            var thumb by remember(item.uriString) { mutableStateOf(thumbCache[item.uriString]) }
                            LaunchedEffect(item.uriString) {
                                if (thumb == null) {
                                    val decoded = withContext(Dispatchers.IO) {
                                        StudioBitmapEngine.loadBitmapFromUri(appContext, Uri.parse(item.uriString), 280)
                                    }
                                    if (decoded != null) {
                                        thumbCache[item.uriString] = decoded
                                        thumb = decoded
                                    }
                                }
                            }
                            Box(
                                modifier = Modifier
                                    .aspectRatio(1f)
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(Color(0xFF141A26))
                                    .border(
                                        width = if (isSel) 2.dp else if (itemTag != PhotoColorTag.NONE) 1.5.dp else 1.dp,
                                        color = when {
                                            isSel -> Color(0xFF38BDF8)
                                            itemTag != PhotoColorTag.NONE -> Color(itemTag.badgeHex)
                                            else -> Color(0xFF222D40)
                                        },
                                        shape = RoundedCornerShape(8.dp)
                                    )
                                    .clickable { openAlbumItem(item) }
                            ) {
                                if (thumb != null) {
                                    Image(
                                        bitmap = thumb!!.asImageBitmap(),
                                        contentDescription = item.displayName,
                                        contentScale = ContentScale.Crop,
                                        modifier = Modifier.fillMaxSize()
                                    )
                                }
                                // Top-left multi-select badge
                                Box(
                                    modifier = Modifier
                                        .align(Alignment.TopStart)
                                        .padding(4.dp)
                                        .size(22.dp)
                                        .clip(CircleShape)
                                        .background(if (isSel) Color(0xFF2563EB) else Color(0x880B0E14))
                                        .clickable {
                                            selectedUris = if (isSel) selectedUris - item.uriString else selectedUris + item.uriString
                                        },
                                    contentAlignment = Alignment.Center
                                ) {
                                    Text(if (isSel) "✓" else "+", color = Color.White, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                                }
                                // Top-right color tag dot + favorite star
                                Row(
                                    modifier = Modifier
                                        .align(Alignment.TopEnd)
                                        .padding(4.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .size(16.dp)
                                            .clip(CircleShape)
                                            .background(
                                                if (itemTag == PhotoColorTag.NONE) Color(0x880B0E14)
                                                else Color(itemTag.badgeHex)
                                            )
                                            .border(1.dp, Color(0x99FFFFFF), CircleShape)
                                            .clickable { cyclePhotoColorTag(item.uriString) }
                                    )
                                    Icon(
                                        imageVector = if (isFav) Icons.Filled.Star else Icons.Outlined.StarBorder,
                                        contentDescription = "收藏",
                                        tint = if (isFav) Color(0xFFFBBF24) else Color(0xAAFFFFFF),
                                        modifier = Modifier
                                            .size(19.dp)
                                            .clickable { toggleFavorite(item.uriString) }
                                    )
                                }
                                Surface(
                                    color = Color(0xC2080C13),
                                    modifier = Modifier
                                        .align(Alignment.BottomCenter)
                                        .fillMaxWidth()
                                ) {
                                    Column(modifier = Modifier.padding(horizontal = 4.dp, vertical = 2.dp)) {
                                        Row(
                                            modifier = Modifier.fillMaxWidth(),
                                            horizontalArrangement = Arrangement.SpaceBetween,
                                            verticalAlignment = Alignment.CenterVertically
                                        ) {
                                            Row(horizontalArrangement = Arrangement.spacedBy(1.dp)) {
                                                for (s in 1..5) {
                                                    Text(
                                                        text = "★",
                                                        color = if (s <= itemStars) Color(0xFFFBBF24) else Color(0x6694A3B8),
                                                        fontSize = 9.5.sp,
                                                        modifier = Modifier.clickable {
                                                            setPhotoStarRating(item.uriString, if (itemStars == s) 0 else s)
                                                        }
                                                    )
                                                }
                                            }
                                            Text(
                                                text = item.formatLabel,
                                                color = Color(0xFF94A3B8),
                                                fontSize = 8.5.sp,
                                                fontFamily = FontFamily.Monospace
                                            )
                                        }
                                        Text(
                                            text = item.displayName,
                                            color = Color(0xFFE2E8F0),
                                            fontSize = 9.sp,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
        } else {
            // Single-Photo / PDF / GIF High-Speed Viewer Stage
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .background(resolvedStageBackdropColor)
                    .clipToBounds()
                    .onSizeChanged { stageSize = it }
                    .pointerInput(displayedBitmap, eyedropperMode) {
                        if (eyedropperMode && displayedBitmap != null) {
                            detectTapGestures { pos ->
                                val nx = (pos.x / max(1, stageSize.width)).coerceIn(0f, 1f)
                                val ny = (pos.y / max(1, stageSize.height)).coerceIn(0f, 1f)
                                val info = StudioBitmapEngine.samplePixelColor(displayedBitmap, nx, ny)
                                pickedColorText = "${info.hex} · ${info.rgb}"
                                onCopyText("像素颜色 HEX", info.hex)
                            }
                        } else {
                            detectTapGestures(
                                onDoubleTap = {
                                    if (zoomScale > 1.15f) {
                                        zoomScale = 1f; offsetX = 0f; offsetY = 0f
                                    } else {
                                        zoomScale = 2.6f
                                    }
                                },
                                onTap = {
                                    fullscreenChromeHidden = !fullscreenChromeHidden
                                }
                            )
                        }
                    }
                    .pointerInput(displayedBitmap, eyedropperMode) {
                        if (!eyedropperMode) {
                            detectTransformGestures { _, pan, zoom, _ ->
                                val nextScale = (zoomScale * zoom).coerceIn(1f, 12f)
                                zoomScale = nextScale
                                if (nextScale <= 1.02f) {
                                    offsetX = 0f; offsetY = 0f
                                } else {
                                    val maxX = stageSize.width * (nextScale - 1f) * 0.55f
                                    val maxY = stageSize.height * (nextScale - 1f) * 0.55f
                                    offsetX = (offsetX + pan.x).coerceIn(-maxX, maxX)
                                    offsetY = (offsetY + pan.y).coerceIn(-maxY, maxY)
                                }
                            }
                        }
                    },
                contentAlignment = Alignment.Center
            ) {
                // Checkerboard backdrop for transparent PNGs
                if (backdrop == ViewerBackdropMode.CHECKER) {
                    Canvas(modifier = Modifier.fillMaxSize()) {
                        val cell = 24f
                        var row = 0
                        var y = 0f
                        while (y < size.height) {
                            var col = 0
                            var x = 0f
                            while (x < size.width) {
                                val light = (row + col) % 2 == 0
                                drawRect(
                                    color = if (light) Color(0xFFCBD5E1) else Color(0xFF94A3B8),
                                    topLeft = Offset(x, y),
                                    size = Size(cell, cell)
                                )
                                x += cell; col++
                            }
                            y += cell; row++
                        }
                    }
                }

                when {
                    loading -> {
                        Text("正在高速解码画面…", color = Color(0xFF94A3B8), fontSize = 13.sp)
                    }
                    displayedBitmap != null -> {
                        if (slideshowActive) {
                            SlideshowTransitionImageStage(
                                bitmap = displayedBitmap,
                                itemKey = activeItem?.uriString ?: "slide",
                                slideshowActive = true,
                                transitionStyle = slideshowTransition,
                                modifier = Modifier.fillMaxSize()
                            )
                        } else {
                            Image(
                                bitmap = displayedBitmap.asImageBitmap(),
                                contentDescription = activeItem?.displayName ?: "照片",
                                contentScale = ContentScale.Fit,
                                modifier = Modifier
                                    .fillMaxSize()
                                    .graphicsLayer(
                                        scaleX = zoomScale * if (flipH) -1f else 1f,
                                        scaleY = zoomScale,
                                        translationX = offsetX,
                                        translationY = offsetY,
                                        rotationZ = rotationDeg.toFloat()
                                    )
                            )
                        }

                        // Eagle-Eye Minimap when zoomed in
                        val minimap = PhotoViewerAlgorithms.computeMinimapViewport(
                            zoomScale, offsetX, offsetY, stageSize.width.toFloat(), stageSize.height.toFloat()
                        )
                        if (minimap.visible && !fullscreenChromeHidden) {
                            Box(
                                modifier = Modifier
                                    .align(Alignment.BottomEnd)
                                    .padding(12.dp)
                                    .size(96.dp, 72.dp)
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(Color(0xCC0B0E14))
                                    .border(1.dp, Color(0xFF475569), RoundedCornerShape(8.dp))
                            ) {
                                Image(
                                    bitmap = displayedBitmap.asImageBitmap(),
                                    contentDescription = "鹰眼导航图",
                                    contentScale = ContentScale.Crop,
                                    modifier = Modifier.fillMaxSize()
                                )
                                Canvas(modifier = Modifier.fillMaxSize()) {
                                    drawRect(
                                        color = Color(0xFF38BDF8),
                                        topLeft = Offset(minimap.x * size.width, minimap.y * size.height),
                                        size = Size(minimap.w * size.width, minimap.h * size.height),
                                        style = Stroke(width = 2.5f)
                                    )
                                }
                                Text(
                                    text = "${(zoomScale * 100).toInt()}%",
                                    color = Color.White,
                                    fontSize = 9.sp,
                                    modifier = Modifier
                                        .align(Alignment.TopEnd)
                                        .background(Color(0xAA000000))
                                        .padding(horizontal = 3.dp)
                                )
                            }
                        }
                    }
                    else -> {
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                            modifier = Modifier.padding(24.dp)
                        ) {
                            Text("瞬贴极速看图", color = Color.White, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                            Text(
                                "支持全格式图片、动图逐帧播放与拆解、PDF 多页阅读、智能抠图证件照、消除笔去水印、相似图清理、创意宫格拼图与一页多张打印",
                                color = Color(0xFF94A3B8),
                                fontSize = 12.sp
                            )
                            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                Button(onClick = { openDocPicker.launch(arrayOf("image/*", "application/pdf")) }) {
                                    Text("打开图片 / PDF")
                                }
                                OutlinedButton(onClick = {
                                    subMode = MobileViewerSubMode.GALLERY
                                    val perm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                                        Manifest.permission.READ_MEDIA_IMAGES
                                    } else {
                                        Manifest.permission.READ_EXTERNAL_STORAGE
                                    }
                                    if (ContextCompat.checkSelfPermission(appContext, perm) == PackageManager.PERMISSION_GRANTED) {
                                        scanDeviceAlbumNow()
                                    } else {
                                        imagePermLauncher.launch(perm)
                                    }
                                }) {
                                    Text("浏览本机相册")
                                }
                            }
                        }
                    }
                }

                // Eyedropper live color badge
                if (eyedropperMode) {
                    Surface(
                        color = Color(0xDD0F172A),
                        shape = RoundedCornerShape(999.dp),
                        border = BorderStroke(1.dp, Color(0xFF38BDF8)),
                        modifier = Modifier
                            .align(Alignment.TopCenter)
                            .padding(top = 10.dp)
                    ) {
                        Text(
                            text = if (pickedColorText.isBlank()) "点击画面任意像素立即取色并复制 HEX" else "已复制：$pickedColorText",
                            color = Color(0xFFBAE6FD),
                            fontSize = 11.5.sp,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 5.dp)
                        )
                    }
                }

                // GIF Playback & Frame Stepper Pill
                val activeGif = gifSeq
                if (activeGif != null && !fullscreenChromeHidden) {
                    Surface(
                        color = Color(0xDD0F172A),
                        shape = RoundedCornerShape(999.dp),
                        border = BorderStroke(1.dp, Color(0xFF334155)),
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .padding(bottom = 10.dp)
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            TextButton(onClick = { gifPlaying = !gifPlaying }, contentPadding = PaddingValues(horizontal = 6.dp)) {
                                Text(if (gifPlaying) "暂停" else "播放", fontSize = 11.sp)
                            }
                            TextButton(onClick = {
                                gifPlaying = false
                                gifFrameIdx = (gifFrameIdx - 1 + activeGif.frames.size) % activeGif.frames.size
                            }, contentPadding = PaddingValues(horizontal = 4.dp)) { Text("上一帧", fontSize = 11.sp) }
                            Text("${gifFrameIdx + 1}/${activeGif.frames.size}", color = Color.White, fontSize = 11.sp, fontFamily = FontFamily.Monospace)
                            TextButton(onClick = {
                                gifPlaying = false
                                gifFrameIdx = (gifFrameIdx + 1) % activeGif.frames.size
                            }, contentPadding = PaddingValues(horizontal = 4.dp)) { Text("下一帧", fontSize = 11.sp) }
                            TextButton(onClick = {
                                gifSpeed = when {
                                    gifSpeed < 0.8f -> 1f
                                    gifSpeed < 1.3f -> 1.5f
                                    gifSpeed < 1.8f -> 2f
                                    else -> 0.5f
                                }
                            }, contentPadding = PaddingValues(horizontal = 4.dp)) { Text("${gifSpeed}x", fontSize = 11.sp) }
                            TextButton(onClick = {
                                scope.launch {
                                    val frame = activeGif.frames[gifFrameIdx]
                                    val bytes = withContext(Dispatchers.IO) { StudioBitmapEngine.encodeBitmapBytes(frame, ExportImageFormat.PNG) }
                                    val res = withContext(Dispatchers.IO) {
                                        StudioBitmapEngine.saveImageToGallery(appContext, bytes, "PinShot_Anim_F${gifFrameIdx + 1}_${System.currentTimeMillis() / 1000}.png", "image/png")
                                    }
                                    onNotify(if (res.isSuccess) "已保存当前帧至相册" else "保存帧失败")
                                }
                            }, contentPadding = PaddingValues(horizontal = 6.dp)) { Text("存帧", fontSize = 11.sp) }
                            TextButton(onClick = {
                                scope.launch {
                                    val res = withContext(Dispatchers.IO) {
                                        AndroidPhotoViewerBridge.extractAllAnimationFramesToGallery(appContext, activeGif)
                                    }
                                    onNotify(res.summaryMessage)
                                }
                            }, contentPadding = PaddingValues(horizontal = 6.dp)) { Text("拆全帧", fontSize = 11.sp) }
                        }
                    }
                }

                // Multi-Page PDF Stepper Pill
                if (pdfPageCount > 0 && !fullscreenChromeHidden) {
                    Surface(
                        color = Color(0xDD0F172A),
                        shape = RoundedCornerShape(999.dp),
                        border = BorderStroke(1.dp, Color(0xFF334155)),
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .padding(bottom = 10.dp)
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            TextButton(onClick = { jumpPdfPage(pdfPageIdx - 1) }, enabled = pdfPageIdx > 0) { Text("上一页", fontSize = 11.sp) }
                            Text("PDF ${pdfPageIdx + 1} / $pdfPageCount", color = Color.White, fontSize = 11.sp, fontFamily = FontFamily.Monospace)
                            TextButton(onClick = { jumpPdfPage(pdfPageIdx + 1) }, enabled = pdfPageIdx < pdfPageCount - 1) { Text("下一页", fontSize = 11.sp) }
                            TextButton(onClick = {
                                val bmp = displayedBitmap ?: return@TextButton
                                scope.launch {
                                    val bytes = withContext(Dispatchers.IO) { StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.PNG) }
                                    val res = withContext(Dispatchers.IO) {
                                        StudioBitmapEngine.saveImageToGallery(appContext, bytes, "PinShot_PDF_P${pdfPageIdx + 1}_${System.currentTimeMillis() / 1000}.png", "image/png")
                                    }
                                    onNotify(if (res.isSuccess) "已导出 PDF 当前页为高清 PNG" else "导出失败")
                                }
                            }) { Text("转存PNG", fontSize = 11.sp) }
                        }
                    }
                }

                // Slideshow indicator
                if (slideshowActive) {
                    Surface(
                        color = Color(0xDD1E293B),
                        shape = RoundedCornerShape(999.dp),
                        modifier = Modifier
                            .align(Alignment.TopCenter)
                            .padding(top = 10.dp)
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Text(
                                "幻灯片 (${slideshowSec}s · ${slideshowTransition.label}${if (slideshowBgmUri != null) " · 配乐" else ""})",
                                color = Color(0xFF34D399),
                                fontSize = 11.5.sp
                            )
                            TextButton(onClick = { activeSheet = MobileViewerSheet.SLIDESHOW_SETTINGS }) { Text("配乐/转场", fontSize = 11.sp) }
                            TextButton(onClick = { slideshowActive = false }) { Text("停止", color = Color(0xFFF87171), fontSize = 11.sp) }
                        }
                    }
                }
            }

            // Bottom Thumbnail Filmstrip
            if (!fullscreenChromeHidden && showFilmstrip && filteredAlbum.size > 1) {
                LazyRow(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(Color(0xFF0F141E))
                        .padding(horizontal = 8.dp, vertical = 5.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    items(filteredAlbum.take(80), key = { it.uriString }) { item ->
                        val isCur = item.uriString == activeItem?.uriString
                        var thumb by remember(item.uriString) { mutableStateOf(thumbCache[item.uriString]) }
                        LaunchedEffect(item.uriString) {
                            if (thumb == null) {
                                val decoded = withContext(Dispatchers.IO) {
                                    StudioBitmapEngine.loadBitmapFromUri(appContext, Uri.parse(item.uriString), 160)
                                }
                                if (decoded != null) {
                                    thumbCache[item.uriString] = decoded
                                    thumb = decoded
                                }
                            }
                        }
                        Box(
                            modifier = Modifier
                                .size(48.dp)
                                .clip(RoundedCornerShape(6.dp))
                                .background(Color(0xFF1E293B))
                                .border(if (isCur) 2.dp else 1.dp, if (isCur) Color(0xFF60A5FA) else Color(0xFF334155), RoundedCornerShape(6.dp))
                                .clickable { openAlbumItem(item) }
                        ) {
                            if (thumb != null) {
                                Image(bitmap = thumb!!.asImageBitmap(), contentDescription = item.displayName, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                            }
                        }
                    }
                }
            }

            // Bottom Floating Action Dock
            if (!fullscreenChromeHidden && displayedBitmap != null) {
                Surface(color = StudioPalette.Card) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = 8.dp, vertical = 6.dp),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        if (filteredAlbum.size > 1) {
                            ViewerDockChip("上一张") { stepSibling(-1) }
                            ViewerDockChip("下一张") { stepSibling(1) }
                        }
                        ViewerDockChip("旋转") { rotationDeg = (rotationDeg + 90) % 360 }
                        ViewerDockChip("镜像") { flipH = !flipH }
                        ViewerDockChip("背景:${backdrop.label}") {
                            val list = ViewerBackdropMode.entries
                            val next = list[(list.indexOf(backdrop) + 1) % list.size]
                            updateBackdropMode(next)
                            onNotify("画布背景：${next.label}")
                        }
                        ViewerDockChip("多帧/ICO拆解") {
                            pendingSpecialUri = activeItem?.uriString?.let { Uri.parse(it) }
                            activeSheet = MobileViewerSheet.MULTI_FRAME_UNPACK
                        }
                        activeItem?.uriString?.let { u ->
                            ViewerDockChip(if (u in favoriteUris) "★已藏" else "☆收藏", active = u in favoriteUris) { toggleFavorite(u) }
                            val st = starRatings[u] ?: 0
                            val tg = colorTags[u] ?: PhotoColorTag.NONE
                            ViewerDockChip(
                                label = if (st > 0) "${st}★标签" else "评星/标签",
                                active = st > 0 || tg != PhotoColorTag.NONE
                            ) { activeSheet = MobileViewerSheet.RATING_TAG }
                        }
                        ViewerDockChip("超清/老照修复") { activeSheet = MobileViewerSheet.VISION_AI_STUDIO }
                        ViewerDockChip("抠图证件照") { activeSheet = MobileViewerSheet.CUTOUT_ID }
                        ViewerDockChip("消除笔") { activeSheet = MobileViewerSheet.MAGIC_ERASER }
                        ViewerDockChip("调色精修") {
                            scope.launch {
                                val f = withContext(Dispatchers.IO) { studioRepo.writeBitmapFile(displayedBitmap, "view_edit") }
                                onOpenInProPhotoEditor(displayedBitmap, f.absolutePath)
                            }
                        }
                        ViewerDockChip("标注重绘") {
                            scope.launch {
                                val f = withContext(Dispatchers.IO) { studioRepo.writeBitmapFile(displayedBitmap, "view_ann") }
                                onOpenInAnnotateStudio(displayedBitmap, f.absolutePath)
                            }
                        }
                        ViewerDockChip("批量/拼图/GIF") {
                            if (selectedUris.isEmpty()) {
                                selectedUris = (activeItem?.let { setOf(it.uriString) } ?: emptySet()) + filteredAlbum.take(6).map { it.uriString }
                            }
                            activeSheet = MobileViewerSheet.BATCH_TOOLKIT
                        }
                        ViewerDockChip("相似去重") {
                            activeSheet = MobileViewerSheet.DUPLICATES
                            dupScanning = true
                            dupSelectedForDelete = emptySet()
                            scope.launch {
                                dupClusters = withContext(Dispatchers.IO) {
                                    AndroidPhotoViewerBridge.scanAlbumDuplicates(appContext, filteredAlbum, dupMaxHamming)
                                }
                                dupScanning = false
                            }
                        }
                        ViewerDockChip("压缩包看漫") {
                            pendingSpecialUri = null
                            activeSheet = MobileViewerSheet.ARCHIVE_READER
                        }
                        ViewerDockChip("动图/九宫/画报") {
                            pendingGifStudioTab = 0
                            activeSheet = MobileViewerSheet.GIF_GRID_COLLAGE
                        }
                        ViewerDockChip("多图对比") {
                            if (selectedUris.size < 2) {
                                selectedUris = ((activeItem?.let { listOf(it.uriString) } ?: emptyList()) +
                                    filteredAlbum.filter { !it.isPdf }.take(4).map { it.uriString }).distinct().take(4).toSet()
                            }
                            activeSheet = MobileViewerSheet.MULTI_COMPARE
                        }
                        ViewerDockChip("CAD/图层/DNG") {
                            pendingSpecialUri = null
                            activeSheet = MobileViewerSheet.CAD_PSD_RAW
                        }
                        ViewerDockChip("7Z/RAR/APNG") {
                            activeSheet = MobileViewerSheet.ULTIMATE_V17_TOOLKIT
                        }
                        ViewerDockChip("属性/EXIF") { activeSheet = MobileViewerSheet.INFO_EXIF }
                        ViewerDockChip("取色", active = eyedropperMode) { eyedropperMode = !eyedropperMode }
                        ViewerDockChip("配乐幻灯片", active = slideshowActive) { activeSheet = MobileViewerSheet.SLIDESHOW_SETTINGS }
                        ViewerDockChip("识字OCR") { onOpenOcrTool(displayedBitmap) }
                        ViewerDockChip("扫码") { onOpenQrTool(displayedBitmap) }
                        ViewerDockChip("设壁纸") {
                            scope.launch {
                                val res = withContext(Dispatchers.IO) {
                                    AndroidPhotoViewerBridge.setPhoneWallpaper(appContext, displayedBitmap, WallpaperManager.FLAG_SYSTEM)
                                }
                                onNotify(if (res.isSuccess) "已设为手机桌面壁纸" else "设置壁纸失败：${res.exceptionOrNull()?.message}")
                            }
                        }
                        ViewerDockChip("300DPI打印") { activeSheet = MobileViewerSheet.PRINT_SHEET }
                        ViewerDockChip("分享") {
                            scope.launch {
                                val f = withContext(Dispatchers.IO) { studioRepo.writeBitmapFile(displayedBitmap, "share") }
                                StudioBitmapEngine.shareFile(context, f, "image/png", "分享图片")
                            }
                        }
                        ViewerDockChip(if (showFilmstrip) "藏胶片" else "显胶片") { showFilmstrip = !showFilmstrip }
                    }
                }
            }
        }
    }

    // ==================== Modal Sheets ====================

    when (activeSheet) {
        MobileViewerSheet.INFO_EXIF -> {
            val item = activeItem
            AlertDialog(
                onDismissRequest = { activeSheet = MobileViewerSheet.NONE },
                title = { Text("图片属性 · EXIF · 色彩直方图", fontSize = 15.sp, fontWeight = FontWeight.Bold) },
                text = {
                    Column(
                        modifier = Modifier.verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        if (activeHistogram != null) {
                            val h = activeHistogram!!
                            Canvas(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(74.dp)
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(Color(0xFF080C13))
                            ) {
                                val barW = size.width / 256f
                                for (i in 0 until 256) {
                                    val x = i * barW
                                    val lH = (h.luma[i].toFloat() / h.maxCount) * size.height
                                    val rH = (h.r[i].toFloat() / h.maxCount) * size.height
                                    val gH = (h.g[i].toFloat() / h.maxCount) * size.height
                                    val bH = (h.b[i].toFloat() / h.maxCount) * size.height
                                    drawLine(Color(0x66FFFFFF), Offset(x, size.height), Offset(x, size.height - lH), strokeWidth = max(1f, barW))
                                    drawLine(Color(0x66EF4444), Offset(x, size.height), Offset(x, size.height - rH), strokeWidth = max(1f, barW))
                                    drawLine(Color(0x6622C55E), Offset(x, size.height), Offset(x, size.height - gH), strokeWidth = max(1f, barW))
                                    drawLine(Color(0x663B82F6), Offset(x, size.height), Offset(x, size.height - bH), strokeWidth = max(1f, barW))
                                }
                            }
                        }
                        if (item != null) {
                            val summary = PhotoViewerAlgorithms.formatExifSummary(item, activeExif)
                            Text(summary, fontSize = 12.sp, color = Color(0xFFCBD5E1), fontFamily = FontFamily.Monospace)
                        }
                    }
                },
                confirmButton = {
                    TextButton(onClick = {
                        val bmp = displayedBitmap
                        val srcUri = activeItem?.uriString?.let { Uri.parse(it) }
                        scope.launch {
                            val res = withContext(Dispatchers.IO) {
                                AndroidPhotoViewerBridge.exportLosslessExifStrippedPhoto(appContext, srcUri, bmp)
                            }
                            res.onSuccess { (_, lossless) ->
                                onNotify(
                                    if (lossless) "已无损剥离 EXIF/GPS 隐私并保存纯净原图"
                                    else "已导出清除 EXIF 隐私的纯净照片"
                                )
                            }.onFailure {
                                onNotify("隐私去 EXIF 导出失败：${it.message}")
                            }
                            activeSheet = MobileViewerSheet.NONE
                        }
                    }) { Text("一键无损去EXIF另存") }
                },
                dismissButton = {
                    TextButton(onClick = { activeSheet = MobileViewerSheet.NONE }) { Text("关闭") }
                }
            )
        }

        MobileViewerSheet.CUTOUT_ID -> {
            val baseBmp = displayedBitmap
            if (baseBmp != null) {
                MobileCutoutIdPhotoDialog(
                    sourceBitmap = baseBmp,
                    onApplyPreview = { updated ->
                        activeBitmap = updated
                        activeSheet = MobileViewerSheet.NONE
                        onNotify("已应用智能抠图 / 证件照换底")
                    },
                    onSaveToGallery = { updated, isTransparent ->
                        scope.launch {
                            val fmt = if (isTransparent) ExportImageFormat.PNG else ExportImageFormat.JPEG
                            val bytes = withContext(Dispatchers.IO) { StudioBitmapEngine.encodeBitmapBytes(updated, fmt, 95) }
                            val res = withContext(Dispatchers.IO) {
                                StudioBitmapEngine.saveImageToGallery(appContext, bytes, "PinShot_IDPhoto_${System.currentTimeMillis() / 1000}.${fmt.ext}", fmt.mime)
                            }
                            onNotify(if (res.isSuccess) "证件照/抠图成品已保存到系统相册" else "保存失败")
                            activeSheet = MobileViewerSheet.NONE
                        }
                    },
                    onDismiss = { activeSheet = MobileViewerSheet.NONE }
                )
            }
        }

        MobileViewerSheet.MAGIC_ERASER -> {
            val baseBmp = displayedBitmap
            if (baseBmp != null) {
                MobileMagicEraserDialog(
                    sourceBitmap = baseBmp,
                    onDone = { healed ->
                        activeBitmap = healed
                        activeSheet = MobileViewerSheet.NONE
                        onNotify("消除笔处理完成，可点「分享」或进入「调色精修」导出保存")
                    },
                    onDismiss = { activeSheet = MobileViewerSheet.NONE }
                )
            }
        }

        MobileViewerSheet.BATCH_TOOLKIT -> {
            val targets = remember(selectedUris, filteredAlbum, activeItem) {
                val chosen = filteredAlbum.filter { it.uriString in selectedUris }
                if (chosen.isNotEmpty()) chosen else listOfNotNull(activeItem)
            }
            MobileBatchToolkitDialog(
                items = targets,
                onDismiss = { activeSheet = MobileViewerSheet.NONE },
                onCompleted = { msg ->
                    activeSheet = MobileViewerSheet.NONE
                    onNotify(msg)
                    scanDeviceAlbumNow()
                }
            )
        }

        MobileViewerSheet.DUPLICATES -> {
            val reclaimableBytes = remember(dupClusters) {
                PhotoViewerAlgorithms.computeDuplicateReclaimableBytes(dupClusters)
            }
            AlertDialog(
                onDismissRequest = { activeSheet = MobileViewerSheet.NONE },
                title = { Text("相似与重复照片清理", fontSize = 15.sp, fontWeight = FontWeight.Bold) },
                text = {
                    Column(
                        modifier = Modifier
                            .heightIn(max = 400.dp)
                            .verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            listOf(3 to "严格相似", 6 to "标准检测", 10 to "宽松相似").forEach { (thr, lbl) ->
                                FilterChip(
                                    selected = dupMaxHamming == thr,
                                    onClick = {
                                        dupMaxHamming = thr
                                        dupScanning = true
                                        dupSelectedForDelete = emptySet()
                                        scope.launch {
                                            dupClusters = withContext(Dispatchers.IO) {
                                                AndroidPhotoViewerBridge.scanAlbumDuplicates(appContext, filteredAlbum, thr)
                                            }
                                            dupScanning = false
                                        }
                                    },
                                    label = { Text(lbl, fontSize = 11.sp) }
                                )
                            }
                        }
                        when {
                            dupScanning -> Text("正在离线比对相册视觉指纹…", fontSize = 12.sp)
                            dupClusters.isEmpty() -> Text("当前相册非常整洁，未发现重复或高度相似照片。", fontSize = 12.sp)
                            else -> {
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Text(
                                        "发现 ${dupClusters.size} 组 · 预计可释放 ${PhotoViewerAlgorithms.formatFileSize(reclaimableBytes)}",
                                        color = Color(0xFF34D399),
                                        fontSize = 11.5.sp
                                    )
                                    TextButton(
                                        onClick = {
                                            val redundant = mutableSetOf<String>()
                                            for (cl in dupClusters) {
                                                for (pos in 1 until cl.items.size) {
                                                    redundant.add(cl.items[pos].uriString)
                                                }
                                            }
                                            dupSelectedForDelete = redundant
                                        },
                                        contentPadding = PaddingValues(horizontal = 6.dp)
                                    ) { Text("全选冗余", fontSize = 11.sp) }
                                }
                                dupClusters.forEachIndexed { idx, cl ->
                                    Surface(
                                        color = Color(0xFF141A26),
                                        shape = RoundedCornerShape(8.dp),
                                        border = BorderStroke(1.dp, Color(0xFF222D40))
                                    ) {
                                        Column(modifier = Modifier.padding(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                            Text(
                                                "第 ${idx + 1} 组 · ${if (cl.exactMatch) "完全相同" else "相似度 ${cl.similarityPct}%"} (${cl.items.size} 张)",
                                                color = Color(0xFF60A5FA),
                                                fontSize = 12.sp,
                                                fontWeight = FontWeight.SemiBold
                                            )
                                            cl.items.forEachIndexed { pos, it ->
                                                val checked = it.uriString in dupSelectedForDelete
                                                Row(
                                                    modifier = Modifier
                                                        .fillMaxWidth()
                                                        .clickable {
                                                            if (pos == 0) {
                                                                filteredAlbum.find { a -> a.uriString == it.uriString }?.let { found ->
                                                                    openAlbumItem(found)
                                                                    activeSheet = MobileViewerSheet.NONE
                                                                }
                                                            } else {
                                                                dupSelectedForDelete = if (checked) {
                                                                    dupSelectedForDelete - it.uriString
                                                                } else {
                                                                    dupSelectedForDelete + it.uriString
                                                                }
                                                            }
                                                        },
                                                    horizontalArrangement = Arrangement.SpaceBetween,
                                                    verticalAlignment = Alignment.CenterVertically
                                                ) {
                                                    Text(
                                                        "${if (pos == 0) "[推荐保留] " else if (checked) "[已选清理] " else "[可清理] "}${it.displayName}",
                                                        fontSize = 11.sp,
                                                        color = when {
                                                            pos == 0 -> Color(0xFF34D399)
                                                            checked -> Color(0xFFF87171)
                                                            else -> Color(0xFFCBD5E1)
                                                        },
                                                        maxLines = 1,
                                                        overflow = TextOverflow.Ellipsis,
                                                        modifier = Modifier.weight(1f)
                                                    )
                                                    Text(
                                                        "${it.width}×${it.height}",
                                                        fontSize = 10.5.sp,
                                                        color = Color(0xFF94A3B8),
                                                        fontFamily = FontFamily.Monospace
                                                    )
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
                confirmButton = {
                    if (dupSelectedForDelete.isNotEmpty()) {
                        Button(onClick = {
                            val targets = dupSelectedForDelete.toList()
                            scope.launch {
                                val removed = withContext(Dispatchers.IO) {
                                    AndroidPhotoViewerBridge.deleteDuplicateUris(appContext, targets)
                                }
                                dupSelectedForDelete = emptySet()
                                onNotify(
                                    if (removed > 0) "已清理 $removed 张重复照片"
                                    else "受系统相册权限限制，部分照片请在系统相册中确认删除"
                                )
                                scanDeviceAlbumNow()
                                activeSheet = MobileViewerSheet.NONE
                            }
                        }) { Text("清理已选(${dupSelectedForDelete.size})") }
                    } else {
                        TextButton(onClick = { activeSheet = MobileViewerSheet.NONE }) { Text("完成") }
                    }
                },
                dismissButton = {
                    if (dupSelectedForDelete.isNotEmpty()) {
                        TextButton(onClick = { activeSheet = MobileViewerSheet.NONE }) { Text("取消") }
                    }
                }
            )
        }

        MobileViewerSheet.VISION_AI_STUDIO -> {
            val baseBmp = displayedBitmap
            if (baseBmp != null) {
                MobileVisionAiStudioDialog(
                    sourceBitmap = baseBmp,
                    onApplyToViewer = { updated, summaryTag ->
                        activeBitmap = updated
                        activeSheet = MobileViewerSheet.NONE
                        onNotify("已应用离线影像处理：$summaryTag (${updated.width}×${updated.height})")
                    },
                    onSaveToGallery = { updated, summaryTag ->
                        scope.launch {
                            val bytes = withContext(Dispatchers.IO) {
                                StudioBitmapEngine.encodeBitmapBytes(updated, ExportImageFormat.PNG, 100)
                            }
                            val res = withContext(Dispatchers.IO) {
                                StudioBitmapEngine.saveImageToGallery(
                                    appContext,
                                    bytes,
                                    "PinShot_Vision_${System.currentTimeMillis() / 1000}.png",
                                    "image/png"
                                )
                            }
                            onNotify(
                                if (res.isSuccess) "$summaryTag 成品已保存到系统相册 (${updated.width}×${updated.height})"
                                else "保存到相册失败"
                            )
                            activeSheet = MobileViewerSheet.NONE
                        }
                    },
                    onDismiss = { activeSheet = MobileViewerSheet.NONE }
                )
            } else {
                activeSheet = MobileViewerSheet.NONE
            }
        }

        MobileViewerSheet.RATING_TAG -> {
            val item = activeItem
            if (item != null) {
                MobilePhotoRatingAndTagDialog(
                    photoName = item.displayName,
                    currentRating = starRatings[item.uriString] ?: 0,
                    currentTag = colorTags[item.uriString] ?: PhotoColorTag.NONE,
                    onSetRating = { stars -> setPhotoStarRating(item.uriString, stars) },
                    onSetColorTag = { tag -> setPhotoColorTag(item.uriString, tag) },
                    onDismiss = { activeSheet = MobileViewerSheet.NONE }
                )
            } else {
                activeSheet = MobileViewerSheet.NONE
            }
        }

        MobileViewerSheet.PRINT_SHEET -> {
            val multiItems = remember(selectedUris, filteredAlbum) {
                filteredAlbum.filter { it.uriString in selectedUris && !it.isPdf }
            }
            MobileA4PhotoPrintDialog(
                activeBitmap = displayedBitmap,
                selectedAlbumItems = multiItems,
                onNotify = onNotify,
                onDismiss = { activeSheet = MobileViewerSheet.NONE }
            )
        }

        MobileViewerSheet.ARCHIVE_READER -> {
            MobileArchiveComicReaderDialog(
                initialArchiveUri = pendingSpecialUri,
                onSendBitmapToViewer = { bmp, title ->
                    activeBitmap = bmp
                    gifSeq = null
                    pdfPageCount = 0
                    resetTransform()
                    activeSheet = MobileViewerSheet.NONE
                    onNotify("已从压缩包载入画面：$title")
                },
                onNotify = onNotify,
                onDismiss = { activeSheet = MobileViewerSheet.NONE }
            )
        }

        MobileViewerSheet.GIF_GRID_COLLAGE -> {
            val selectedItems = remember(selectedUris, filteredAlbum, activeItem) {
                val chosen = filteredAlbum.filter { it.uriString in selectedUris && !it.isPdf }
                if (chosen.isNotEmpty()) chosen else listOfNotNull(activeItem)
            }
            MobileGifGridCollageStudioDialog(
                initialTab = pendingGifStudioTab,
                activeBitmap = displayedBitmap,
                selectedItems = selectedItems,
                onApplyToViewer = { updated, tag ->
                    activeBitmap = updated
                    gifSeq = null
                    resetTransform()
                    activeSheet = MobileViewerSheet.NONE
                    onNotify("已应用画报：$tag")
                },
                onNotify = onNotify,
                onDismiss = { activeSheet = MobileViewerSheet.NONE }
            )
        }

        MobileViewerSheet.MULTI_COMPARE -> {
            val compareItems = remember(selectedUris, filteredAlbum, activeItem) {
                val chosen = filteredAlbum.filter { it.uriString in selectedUris && !it.isPdf }
                if (chosen.size >= 2) chosen.take(4)
                else (listOfNotNull(activeItem) + filteredAlbum.filter { !it.isPdf }).distinctBy { it.uriString }.take(4)
            }
            MobileMultiPhotoSyncCompareDialog(
                candidates = compareItems,
                starRatings = starRatings,
                colorTags = colorTags,
                onSetStarRating = { uriStr, st -> setPhotoStarRating(uriStr, st) },
                onCycleColorTag = { uriStr -> cyclePhotoColorTag(uriStr) },
                onDismiss = { activeSheet = MobileViewerSheet.NONE }
            )
        }

        MobileViewerSheet.SLIDESHOW_SETTINGS -> {
            MobileSlideshowSettingsDialog(
                slideshowActive = slideshowActive,
                intervalSec = slideshowSec,
                transitionStyle = slideshowTransition,
                bgmUri = slideshowBgmUri,
                bgmName = slideshowBgmName,
                bgmVolume = slideshowBgmVol,
                onUpdateSettings = { act, sec, tr, bUri, bName, bVol ->
                    slideshowActive = act
                    slideshowSec = sec
                    slideshowTransition = tr
                    slideshowBgmUri = bUri
                    slideshowBgmName = bName
                    slideshowBgmVol = bVol
                },
                onDismiss = { activeSheet = MobileViewerSheet.NONE }
            )
        }

        MobileViewerSheet.CAD_PSD_RAW -> {
            MobileCadPsdRawProDialog(
                initialUri = pendingSpecialUri,
                initialMode = pendingProFormatMode,
                onSendToViewer = { bmp, label ->
                    activeBitmap = bmp
                    gifSeq = null
                    pdfPageCount = 0
                    resetTransform()
                    activeSheet = MobileViewerSheet.NONE
                    onNotify("已载入画面：$label (${bmp.width}×${bmp.height})")
                },
                onNotify = onNotify,
                onDismiss = { activeSheet = MobileViewerSheet.NONE }
            )
        }

        MobileViewerSheet.MULTI_FRAME_UNPACK -> {
            MobileMultiFrameContainerUnpackDialog(
                initialUri = pendingSpecialUri ?: activeItem?.uriString?.let { Uri.parse(it) },
                activeBitmapForIcoPack = displayedBitmap,
                onSendFrameToViewer = { bmp, label ->
                    activeBitmap = bmp
                    gifSeq = null
                    pdfPageCount = 0
                    resetTransform()
                    activeSheet = MobileViewerSheet.NONE
                    onNotify("已载入拆解图层：$label (${bmp.width}×${bmp.height})")
                },
                onNotify = onNotify,
                onDismiss = { activeSheet = MobileViewerSheet.NONE }
            )
        }

        MobileViewerSheet.ULTIMATE_V17_TOOLKIT -> {
            PhotoUltimateV17ToolkitDialog(
                onOpenArchiveUnlock = { pass ->
                    activeSheet = MobileViewerSheet.ARCHIVE_READER
                    val hint = if (pass.isBlank()) "已打开 7Z/RAR/ZIP/EPUB/TAR 归档浏览器" else "已带密码解锁就绪，请选择加密压缩包"
                    onNotify(hint)
                },
                onOpenMultiFrameUnpack = {
                    pendingSpecialUri = activeItem?.uriString?.let { Uri.parse(it) }
                    activeSheet = MobileViewerSheet.MULTI_FRAME_UNPACK
                },
                onExportApng = {
                    activeSheet = MobileViewerSheet.NONE
                    val bmp = activeBitmap
                    if (bmp == null) {
                        onNotify("请先打开至少一张图片以合成透明通道 APNG")
                    } else {
                        scope.launch {
                            val res = withContext(Dispatchers.Default) {
                                val w = min(bmp.width, 512)
                                val h = min(bmp.height, 512)
                                val scaled = Bitmap.createScaledBitmap(bmp, w, h, true)
                                val px = IntArray(w * h)
                                scaled.getPixels(px, 0, w, 0, 0, w, h)
                                if (scaled !== bmp) scaled.recycle()
                                val rgba = ByteArray(w * h * 4)
                                for (i in px.indices) {
                                    val c = px[i]
                                    rgba[i * 4] = ((c ushr 16) and 0xFF).toByte()
                                    rgba[i * 4 + 1] = ((c ushr 8) and 0xFF).toByte()
                                    rgba[i * 4 + 2] = (c and 0xFF).toByte()
                                    rgba[i * 4 + 3] = ((c ushr 24) and 0xFF).toByte()
                                }
                                PhotoUltimateV17Engine.encodeApngRgba(
                                    listOf(cn.fwpt.pinshot.mobile.core.ApngFrameSpec(w, h, rgba))
                                )
                            }
                            res.onSuccess { bytes ->
                                onNotify("已生成 24 位透明通道 APNG（${bytes.size / 1024} KB）")
                            }.onFailure { err ->
                                onNotify("APNG 合成失败：${err.message}")
                            }
                        }
                    }
                },
                onExportMultiSizeIco = { sizes ->
                    activeSheet = MobileViewerSheet.NONE
                    val bmp = activeBitmap
                    if (bmp == null) {
                        onNotify("请先打开一张图片再生成多尺寸 ICO 图标")
                    } else {
                        scope.launch {
                            val res = withContext(Dispatchers.IO) {
                                AndroidPhotoViewerBridge.exportMultiSizeIcoFromBitmapV18(appContext, bmp, sizes)
                            }
                            res.onSuccess { fname -> onNotify("已导出多尺寸 ICO 图标至下载目录：$fname") }
                                .onFailure { err -> onNotify("生成 ICO 失败：${err.message}") }
                        }
                    }
                },
                onSliceCustomGrid = { rows, cols, radius ->
                    activeSheet = MobileViewerSheet.NONE
                    val bmp = activeBitmap
                    if (bmp == null) {
                        onNotify("请先打开一张图片再执行自定义网格切图")
                    } else {
                        scope.launch {
                            val res = withContext(Dispatchers.IO) {
                                AndroidPhotoViewerBridge.exportCustomGridV18(appContext, bmp, rows, cols, radius)
                            }
                            onNotify(res.summaryMessage)
                        }
                    }
                },
                onSliceSmartLongImage = { preset ->
                    activeSheet = MobileViewerSheet.NONE
                    val bmp = activeBitmap
                    if (bmp == null) {
                        onNotify("请先打开长图再执行智能防文字截断分页")
                    } else {
                        scope.launch {
                            val res = withContext(Dispatchers.IO) {
                                AndroidPhotoViewerBridge.exportSmartLongImagePagesV18(appContext, bmp, preset)
                            }
                            onNotify(res.summaryMessage)
                        }
                    }
                },
                onLosslessRotate90 = {
                    activeSheet = MobileViewerSheet.NONE
                    val srcUri = activeItem?.uriString?.let { Uri.parse(it) }
                    if (srcUri == null) {
                        onNotify("当前图片不支持无损文件头旋转")
                    } else {
                        scope.launch {
                            val res = withContext(Dispatchers.IO) {
                                AndroidPhotoViewerBridge.exportLosslessRotatedPhotoV18(appContext, srcUri, 1)
                            }
                            res.onSuccess { (_, summary) -> onNotify(summary) }
                                .onFailure { err -> onNotify("无损旋转失败：${err.message}") }
                        }
                    }
                },
                onEditCaptureTimestamp = { ts ->
                    activeSheet = MobileViewerSheet.NONE
                    val srcUri = activeItem?.uriString?.let { Uri.parse(it) }
                    if (srcUri == null) {
                        onNotify("请先选择相册中的图片以无损写入拍摄时间")
                    } else {
                        scope.launch {
                            val res = withContext(Dispatchers.IO) {
                                AndroidPhotoViewerBridge.exportLosslessTimestampEditedPhotoV18(appContext, srcUri, ts)
                            }
                            res.onSuccess { (_, summary) -> onNotify(summary) }
                                .onFailure { err -> onNotify("修改拍摄时间失败：${err.message}") }
                        }
                    }
                },
                onInspectCr3OrPsd = {
                    activeSheet = MobileViewerSheet.CAD_PSD_RAW
                    onNotify("请选择 PSD/PSB(含32位HDR) · OpenEXR · CR3 原片文件")
                },
                onInspectDwgCad = {
                    activeSheet = MobileViewerSheet.CAD_PSD_RAW
                    onNotify("请选择 DWG / DXF 图纸以管理图层、切换布局并导出矢量 SVG/PDF")
                },
                onDismiss = { activeSheet = MobileViewerSheet.NONE }
            )
        }

        MobileViewerSheet.NONE -> Unit
    }
}

@Composable
private fun ViewerDockChip(label: String, active: Boolean = false, onClick: () -> Unit) {
    Surface(
        shape = RoundedCornerShape(8.dp),
        color = if (active) Color(0xFF2563EB).copy(alpha = 0.28f) else Color(0xFF1B2436),
        border = BorderStroke(1.dp, if (active) Color(0xFF60A5FA) else Color(0xFF33435E)),
        modifier = Modifier.clickable(onClick = onClick)
    ) {
        Text(
            text = label,
            color = if (active) Color.White else Color(0xFFE2E8F0),
            fontSize = 11.5.sp,
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp)
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun MobileCutoutIdPhotoDialog(
    sourceBitmap: Bitmap,
    onApplyPreview: (Bitmap) -> Unit,
    onSaveToGallery: (Bitmap, Boolean) -> Unit,
    onDismiss: () -> Unit
) {
    val scope = rememberCoroutineScope()
    var tolerance by remember { mutableFloatStateOf(42f) }
    var feather by remember { mutableFloatStateOf(18f) }
    var useGuidedHairMatting by remember { mutableStateOf(true) }
    var backdrop by remember { mutableStateOf(CutoutBackdropPreset.ID_BLUE) }
    var selectedIdPreset by remember { mutableStateOf<IdPhotoPreset?>(null) }
    var previewBmp by remember { mutableStateOf(sourceBitmap) }
    var processing by remember { mutableStateOf(false) }

    LaunchedEffect(tolerance, feather, useGuidedHairMatting, backdrop, selectedIdPreset) {
        processing = true
        val res = withContext(Dispatchers.Default) {
            AndroidPhotoViewerBridge.applyCutoutToBitmap(
                source = sourceBitmap,
                tolerance = tolerance.toInt(),
                feather = feather.toInt(),
                backdrop = backdrop,
                idPreset = selectedIdPreset,
                useGuidedHairMatting = useGuidedHairMatting
            )
        }
        previewBmp = res
        processing = false
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF0B0E14)) {
            Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                    Text("智能抠图与证件照换底", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                    TextButton(onClick = onDismiss) { Text("关闭") }
                }
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0xFF141A26)),
                    contentAlignment = Alignment.Center
                ) {
                    Image(bitmap = previewBmp.asImageBitmap(), contentDescription = "抠图预览", contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
                    if (processing) {
                        Text("实时处理中…", color = Color(0xFF60A5FA), modifier = Modifier.align(Alignment.TopEnd).padding(8.dp), fontSize = 11.sp)
                    }
                }
                Column(modifier = Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text("发丝级边缘导向精细抠图与去杂色溢色", color = Color(0xFFE2E8F0), fontSize = 12.sp)
                        Switch(checked = useGuidedHairMatting, onCheckedChange = { useGuidedHairMatting = it })
                    }
                    Text("替换底色", color = Color(0xFF94A3B8), fontSize = 11.5.sp)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        CutoutBackdropPreset.entries.forEach { bg ->
                            FilterChip(selected = backdrop == bg, onClick = { backdrop = bg }, label = { Text(bg.label, fontSize = 11.sp) })
                        }
                    }
                    Text("标准证件照尺寸（可选）", color = Color(0xFF94A3B8), fontSize = 11.5.sp)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        FilterChip(selected = selectedIdPreset == null, onClick = { selectedIdPreset = null }, label = { Text("原图比例", fontSize = 11.sp) })
                        IdPhotoPreset.entries.forEach { p ->
                            FilterChip(selected = selectedIdPreset == p, onClick = { selectedIdPreset = p }, label = { Text("${p.label}(${p.widthPx}×${p.heightPx})", fontSize = 10.5.sp) })
                        }
                    }
                    Text("背景容差：${tolerance.toInt()}   边缘羽化：${feather.toInt()}", color = Color(0xFFCBD5E1), fontSize = 11.sp)
                    Slider(value = tolerance, onValueChange = { tolerance = it }, valueRange = 8f..130f)
                    Slider(value = feather, onValueChange = { feather = it }, valueRange = 0f..50f)
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(onClick = { onApplyPreview(previewBmp) }, modifier = Modifier.weight(1f)) { Text("应用到画布") }
                        Button(onClick = { onSaveToGallery(previewBmp, backdrop == CutoutBackdropPreset.TRANSPARENT) }, modifier = Modifier.weight(1f)) {
                            Text("保存至相册")
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun MobileMagicEraserDialog(
    sourceBitmap: Bitmap,
    onDone: (Bitmap) -> Unit,
    onDismiss: () -> Unit
) {
    val scope = rememberCoroutineScope()
    var working by remember { mutableStateOf(sourceBitmap.copy(Bitmap.Config.ARGB_8888, false)) }
    var stageSize by remember { mutableStateOf(IntSize(1, 1)) }
    var brushMode by remember { mutableStateOf(true) } // true = 涂抹画笔, false = 矩形框选
    var brushRadiusNorm by remember { mutableFloatStateOf(0.032f) }
    var activeBrushPoints by remember { mutableStateOf<List<Offset>>(emptyList()) }
    var dragStart by remember { mutableStateOf<Offset?>(null) }
    var dragEnd by remember { mutableStateOf<Offset?>(null) }
    var processing by remember { mutableStateOf(false) }

    Dialog(onDismissRequest = { if (!processing) onDismiss() }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF0B0E14)) {
            Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                    Column {
                        Text("智能纹理修补消除笔 · 去水印 / 去路人杂物", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                        Text(
                            if (brushMode) "手指自由涂抹杂物或水印轨迹，松手即合成周围真实纹理"
                            else "拖动矩形框选水印或杂物区域，松手即合成周围真实纹理",
                            color = Color(0xFF94A3B8),
                            fontSize = 11.sp
                        )
                    }
                    TextButton(onClick = onDismiss, enabled = !processing) { Text("取消") }
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    FilterChip(
                        selected = brushMode,
                        onClick = { brushMode = true },
                        label = { Text("自由涂抹画笔", fontSize = 11.5.sp) }
                    )
                    FilterChip(
                        selected = !brushMode,
                        onClick = { brushMode = false },
                        label = { Text("矩形框选消除", fontSize = 11.5.sp) }
                    )
                    if (processing) {
                        Text("正在智能合成纹理…", color = Color(0xFF38BDF8), fontSize = 11.sp)
                    }
                }

                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0xFF141A26))
                        .onSizeChanged { stageSize = it }
                        .pointerInput(working, brushMode, brushRadiusNorm, processing) {
                            if (processing) return@pointerInput
                            detectDragGestures(
                                onDragStart = { pos ->
                                    if (brushMode) {
                                        activeBrushPoints = listOf(pos)
                                    } else {
                                        dragStart = pos
                                        dragEnd = pos
                                    }
                                },
                                onDrag = { change, _ ->
                                    change.consume()
                                    if (brushMode) {
                                        activeBrushPoints = activeBrushPoints + change.position
                                    } else {
                                        dragEnd = change.position
                                    }
                                },
                                onDragEnd = {
                                    if (stageSize.width <= 1 || stageSize.height <= 1) {
                                        activeBrushPoints = emptyList()
                                        dragStart = null
                                        dragEnd = null
                                        return@detectDragGestures
                                    }
                                    if (brushMode) {
                                        val pts = activeBrushPoints
                                        activeBrushPoints = emptyList()
                                        if (pts.isNotEmpty()) {
                                            processing = true
                                            val stroke = EraserBrushStroke(
                                                points = pts.map { p ->
                                                    NormalizedBrushPoint(
                                                        (p.x / stageSize.width).coerceIn(0f, 1f),
                                                        (p.y / stageSize.height).coerceIn(0f, 1f)
                                                    )
                                                },
                                                radiusNorm = brushRadiusNorm
                                            )
                                            scope.launch {
                                                val healed = withContext(Dispatchers.Default) {
                                                    AndroidPhotoViewerBridge.applyExemplarEraserBrushToBitmap(
                                                        working,
                                                        listOf(stroke)
                                                    )
                                                }
                                                working = healed
                                                processing = false
                                            }
                                        }
                                    } else {
                                        val s = dragStart; val e = dragEnd
                                        dragStart = null; dragEnd = null
                                        if (s != null && e != null) {
                                            processing = true
                                            scope.launch {
                                                val healed = withContext(Dispatchers.Default) {
                                                    AndroidPhotoViewerBridge.applyMagicEraserToBitmap(
                                                        working,
                                                        s.x / stageSize.width,
                                                        s.y / stageSize.height,
                                                        e.x / stageSize.width,
                                                        e.y / stageSize.height
                                                    )
                                                }
                                                working = healed
                                                processing = false
                                            }
                                        }
                                    }
                                }
                            )
                        },
                    contentAlignment = Alignment.Center
                ) {
                    Image(bitmap = working.asImageBitmap(), contentDescription = "消除笔画布", contentScale = ContentScale.FillBounds, modifier = Modifier.fillMaxSize())
                    if (brushMode && activeBrushPoints.isNotEmpty()) {
                        Canvas(modifier = Modifier.fillMaxSize()) {
                            val strokeWidthPx = max(8f, min(size.width, size.height) * brushRadiusNorm * 2f)
                            if (activeBrushPoints.size == 1) {
                                drawCircle(
                                    color = Color(0x88EF4444),
                                    radius = strokeWidthPx * 0.5f,
                                    center = activeBrushPoints[0]
                                )
                            } else {
                                val path = Path().apply {
                                    moveTo(activeBrushPoints[0].x, activeBrushPoints[0].y)
                                    for (i in 1 until activeBrushPoints.size) {
                                        lineTo(activeBrushPoints[i].x, activeBrushPoints[i].y)
                                    }
                                }
                                drawPath(
                                    path = path,
                                    color = Color(0x88EF4444),
                                    style = Stroke(width = strokeWidthPx, cap = StrokeCap.Round, join = StrokeJoin.Round)
                                )
                            }
                        }
                    } else if (!brushMode && dragStart != null && dragEnd != null) {
                        Canvas(modifier = Modifier.fillMaxSize()) {
                            val l = min(dragStart!!.x, dragEnd!!.x)
                            val t = min(dragStart!!.y, dragEnd!!.y)
                            val r = max(dragStart!!.x, dragEnd!!.x)
                            val b = max(dragStart!!.y, dragEnd!!.y)
                            drawRect(Color(0x44EF4444), topLeft = Offset(l, t), size = Size(r - l, b - t))
                            drawRect(Color(0xFFEF4444), topLeft = Offset(l, t), size = Size(r - l, b - t), style = Stroke(2.5f))
                        }
                    }
                }
                if (brushMode) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Text("画笔粗细", color = Color(0xFFCBD5E1), fontSize = 11.5.sp)
                        Slider(
                            value = brushRadiusNorm,
                            onValueChange = { brushRadiusNorm = it },
                            valueRange = 0.01f..0.09f,
                            modifier = Modifier.weight(1f)
                        )
                    }
                }
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(
                        enabled = !processing,
                        onClick = { working = sourceBitmap.copy(Bitmap.Config.ARGB_8888, false) },
                        modifier = Modifier.weight(1f)
                    ) {
                        Text("还原原图")
                    }
                    Button(
                        enabled = !processing,
                        onClick = { onDone(working) },
                        modifier = Modifier.weight(1f)
                    ) {
                        Text("完成消除")
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun MobileBatchToolkitDialog(
    items: List<PhotoViewerAlbumItem>,
    onDismiss: () -> Unit,
    onCompleted: (String) -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var mode by remember { mutableStateOf(AndroidBatchMode.CONVERT_COMPRESS) }
    var format by remember { mutableStateOf(ExportImageFormat.JPEG) }
    var targetMaxKb by remember { mutableIntStateOf(0) }
    var resizeMaxEdge by remember { mutableIntStateOf(0) }
    var quality by remember { mutableFloatStateOf(90f) }
    var renameEnabled by remember { mutableStateOf(false) }
    var renamePrefix by remember { mutableStateOf("PinShot") }
    var watermarkText by remember { mutableStateOf("") }
    var watermarkTiled by remember { mutableStateOf(false) }
    var collageTemplate by remember { mutableStateOf(CollageTemplateId.GRID_2X2) }
    var gifFps by remember { mutableIntStateOf(3) }
    var running by remember { mutableStateOf(false) }

    Dialog(onDismissRequest = { if (!running) onDismiss() }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF0B0E14)) {
            Column(modifier = Modifier.fillMaxSize().padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                    Text("批量图片工具箱（已选 ${items.size} 张）", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                    TextButton(onClick = onDismiss, enabled = !running) { Text("关闭") }
                }

                Column(
                    modifier = Modifier.weight(1f).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        AndroidBatchMode.entries.forEach { m ->
                            FilterChip(selected = mode == m, onClick = { mode = m }, label = { Text(m.label, fontSize = 11.sp) })
                        }
                    }

                    if (mode == AndroidBatchMode.COLLAGE_GRID) {
                        Text("选择宫格拼图模板", color = Color(0xFF94A3B8), fontSize = 11.5.sp)
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            CollageTemplateId.entries.forEach { tpl ->
                                FilterChip(selected = collageTemplate == tpl, onClick = { collageTemplate = tpl }, label = { Text(tpl.label, fontSize = 11.sp) })
                            }
                        }
                    }

                    if (mode == AndroidBatchMode.MAKE_GIF) {
                        Text("GIF 帧率：$gifFps 帧/秒", color = Color(0xFFCBD5E1), fontSize = 12.sp)
                        Slider(value = gifFps.toFloat(), onValueChange = { gifFps = it.toInt() }, valueRange = 1f..12f)
                    }

                    if (mode != AndroidBatchMode.MERGE_PDF && mode != AndroidBatchMode.MAKE_GIF) {
                        Text("输出格式与压缩上限（自动清除 EXIF）", color = Color(0xFF94A3B8), fontSize = 11.5.sp)
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            ExportImageFormat.entries.forEach { f ->
                                FilterChip(selected = format == f, onClick = { format = f }, label = { Text(f.ext.uppercase(), fontSize = 11.sp) })
                            }
                        }
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            listOf(0 to "体积不限", 100 to "≤100KB", 200 to "≤200KB", 500 to "≤500KB", 1024 to "≤1MB").forEach { (kb, lbl) ->
                                FilterChip(selected = targetMaxKb == kb, onClick = { targetMaxKb = kb }, label = { Text(lbl, fontSize = 11.sp) })
                            }
                        }
                        if (mode == AndroidBatchMode.CONVERT_COMPRESS) {
                            Text("批量缩放尺寸（按长边限制）", color = Color(0xFF94A3B8), fontSize = 11.5.sp)
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                listOf(0 to "原图尺寸", 2560 to "≤2560px", 1920 to "≤1920px", 1280 to "≤1280px", 800 to "≤800px").forEach { (px, lbl) ->
                                    FilterChip(selected = resizeMaxEdge == px, onClick = { resizeMaxEdge = px }, label = { Text(lbl, fontSize = 11.sp) })
                                }
                            }
                        }
                        Text("导出画质：${quality.toInt()}%", color = Color(0xFFCBD5E1), fontSize = 11.5.sp)
                        Slider(value = quality, onValueChange = { quality = it }, valueRange = 50f..100f)
                    }

                    if (mode == AndroidBatchMode.CONVERT_COMPRESS || mode == AndroidBatchMode.COLLAGE_GRID) {
                        OutlinedTextField(
                            value = watermarkText,
                            onValueChange = { watermarkText = it },
                            label = { Text("批量水印文字（留空则不加水印）", fontSize = 12.sp) },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth()
                        )
                        if (watermarkText.isNotBlank()) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Switch(checked = watermarkTiled, onCheckedChange = { watermarkTiled = it })
                                Text("全图斜向防伪平铺水印", color = Color(0xFFCBD5E1), fontSize = 12.sp)
                            }
                        }
                    }

                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Switch(checked = renameEnabled, onCheckedChange = { renameEnabled = it })
                        Text("统一命名前缀", color = Color(0xFFCBD5E1), fontSize = 12.sp)
                    }
                    if (renameEnabled) {
                        OutlinedTextField(
                            value = renamePrefix,
                            onValueChange = { renamePrefix = it },
                            label = { Text("输出文件名前缀", fontSize = 12.sp) },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth()
                        )
                        val samplePreviews = remember(items, renamePrefix, format, mode) {
                            val ext = when (mode) {
                                AndroidBatchMode.MERGE_PDF -> "pdf"
                                AndroidBatchMode.MAKE_GIF -> "gif"
                                else -> format.ext
                            }
                            PhotoViewerAlgorithms.previewBatchRename(
                                items.take(2).map { it.displayName },
                                true,
                                renamePrefix,
                                1,
                                3,
                                ext
                            )
                        }
                        if (samplePreviews.isNotEmpty()) {
                            Text(
                                text = "预览：" + samplePreviews.joinToString(" · ") { it.after },
                                color = Color(0xFF94A3B8),
                                fontSize = 11.sp,
                                fontFamily = FontFamily.Monospace
                            )
                        }
                    }
                }

                Button(
                    enabled = !running && items.isNotEmpty(),
                    onClick = {
                        running = true
                        scope.launch {
                            val res = withContext(Dispatchers.IO) {
                                AndroidPhotoViewerBridge.runBatchProcess(
                                    context = appContext,
                                    uris = items.map { Uri.parse(it.uriString) },
                                    names = items.map { it.displayName },
                                    mode = mode,
                                    format = format,
                                    quality = quality.toInt(),
                                    targetMaxKb = targetMaxKb,
                                    resizeMaxEdge = resizeMaxEdge,
                                    renameEnabled = renameEnabled,
                                    renamePrefix = renamePrefix,
                                    watermarkText = watermarkText,
                                    watermarkTiled = watermarkTiled,
                                    collageTemplate = collageTemplate,
                                    gifFps = gifFps
                                )
                            }
                            running = false
                            onCompleted(res.summaryMessage)
                        }
                    },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(if (running) "正在高速批量处理…" else "开始执行批量处理 (${items.size} 张)")
                }
            }
        }
    }
}
