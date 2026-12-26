package cn.fwpt.pinshot.mobile.ui

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.AutoFixHigh
import androidx.compose.material.icons.filled.Badge
import androidx.compose.material.icons.filled.CameraAlt
import androidx.compose.material.icons.filled.ChevronLeft
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.CloudUpload
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.CropFree
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.Draw
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.InsertDriveFile
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material.icons.filled.PictureAsPdf
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.RotateRight
import androidx.compose.material.icons.filled.Save
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Slideshow
import androidx.compose.material.icons.filled.TableChart
import androidx.compose.material.icons.filled.Translate
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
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
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import cn.fwpt.pinshot.mobile.core.AndroidDocHubBridge
import cn.fwpt.pinshot.mobile.core.CloudDocFilter
import cn.fwpt.pinshot.mobile.core.CloudDriveDocItem
import cn.fwpt.pinshot.mobile.core.ConvertedFileRecord
import cn.fwpt.pinshot.mobile.core.DEFAULT_CLOUD_DRIVE_QUICK_PRESETS
import cn.fwpt.pinshot.mobile.core.DocScannerAlgorithms
import cn.fwpt.pinshot.mobile.core.DocScannerUltimateEngine
import cn.fwpt.pinshot.mobile.core.DocUltimateV17Engine
import cn.fwpt.pinshot.mobile.core.DocUltimateV18Engine
import cn.fwpt.pinshot.mobile.core.CloudVaultV17Client
import cn.fwpt.pinshot.mobile.core.IncrementalAcroFieldSpec
import cn.fwpt.pinshot.mobile.core.ProofreadSyncLine
import cn.fwpt.pinshot.mobile.core.XlsxTableMergeMode
import cn.fwpt.pinshot.mobile.core.ExportImageFormat
import cn.fwpt.pinshot.mobile.core.IdCardTemplate
import cn.fwpt.pinshot.mobile.core.LiveEdgeStabilityState
import cn.fwpt.pinshot.mobile.core.LiveEdgeStabilityTracker
import cn.fwpt.pinshot.mobile.core.MediaSourceConfig
import cn.fwpt.pinshot.mobile.core.MediaSourceKind
import cn.fwpt.pinshot.mobile.core.NormPoint
import cn.fwpt.pinshot.mobile.core.OcrStructuredResult
import cn.fwpt.pinshot.mobile.core.OfficeOpenXmlExporter
import cn.fwpt.pinshot.mobile.core.PdfPageSizeMode
import cn.fwpt.pinshot.mobile.core.PptxLayoutMode
import cn.fwpt.pinshot.mobile.core.RecognizedFormula
import cn.fwpt.pinshot.mobile.core.RecognizedTable
import cn.fwpt.pinshot.mobile.core.ScanEnhanceFilter
import cn.fwpt.pinshot.mobile.core.ScanQuad
import cn.fwpt.pinshot.mobile.core.ScannedDocumentRecord
import cn.fwpt.pinshot.mobile.core.ScannedPageItem
import cn.fwpt.pinshot.mobile.core.StructuredDocField
import cn.fwpt.pinshot.mobile.core.StudioBitmapEngine
import cn.fwpt.pinshot.mobile.core.TableMergedRegion
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

private data class ActiveScanPage(
    val id: String,
    val originalPath: String,
    val processedPath: String,
    val quad: ScanQuad = ScanQuad.FULL,
    val filter: ScanEnhanceFilter = ScanEnhanceFilter.DOCUMENT_WHITEN,
    val rotationDeg: Int = 0,
    val signatureStrokes: List<List<NormPoint>> = emptyList(),
    val rawSignaturePadStrokes: List<List<NormPoint>> = emptyList(),
    val ocrText: String = ""
)

private enum class PdfConversionOp {
    PDF_TO_IMAGES,
    PDF_TO_DOCX,
    PDF_TO_XLSX,
    PDF_TO_PPTX,
    PDF_TO_MARKDOWN,
    PDF_SPLIT,
    PDF_COMPRESS_WATERMARK,
    PDF_ENCRYPT,
    PDF_UNLOCK
}

private enum class MultiImgExportTarget {
    PDF,
    DOCX,
    PPTX
}

private data class PendingCloudUploadPayload(
    val fileName: String,
    val bytes: ByteArray,
    val mimeType: String
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DocScannerHubScreen(
    initialSubTab: Int = 0,
    standaloneMode: Boolean = false,
    mediaSources: List<MediaSourceConfig>,
    onTranslateText: (suspend (String, String) -> Result<String>)? = null,
    onClose: () -> Unit,
    onShareFile: (File, String) -> Unit,
    onCopyText: (String, String) -> Unit,
    onNotify: (String) -> Unit,
    onOpenCloudConfigTab: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var selectedSubTab by remember(initialSubTab) { mutableIntStateOf(initialSubTab.coerceIn(0, 4)) }
    var busyMessage by remember { mutableStateOf("") }
    var localBanner by remember { mutableStateOf("") }
    var showDigitalSealV18Dialog by remember { mutableStateOf(false) }

    fun postMessage(msg: String) {
        localBanner = msg
        onNotify(msg)
    }

    LaunchedEffect(localBanner) {
        if (localBanner.isNotBlank()) {
            val isError = localBanner.contains("失败") || localBanner.contains("错误") || localBanner.contains("未")
            if (!isError) {
                delay(3500L)
                localBanner = ""
            }
        }
    }

    // Persisted Local Document Vault & Direct Cloud Sources state
    var scannedDocs by remember { mutableStateOf<List<ScannedDocumentRecord>>(emptyList()) }
    var convertedFiles by remember { mutableStateOf<List<ConvertedFileRecord>>(emptyList()) }
    var docCloudSources by remember { mutableStateOf<List<MediaSourceConfig>>(emptyList()) }
    val allCloudSources = remember(mediaSources, docCloudSources) {
        (docCloudSources + mediaSources).distinctBy { it.id }
    }

    LaunchedEffect(Unit) {
        val (docs, files, localClouds) = withContext(Dispatchers.IO) {
            Triple(
                AndroidDocHubBridge.loadScannedDocs(appContext),
                AndroidDocHubBridge.loadConvertedFiles(appContext),
                AndroidDocHubBridge.loadDocCloudSources(appContext)
            )
        }
        scannedDocs = docs
        convertedFiles = files
        docCloudSources = localClouds
    }

    suspend fun recordExportedFile(
        bytes: ByteArray,
        fileName: String,
        format: String,
        sourceTag: String,
        alsoSaveToDownloads: Boolean = true,
        mimeType: String
    ): Result<ConvertedFileRecord> {
        val (res, latestFiles) = withContext(Dispatchers.IO) {
            val saved = AndroidDocHubBridge.saveExportedFile(appContext, bytes, fileName, format, sourceTag)
            if (saved.isSuccess && alsoSaveToDownloads) {
                StudioBitmapEngine.saveFileToDownloads(appContext, bytes, fileName, mimeType)
            }
            val list = if (saved.isSuccess) AndroidDocHubBridge.loadConvertedFiles(appContext) else null
            saved to list
        }
        if (latestFiles != null) {
            withContext(Dispatchers.Main) {
                convertedFiles = latestFiles
            }
        }
        return res
    }

    // =========================================================================
    // Shared Cloud Upload Dialog State (used by Tab 0, Tab 2, Tab 3)
    // =========================================================================
    var pendingCloudUpload by remember { mutableStateOf<PendingCloudUploadPayload?>(null) }

    // =========================================================================
    // Tab 0 · Document Scanner State
    // =========================================================================
    var scanPages by remember { mutableStateOf<List<ActiveScanPage>>(emptyList()) }
    var activePageIndex by remember { mutableIntStateOf(0) }
    var docTitle by remember { mutableStateOf(defaultTimestampTitle("扫描文档")) }
    var scanWatermark by remember { mutableStateOf("") }
    var quadEditMode by remember { mutableStateOf(false) }
    var liveAutoShutterEnabled by remember { mutableStateOf(true) }
    val liveEdgeTracker = remember { LiveEdgeStabilityTracker(requiredSteadyFrames = 3) }
    var liveEdgeState by remember { mutableStateOf<LiveEdgeStabilityState?>(null) }
    var showLiveCameraDialog by remember { mutableStateOf(false) }
    var preferLiveCameraAfterPermission by remember { mutableStateOf(true) }
    var showIdCardDialog by remember { mutableStateOf(false) }
    var showSignatureDialog by remember { mutableStateOf(false) }
    var bookScanModeEnabled by remember { mutableStateOf(false) }
    var pendingCameraFile by remember { mutableStateOf<File?>(null) }

    suspend fun ingestBookSpreadAsPages(
        sourceBmp: Bitmap,
        defaultFilter: ScanEnhanceFilter = ScanEnhanceFilter.BOOK_CURVE_CLEAN
    ): List<ActiveScanPage> = withContext(Dispatchers.Default) {
        val (leftBmp, rightBmp) = AndroidDocHubBridge.splitAndEnhanceBookSpreadBitmap(
            source = sourceBmp,
            filter = defaultFilter,
            eraseFingers = true,
            decurvePages = true,
            watermarkText = scanWatermark
        )
        val leftFile = AndroidDocHubBridge.saveBitmapToScannerDir(appContext, leftBmp, "book_left")
        val rightFile = AndroidDocHubBridge.saveBitmapToScannerDir(appContext, rightBmp, "book_right")
        leftBmp.recycle()
        rightBmp.recycle()
        listOf(
            ActiveScanPage(
                id = "pg_${UUID.randomUUID().toString().take(8)}",
                originalPath = leftFile.absolutePath,
                processedPath = leftFile.absolutePath,
                quad = ScanQuad.FULL,
                filter = defaultFilter
            ),
            ActiveScanPage(
                id = "pg_${UUID.randomUUID().toString().take(8)}",
                originalPath = rightFile.absolutePath,
                processedPath = rightFile.absolutePath,
                quad = ScanQuad.FULL,
                filter = defaultFilter
            )
        )
    }

    suspend fun ingestBitmapAsScanPage(
        sourceBmp: Bitmap,
        defaultFilter: ScanEnhanceFilter = ScanEnhanceFilter.DOCUMENT_WHITEN,
        fallbackQuad: ScanQuad? = null
    ): ActiveScanPage = withContext(Dispatchers.Default) {
        val origFile = AndroidDocHubBridge.saveBitmapToScannerDir(appContext, sourceBmp, "scan_orig")
        val autoQuad = AndroidDocHubBridge.autoDetectQuad(sourceBmp)
        val detectedQuad = if (autoQuad != ScanQuad.FULL) autoQuad else (fallbackQuad ?: ScanQuad.FULL)
        val processedBmp = AndroidDocHubBridge.warpAndEnhancePage(
            source = sourceBmp,
            quad = detectedQuad,
            filter = defaultFilter,
            rotationDeg = 0,
            watermarkText = scanWatermark,
            signatureStrokes = emptyList(),
            maxEdge = 1800
        )
        val procFile = AndroidDocHubBridge.saveBitmapToScannerDir(appContext, processedBmp, "scan_proc")
        if (processedBmp !== sourceBmp) processedBmp.recycle()
        ActiveScanPage(
            id = "pg_${UUID.randomUUID().toString().take(8)}",
            originalPath = origFile.absolutePath,
            processedPath = procFile.absolutePath,
            quad = detectedQuad,
            filter = defaultFilter,
            rotationDeg = 0,
            signatureStrokes = emptyList()
        )
    }

    fun rerenderScanPage(index: Int, updatedPage: ActiveScanPage, watermarkOverride: String = scanWatermark) {
        if (index !in scanPages.indices) return
        scope.launch {
            busyMessage = "正在优化扫描页面..."
            val res = withContext(Dispatchers.Default) {
                runCatching {
                    val orig = StudioBitmapEngine.loadBitmapFromFile(updatedPage.originalPath, 2400)
                        ?: error("无法读取扫描原图")
                    val rendered = AndroidDocHubBridge.warpAndEnhancePage(
                        source = orig,
                        quad = updatedPage.quad,
                        filter = updatedPage.filter,
                        rotationDeg = updatedPage.rotationDeg,
                        watermarkText = watermarkOverride,
                        signatureStrokes = updatedPage.signatureStrokes,
                        maxEdge = 1800
                    )
                    val outFile = AndroidDocHubBridge.saveBitmapToScannerDir(appContext, rendered, "scan_proc")
                    if (rendered !== orig) rendered.recycle()
                    orig.recycle()
                    updatedPage.copy(processedPath = outFile.absolutePath)
                }
            }
            busyMessage = ""
            res.onSuccess { finalPage ->
                if (index in scanPages.indices) {
                    val oldPath = scanPages[index].processedPath
                    scanPages = scanPages.mapIndexed { idx, item -> if (idx == index) finalPage else item }
                    if (oldPath != finalPage.processedPath && oldPath != finalPage.originalPath) {
                        runCatching { File(oldPath).delete() }
                    }
                }
            }.onFailure { err ->
                postMessage("页面处理失败：${err.message}")
            }
        }
    }

    val cameraTakePictureLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.TakePicture()
    ) { success ->
        val camFile = pendingCameraFile
        pendingCameraFile = null
        if (success && camFile != null && camFile.isFile) {
            scope.launch {
                busyMessage = if (bookScanModeEnabled) "正在去手指、双页拆书并展平书脊曲面..." else "正在自动切边与文档增白..."
                val res = withContext(Dispatchers.IO) {
                    runCatching {
                        val bmp = StudioBitmapEngine.loadBitmapFromFile(camFile.absolutePath, 2400)
                            ?: error("无法解析拍摄的照片")
                        val pages = if (bookScanModeEnabled) {
                            ingestBookSpreadAsPages(bmp)
                        } else {
                            listOf(ingestBitmapAsScanPage(bmp))
                        }
                        bmp.recycle()
                        runCatching { camFile.delete() }
                        pages
                    }
                }
                busyMessage = ""
                res.onSuccess { pages ->
                    scanPages = scanPages + pages
                    activePageIndex = scanPages.lastIndex
                    quadEditMode = false
                    val lastPage = pages.last()
                    val isMeaningful = lastPage.quad != ScanQuad.FULL
                    val tracked = liveEdgeTracker.update(lastPage.quad, isValidDocument = isMeaningful)
                    liveEdgeState = tracked
                    val steadyHint = if (liveAutoShutterEnabled && tracked.shouldAutoCapture) {
                        " · 稳拍已锁定"
                    } else ""
                    postMessage(
                        if (bookScanModeEnabled) "已双页拆书并展平曲面（新增 ${pages.size} 页，共 ${scanPages.size} 页）"
                        else "已拍摄并自动切边（当前共 ${scanPages.size} 页$steadyHint）"
                    )
                }.onFailure { err ->
                    postMessage("拍照导入失败：${err.message}")
                }
            }
        } else {
            if (camFile != null) runCatching { camFile.delete() }
        }
    }

    fun startCameraCaptureInternal() {
        runCatching {
            val tmp = File(appContext.cacheDir, "cam_scan_${System.currentTimeMillis()}.jpg")
            pendingCameraFile = tmp
            val uri = FileProvider.getUriForFile(appContext, "${appContext.packageName}.fileprovider", tmp)
            cameraTakePictureLauncher.launch(uri)
        }.onFailure { err ->
            pendingCameraFile = null
            postMessage("启动系统相机失败：${err.message}")
        }
    }

    val cameraPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        if (granted) {
            if (preferLiveCameraAfterPermission) {
                showLiveCameraDialog = true
            } else {
                startCameraCaptureInternal()
            }
        } else {
            postMessage("未授予相机权限，您仍可从相册批量导入文档图片")
        }
    }

    fun requestCameraScan(preferLive: Boolean = true) {
        preferLiveCameraAfterPermission = preferLive
        val granted = ContextCompat.checkSelfPermission(
            appContext,
            Manifest.permission.CAMERA
        ) == PackageManager.PERMISSION_GRANTED
        if (granted) {
            if (preferLive) {
                showLiveCameraDialog = true
            } else {
                startCameraCaptureInternal()
            }
        } else {
            cameraPermissionLauncher.launch(Manifest.permission.CAMERA)
        }
    }

    val scanBatchPhotoPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.GetMultipleContents()
    ) { uris ->
        if (uris.isNotEmpty()) {
            scope.launch {
                busyMessage = if (bookScanModeEnabled) {
                    "正在批量拆书展平 (${uris.size} 张跨页)..."
                } else {
                    "正在批量导入并自动切边 (${uris.size} 页)..."
                }
                val added = withContext(Dispatchers.IO) {
                    uris.take(24).flatMap { u ->
                        val bmp = StudioBitmapEngine.loadBitmapFromUri(appContext, u, 2200) ?: return@flatMap emptyList()
                        val pages = runCatching {
                            if (bookScanModeEnabled) ingestBookSpreadAsPages(bmp) else listOf(ingestBitmapAsScanPage(bmp))
                        }.getOrDefault(emptyList())
                        bmp.recycle()
                        pages
                    }
                }
                busyMessage = ""
                if (added.isEmpty()) {
                    postMessage("未能导入所选图片")
                } else {
                    scanPages = scanPages + added
                    activePageIndex = scanPages.lastIndex
                    quadEditMode = false
                    postMessage("已批量扫描 ${added.size} 页，当前共 ${scanPages.size} 页")
                }
            }
        }
    }

    // =========================================================================
    // Tab 1 · High-Precision OCR, Formula & Smart Table State
    // =========================================================================
    var ocrSourceCount by remember { mutableIntStateOf(0) }
    var ocrRawText by remember { mutableStateOf("") }
    var ocrEditedText by remember { mutableStateOf("") }
    var ocrCharCount by remember { mutableIntStateOf(0) }
    var addCjkSpacing by remember { mutableStateOf(true) }
    var normalizePunct by remember { mutableStateOf(true) }
    var removeBlankLines by remember { mutableStateOf(true) }
    var ocrFields by remember { mutableStateOf<List<StructuredDocField>>(emptyList()) }
    var ocrFormulas by remember { mutableStateOf<List<RecognizedFormula>>(emptyList()) }
    var ocrColumnLayoutCount by remember { mutableIntStateOf(1) }
    var ocrTableMerges by remember { mutableStateOf<List<TableMergedRegion>>(emptyList()) }
    var editableTableRows by remember { mutableStateOf<List<List<String>>>(emptyList()) }
    var showTableEditor by remember { mutableStateOf(false) }
    var editingCell by remember { mutableStateOf<Pair<Int, Int>?>(null) }
    var translatedText by remember { mutableStateOf("") }
    var translateTargetLang by remember { mutableStateOf("中文") }
    var ocrProofreadBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var ocrSyncLines by remember { mutableStateOf<List<ProofreadSyncLine>>(emptyList()) }
    var selectedProofreadLineIdx by remember { mutableIntStateOf(0) }
    var showCollectionShareDialog by remember { mutableStateOf(false) }

    fun applyOcrResult(result: OcrStructuredResult, pageCount: Int, previewBitmap: Bitmap? = null) {
        ocrSourceCount = pageCount
        ocrRawText = result.rawText
        val formatted = DocScannerAlgorithms.cleanAndFormatOcrText(
            raw = result.formattedText.ifBlank { result.rawText },
            addCjkSpacing = addCjkSpacing,
            normalizePunctuation = normalizePunct,
            removeBlankLines = removeBlankLines
        )
        ocrEditedText = formatted
        ocrCharCount = result.charCount.takeIf { it > 0 } ?: formatted.length
        ocrFields = result.extractedFields
        ocrFormulas = result.formulas
        ocrColumnLayoutCount = result.columnLayoutCount
        translatedText = ""
        if (previewBitmap != null) {
            ocrProofreadBitmap = previewBitmap
            ocrSyncLines = DocUltimateV18Engine.buildProofreadSyncLines(result.lines, previewBitmap.width, previewBitmap.height)
            selectedProofreadLineIdx = 0
        }
        val tbl = result.table
        if (tbl != null && tbl.rows.isNotEmpty()) {
            editableTableRows = tbl.rows
            ocrTableMerges = tbl.mergedRegions
            showTableEditor = true
        } else {
            editableTableRows = emptyList()
            ocrTableMerges = emptyList()
            showTableEditor = false
        }
    }

    val ocrSingleImagePicker = rememberLauncherForActivityResult(
        ActivityResultContracts.GetContent()
    ) { uri ->
        if (uri != null) {
            scope.launch {
                busyMessage = "正在离线高精度识字与表格还原..."
                val res = withContext(Dispatchers.IO) {
                    val bmp = StudioBitmapEngine.loadBitmapFromUri(appContext, uri, 2400)
                        ?: return@withContext Result.failure<Pair<OcrStructuredResult, Bitmap>>(IllegalStateException("无法读取所选图片"))
                    val ocr = AndroidDocHubBridge.recognizeStructuredOcr(bmp)
                    if (ocr.isFailure) {
                        bmp.recycle()
                        Result.failure(ocr.exceptionOrNull()!!)
                    } else {
                        Result.success(ocr.getOrThrow() to bmp)
                    }
                }
                busyMessage = ""
                res.onSuccess { (data, previewBmp) ->
                    applyOcrResult(data, 1, previewBmp)
                    val tableHint = if (data.table != null) "，并还原 ${data.table.rows.size}×${data.table.columnCount} 表格" else ""
                    postMessage("识别完成：共 ${data.charCount} 字$tableHint（支持图文点击双向定位校对）")
                }.onFailure { err ->
                    postMessage("识字失败：${err.message}")
                }
            }
        }
    }

    val ocrBatchImagePicker = rememberLauncherForActivityResult(
        ActivityResultContracts.GetMultipleContents()
    ) { uris ->
        if (uris.isNotEmpty()) {
            scope.launch {
                busyMessage = "正在批量识别 ${uris.size} 张图片..."
                val res = withContext(Dispatchers.IO) {
                    val bitmaps = uris.take(20).mapNotNull { u ->
                        StudioBitmapEngine.loadBitmapFromUri(appContext, u, 2000)
                    }
                    if (bitmaps.isEmpty()) {
                        Result.failure<OcrStructuredResult>(IllegalStateException("未能读取所选图片"))
                    } else {
                        try {
                            AndroidDocHubBridge.batchRecognizeOcr(bitmaps, pageBreak = true)
                        } finally {
                            bitmaps.forEach { it.recycle() }
                        }
                    }
                }
                busyMessage = ""
                res.onSuccess { data ->
                    applyOcrResult(data, uris.take(20).size)
                    postMessage("批量识别完成：共 ${uris.take(20).size} 页 · ${data.charCount} 字")
                }.onFailure { err ->
                    postMessage("批量识字失败：${err.message}")
                }
            }
        }
    }

    // =========================================================================
    // Tab 2 · PDF & All-Format Conversion State
    // =========================================================================
    var pendingPdfOp by remember { mutableStateOf(PdfConversionOp.PDF_TO_DOCX) }
    var pdfEmbedOriginalImages by remember { mutableStateOf(true) }
    var docxExtractTables by remember { mutableStateOf(true) }
    var pptxLayoutMode by remember { mutableStateOf(PptxLayoutMode.EDITABLE_OVERLAY) }
    var pdfToImagesLongStitch by remember { mutableStateOf(false) }
    var showPdfSplitDialog by remember { mutableStateOf(false) }
    var pdfSplitRangeInput by remember { mutableStateOf("1-3") }
    var showPdfCompressDialog by remember { mutableStateOf(false) }
    var pdfCompressQuality by remember { mutableFloatStateOf(62f) }
    var pdfCompressMaxEdge by remember { mutableIntStateOf(1280) }
    var pdfCompressWatermark by remember { mutableStateOf("") }
    var showTextConvertDialog by remember { mutableStateOf(false) }
    var textConvertTitle by remember { mutableStateOf("新建文档") }
    var textConvertBody by remember { mutableStateOf("") }
    var showPdfToWordOptionsDialog by remember { mutableStateOf(false) }
    var showPdfToPptxOptionsDialog by remember { mutableStateOf(false) }
    var showPdfToImagesOptionsDialog by remember { mutableStateOf(false) }
    var showPdfEncryptDialog by remember { mutableStateOf(false) }
    var pdfEncryptPasswordInput by remember { mutableStateOf("") }
    var showPdfUnlockDialog by remember { mutableStateOf(false) }
    var pdfUnlockPasswordInput by remember { mutableStateOf("") }
    var multiImgTarget by remember { mutableStateOf(MultiImgExportTarget.PDF) }

    val singlePdfPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        val op = pendingPdfOp
        val displayTitle = queryDocUriDisplayName(appContext, uri)
            ?.substringBeforeLast('.')
            ?.ifBlank { null }
            ?: defaultTimestampTitle("PDF文档")

        scope.launch {
            when (op) {
                PdfConversionOp.PDF_TO_IMAGES -> {
                    busyMessage = "正在将 PDF 逐页渲染为高清图片..."
                    val res = withContext(Dispatchers.IO) {
                        AndroidDocHubBridge.renderPdfPagesToBitmaps(appContext, uri, maxPages = 30, maxEdge = 1600)
                            .mapCatching { pages ->
                                if (pages.isEmpty()) error("PDF 中未包含有效页面")
                                if (pdfToImagesLongStitch) {
                                    val stitched = StudioBitmapEngine.stitchBitmaps(pages, "vertical", 8, "#FFFFFF")
                                        ?: error("合成高清长图失败")
                                    pages.forEach { it.recycle() }
                                    val jpg = StudioBitmapEngine.encodeBitmapBytes(stitched, ExportImageFormat.JPEG, 92)
                                    stitched.recycle()
                                    val fname = "${displayTitle}_长图.jpg"
                                    StudioBitmapEngine.saveImageToGallery(appContext, jpg, fname, "image/jpeg").getOrThrow()
                                    "已将 PDF 合并为高清长图并存入相册：$fname"
                                } else {
                                    var savedCount = 0
                                    pages.forEachIndexed { idx, bmp ->
                                        val jpg = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, 92)
                                        bmp.recycle()
                                        val fname = "${displayTitle}_P${idx + 1}.jpg"
                                        if (StudioBitmapEngine.saveImageToGallery(appContext, jpg, fname, "image/jpeg").isSuccess) {
                                            savedCount++
                                        }
                                    }
                                    "已将 $savedCount 页 PDF 高清图片存入系统相册"
                                }
                            }
                    }
                    busyMessage = ""
                    res.onSuccess { postMessage(it) }.onFailure { postMessage("PDF 转图片失败：${it.message}") }
                }

                PdfConversionOp.PDF_TO_DOCX -> {
                    busyMessage = "正在识别并转换 PDF 为可编辑 Word (.docx)..."
                    val res = withContext(Dispatchers.IO) {
                        val rawBytes = runCatching {
                            appContext.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                        }.getOrNull()
                        val nativeExtract = if (rawBytes != null && !pdfEmbedOriginalImages) {
                            DocScannerUltimateEngine.extractNativeElectronicPdf(rawBytes)
                        } else null
                        if (nativeExtract != null && nativeExtract.hasElectronicText) {
                            runCatching {
                                val bytes = DocScannerUltimateEngine.buildStyledDocxFromNativePdf(displayTitle, nativeExtract)
                                val rec = recordExportedFile(
                                    bytes = bytes,
                                    fileName = "${displayTitle}.docx",
                                    format = "docx",
                                    sourceTag = "电子PDF原版转Word",
                                    mimeType = MIME_DOCX
                                ).getOrThrow()
                                val plainPreview = nativeExtract.pages.joinToString("\n\n") { pg ->
                                    pg.runs.joinToString(" ") { it.text }
                                }
                                Triple(rec, null as OcrStructuredResult?, plainPreview)
                            }
                        } else {
                            AndroidDocHubBridge.convertPdfToDocx(
                                context = appContext,
                                pdfUri = uri,
                                title = displayTitle,
                                embedOriginalImages = pdfEmbedOriginalImages,
                                extractTables = docxExtractTables
                            ).mapCatching { (bytes, ocrRes) ->
                                val fname = "${displayTitle}.docx"
                                val rec = recordExportedFile(
                                    bytes = bytes,
                                    fileName = fname,
                                    format = "docx",
                                    sourceTag = "PDF转Word",
                                    mimeType = MIME_DOCX
                                ).getOrThrow()
                                Triple(rec, ocrRes, "")
                            }
                        }
                    }
                    busyMessage = ""
                    res.onSuccess { (rec, ocrRes, electronicPreview) ->
                        if (ocrRes != null && ocrRes.rawText.isNotBlank()) {
                            applyOcrResult(ocrRes, 1)
                        } else if (electronicPreview.isNotBlank()) {
                            ocrRawText = electronicPreview
                            ocrEditedText = electronicPreview
                            ocrCharCount = electronicPreview.length
                        }
                        val tblHint = when {
                            ocrRes == null -> "（已保留字号颜色、超链接与矢量表格）"
                            docxExtractTables && ocrRes.table != null -> "（含原生表格）"
                            else -> ""
                        }
                        postMessage("已生成 Word 文档$tblHint：${rec.title}（${formatDocBytes(rec.sizeBytes)}）")
                        onShareFile(File(rec.filePath), MIME_DOCX)
                    }.onFailure { postMessage("PDF 转 Word 失败：${it.message}") }
                }

                PdfConversionOp.PDF_TO_XLSX -> {
                    busyMessage = "正在提取 PDF 表格并生成 Excel (.xlsx)..."
                    val res = withContext(Dispatchers.IO) {
                        val rawBytes = runCatching {
                            appContext.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                        }.getOrNull()
                        val nativeExtract = rawBytes?.let { DocScannerUltimateEngine.extractNativeElectronicPdf(it) }
                        val nativeTables = nativeExtract?.pages?.flatMap { it.tables }.orEmpty()
                        if (nativeExtract != null && nativeExtract.hasElectronicText && nativeTables.isNotEmpty()) {
                            runCatching {
                                val bytes = DocScannerUltimateEngine.buildXlsxFromNativePdf(displayTitle.take(24), nativeExtract)
                                val rec = recordExportedFile(
                                    bytes = bytes,
                                    fileName = "${displayTitle}.xlsx",
                                    format = "xlsx",
                                    sourceTag = "电子PDF矢量转Excel",
                                    mimeType = MIME_XLSX
                                ).getOrThrow()
                                rec to nativeTables.first()
                            }
                        } else {
                            AndroidDocHubBridge.convertPdfToXlsx(
                                context = appContext,
                                pdfUri = uri,
                                sheetName = displayTitle.take(24)
                            ).mapCatching { (bytes, table) ->
                                val fname = "${displayTitle}.xlsx"
                                val rec = recordExportedFile(
                                    bytes = bytes,
                                    fileName = fname,
                                    format = "xlsx",
                                    sourceTag = "PDF转Excel",
                                    mimeType = MIME_XLSX
                                ).getOrThrow()
                                rec to table
                            }
                        }
                    }
                    busyMessage = ""
                    res.onSuccess { (rec, table) ->
                        if (table.rows.isNotEmpty()) {
                            editableTableRows = table.rows
                            showTableEditor = true
                        }
                        postMessage("已生成 Excel：${rec.title}（${table.rows.size} 行）")
                        onShareFile(File(rec.filePath), MIME_XLSX)
                    }.onFailure { postMessage("PDF 转 Excel 失败：${it.message}") }
                }

                PdfConversionOp.PDF_TO_PPTX -> {
                    val mode = pptxLayoutMode
                    busyMessage = "正在将 PDF 逐页生成 PPT（${mode.label}）..."
                    val res = withContext(Dispatchers.IO) {
                        val rawBytes = runCatching {
                            appContext.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                        }.getOrNull()
                        val nativeExtract = if (rawBytes != null && mode == PptxLayoutMode.EDITABLE_OVERLAY) {
                            DocScannerUltimateEngine.extractNativeElectronicPdf(rawBytes)
                        } else null
                        if (nativeExtract != null && nativeExtract.hasElectronicText) {
                            runCatching {
                                val bytes = DocScannerUltimateEngine.buildPptxFromNativePdf(displayTitle, nativeExtract)
                                val rec = recordExportedFile(
                                    bytes = bytes,
                                    fileName = "${displayTitle}.pptx",
                                    format = "pptx",
                                    sourceTag = "电子PDF原版转PPT",
                                    mimeType = MIME_PPTX
                                ).getOrThrow()
                                rec to nativeExtract.pages.size
                            }
                        } else {
                            AndroidDocHubBridge.convertPdfToPptx(
                                context = appContext,
                                pdfUri = uri,
                                title = displayTitle,
                                quality = 86,
                                layoutMode = mode
                            ).mapCatching { (bytes, pageCount) ->
                                val fname = "${displayTitle}.pptx"
                                val rec = recordExportedFile(
                                    bytes = bytes,
                                    fileName = fname,
                                    format = "pptx",
                                    sourceTag = "PDF转PPT(${mode.label})",
                                    mimeType = MIME_PPTX
                                ).getOrThrow()
                                rec to pageCount
                            }
                        }
                    }
                    busyMessage = ""
                    res.onSuccess { (rec, count) ->
                        postMessage("已导出 PPT（${mode.label}）：${rec.title}（共 $count 页）")
                        onShareFile(File(rec.filePath), MIME_PPTX)
                    }.onFailure { postMessage("PDF 转 PPT 失败：${it.message}") }
                }

                PdfConversionOp.PDF_ENCRYPT -> {
                    val pwd = pdfEncryptPasswordInput.trim()
                    busyMessage = "正在对 PDF 施加 128 位打开密码保护..."
                    val res = withContext(Dispatchers.IO) {
                        AndroidDocHubBridge.encryptPdfWithPassword(
                            context = appContext,
                            pdfUri = uri,
                            userPassword = pwd,
                            quality = 86
                        ).mapCatching { bytes ->
                            recordExportedFile(
                                bytes = bytes,
                                fileName = "${displayTitle}_加密.pdf",
                                format = "pdf",
                                sourceTag = "PDF加密保护",
                                mimeType = MIME_PDF
                            ).getOrThrow()
                        }
                    }
                    busyMessage = ""
                    res.onSuccess { rec ->
                        postMessage("PDF 加密保护完成：${rec.title}（${formatDocBytes(rec.sizeBytes)}）")
                        onShareFile(File(rec.filePath), MIME_PDF)
                    }.onFailure { postMessage("PDF 加密保护失败：${it.message}") }
                }

                PdfConversionOp.PDF_UNLOCK -> {
                    val pwd = pdfUnlockPasswordInput.trim()
                    busyMessage = "正在校验密码并解锁 PDF..."
                    val res = withContext(Dispatchers.IO) {
                        AndroidDocHubBridge.unlockPdfWithPassword(
                            context = appContext,
                            pdfUri = uri,
                            password = pwd
                        ).mapCatching { bytes ->
                            recordExportedFile(
                                bytes = bytes,
                                fileName = "${displayTitle}_已解锁.pdf",
                                format = "pdf",
                                sourceTag = "PDF密码解锁",
                                mimeType = MIME_PDF
                            ).getOrThrow()
                        }
                    }
                    busyMessage = ""
                    res.onSuccess { rec ->
                        postMessage("PDF 解锁成功，已生成无密版本：${rec.title}")
                        onShareFile(File(rec.filePath), MIME_PDF)
                    }.onFailure { postMessage("PDF 解锁失败：${it.message}") }
                }

                PdfConversionOp.PDF_TO_MARKDOWN -> {
                    busyMessage = "正在提取 PDF 文本并生成 Markdown..."
                    val res = withContext(Dispatchers.IO) {
                        AndroidDocHubBridge.renderPdfPagesToBitmaps(appContext, uri, maxPages = 24, maxEdge = 1600)
                            .mapCatching { pages ->
                                if (pages.isEmpty()) error("PDF 无可提取页面")
                                try {
                                    AndroidDocHubBridge.batchRecognizeOcr(pages, pageBreak = true).getOrThrow()
                                } finally {
                                    pages.forEach { it.recycle() }
                                }
                            }
                            .mapCatching { ocrRes ->
                                val mdContent = buildString {
                                    append("# ").append(displayTitle).append("\n\n")
                                    append(ocrRes.formattedText.ifBlank { ocrRes.rawText })
                                    ocrRes.table?.let { tbl ->
                                        append("\n\n## 提取表格\n\n")
                                        append(DocScannerAlgorithms.tableToMarkdown(tbl))
                                    }
                                }
                                val rec = recordExportedFile(
                                    bytes = mdContent.toByteArray(Charsets.UTF_8),
                                    fileName = "${displayTitle}.md",
                                    format = "md",
                                    sourceTag = "PDF转Markdown",
                                    mimeType = "text/markdown"
                                ).getOrThrow()
                                Triple(rec, ocrRes, mdContent)
                            }
                    }
                    busyMessage = ""
                    res.onSuccess { (rec, ocrRes, mdContent) ->
                        applyOcrResult(ocrRes, 1)
                        onCopyText("PDF 文本", mdContent)
                        postMessage("已导出 Markdown 并复制文本：${rec.title}")
                    }.onFailure { postMessage("PDF 提取文本失败：${it.message}") }
                }

                PdfConversionOp.PDF_SPLIT -> {
                    val rangeSpec = pdfSplitRangeInput.trim()
                    busyMessage = "正在按页码（${rangeSpec.ifEmpty { "全部" }}）拆分提取 PDF..."
                    val res = withContext(Dispatchers.IO) {
                        AndroidDocHubBridge.splitPdfByRange(appContext, uri, rangeSpec, quality = 88)
                            .mapCatching { bytes ->
                                recordExportedFile(
                                    bytes = bytes,
                                    fileName = "${displayTitle}_拆分.pdf",
                                    format = "pdf",
                                    sourceTag = "PDF拆分",
                                    mimeType = MIME_PDF
                                ).getOrThrow()
                            }
                    }
                    busyMessage = ""
                    res.onSuccess { rec ->
                        postMessage("PDF 拆分完成：${rec.title}（${formatDocBytes(rec.sizeBytes)}）")
                        onShareFile(File(rec.filePath), MIME_PDF)
                    }.onFailure { postMessage("PDF 拆分失败：${it.message}") }
                }

                PdfConversionOp.PDF_COMPRESS_WATERMARK -> {
                    val q = pdfCompressQuality.roundToInt().coerceIn(35, 95)
                    val edge = pdfCompressMaxEdge
                    val wm = pdfCompressWatermark.trim()
                    busyMessage = "正在压缩瘦身${if (wm.isNotEmpty()) "并添加水印" else ""}..."
                    val res = withContext(Dispatchers.IO) {
                        AndroidDocHubBridge.compressOrWatermarkPdf(
                            context = appContext,
                            pdfUri = uri,
                            quality = q,
                            maxEdge = edge,
                            watermarkText = wm
                        ).mapCatching { bytes ->
                            val suffix = if (wm.isNotEmpty()) "_压缩水印" else "_压缩"
                            recordExportedFile(
                                bytes = bytes,
                                fileName = "${displayTitle}${suffix}.pdf",
                                format = "pdf",
                                sourceTag = if (wm.isNotEmpty()) "PDF压缩水印" else "PDF压缩",
                                mimeType = MIME_PDF
                            ).getOrThrow()
                        }
                    }
                    busyMessage = ""
                    res.onSuccess { rec ->
                        postMessage("处理完成：${rec.title}（${formatDocBytes(rec.sizeBytes)}）")
                        onShareFile(File(rec.filePath), MIME_PDF)
                    }.onFailure { postMessage("PDF 压缩处理失败：${it.message}") }
                }
            }
        }
    }

    val mergePdfsPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenMultipleDocuments()
    ) { uris ->
        if (uris.size < 2) {
            if (uris.isNotEmpty()) postMessage("PDF 合并请至少选择 2 个 PDF 文件")
            return@rememberLauncherForActivityResult
        }
        scope.launch {
            busyMessage = "正在合并 ${uris.size} 份 PDF 文档..."
            val res = withContext(Dispatchers.IO) {
                AndroidDocHubBridge.mergePdfs(appContext, uris, quality = 86).mapCatching { bytes ->
                    val fname = "${defaultTimestampTitle("合并PDF")}.pdf"
                    recordExportedFile(
                        bytes = bytes,
                        fileName = fname,
                        format = "pdf",
                        sourceTag = "PDF合并",
                        mimeType = MIME_PDF
                    ).getOrThrow()
                }
            }
            busyMessage = ""
            res.onSuccess { rec ->
                postMessage("已合并 ${uris.size} 份 PDF：${rec.title}（${formatDocBytes(rec.sizeBytes)}）")
                onShareFile(File(rec.filePath), MIME_PDF)
            }.onFailure { postMessage("PDF 合并失败：${it.message}") }
        }
    }

    val multiImgConvertPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.GetMultipleContents()
    ) { uris ->
        if (uris.isEmpty()) return@rememberLauncherForActivityResult
        val target = multiImgTarget
        scope.launch {
            busyMessage = when (target) {
                MultiImgExportTarget.DOCX -> "正在将 ${uris.size} 张图片转为 Word (.docx)..."
                MultiImgExportTarget.PPTX -> "正在将 ${uris.size} 张图片转为 PPT 演示文稿 (.pptx)..."
                MultiImgExportTarget.PDF -> "正在将 ${uris.size} 张图片转为多页 PDF..."
            }
            val res = withContext(Dispatchers.IO) {
                val bitmaps = uris.take(30).mapNotNull { u ->
                    StudioBitmapEngine.loadBitmapFromUri(appContext, u, 1800)
                }
                if (bitmaps.isEmpty()) {
                    Result.failure<ConvertedFileRecord>(IllegalStateException("未能读取所选图片"))
                } else {
                    try {
                        when (target) {
                            MultiImgExportTarget.DOCX -> {
                                val title = defaultTimestampTitle("图片转Word")
                                val ocrRes = AndroidDocHubBridge.batchRecognizeOcr(bitmaps, pageBreak = true).getOrNull()
                                val paragraphs = ocrRes?.formattedText
                                    ?.split('\n')
                                    ?.map { it.trim() }
                                    ?.filter { it.isNotEmpty() }
                                    .orEmpty()
                                val jpegs = bitmaps.map { b ->
                                    Triple(
                                        StudioBitmapEngine.encodeBitmapBytes(b, ExportImageFormat.JPEG, 84),
                                        b.width,
                                        b.height
                                    )
                                }
                                val docxBytes = OfficeOpenXmlExporter.buildDocx(
                                    title = title,
                                    paragraphs = paragraphs,
                                    tables = if (docxExtractTables) listOfNotNull(ocrRes?.table) else emptyList(),
                                    embeddedPageJpegs = jpegs,
                                    includeImages = pdfEmbedOriginalImages
                                )
                                recordExportedFile(
                                    bytes = docxBytes,
                                    fileName = "$title.docx",
                                    format = "docx",
                                    sourceTag = "多图转Word",
                                    mimeType = MIME_DOCX
                                )
                            }
                            MultiImgExportTarget.PPTX -> {
                                val title = defaultTimestampTitle("图片转PPT")
                                val pptxBytes = AndroidDocHubBridge.exportPagesToEditablePptx(
                                    title = title,
                                    pages = bitmaps,
                                    layoutMode = pptxLayoutMode,
                                    quality = 88
                                ).getOrThrow()
                                recordExportedFile(
                                    bytes = pptxBytes,
                                    fileName = "$title.pptx",
                                    format = "pptx",
                                    sourceTag = "多图转PPT(${pptxLayoutMode.label})",
                                    mimeType = MIME_PPTX
                                )
                            }
                            MultiImgExportTarget.PDF -> {
                                val title = defaultTimestampTitle("图片合成PDF")
                                val pdfBytes = AndroidDocHubBridge.exportPagesToPdf(
                                    pages = bitmaps,
                                    mode = PdfPageSizeMode.A4_PORTRAIT,
                                    quality = 88
                                ).getOrThrow()
                                recordExportedFile(
                                    bytes = pdfBytes,
                                    fileName = "$title.pdf",
                                    format = "pdf",
                                    sourceTag = "多图转PDF",
                                    mimeType = MIME_PDF
                                )
                            }
                        }
                    } finally {
                        bitmaps.forEach { it.recycle() }
                    }
                }
            }
            busyMessage = ""
            res.onSuccess { rec ->
                postMessage("已生成 ${rec.title}（${formatDocBytes(rec.sizeBytes)}）")
                val shareMime = when (target) {
                    MultiImgExportTarget.DOCX -> MIME_DOCX
                    MultiImgExportTarget.PPTX -> MIME_PPTX
                    MultiImgExportTarget.PDF -> MIME_PDF
                }
                onShareFile(File(rec.filePath), shareMime)
            }.onFailure { postMessage("图片转换失败：${it.message}") }
        }
    }

    // =========================================================================
    // Tab 3 · Cloud Drive Documents, OAuth PKCE & Local Vault State
    // =========================================================================
    var selectedSourceId by remember(allCloudSources) {
        mutableStateOf(allCloudSources.firstOrNull()?.id ?: "")
    }
    var currentRemoteDir by remember { mutableStateOf("/") }
    var remoteDocs by remember { mutableStateOf<List<CloudDriveDocItem>>(emptyList()) }
    var cloudFilter by remember { mutableStateOf(CloudDocFilter.ALL) }
    var cloudSearchQuery by remember { mutableStateOf("") }
    var cloudLoading by remember { mutableStateOf(false) }
    var cloudError by remember { mutableStateOf("") }
    var showQuickCloudSetupDialog by remember { mutableStateOf(false) }
    var showOAuthPkceDialog by remember { mutableStateOf(false) }
    var vaultSyncStatusText by remember { mutableStateOf("") }
    var visualEditPdfUri by remember { mutableStateOf<Uri?>(null) }
    var visualEditPdfTitle by remember { mutableStateOf("") }
    var showMistakeBankDialog by remember { mutableStateOf(false) }
    var showDualAntiGlareDialog by remember { mutableStateOf(false) }
    var showFullPdfTranslateDialog by remember { mutableStateOf(false) }
    var showStraddleAndFormDialog by remember { mutableStateOf(false) }
    var straddleAndFormInitialTab by remember { mutableIntStateOf(0) }

    val visualPdfEditorPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri != null) {
            visualEditPdfTitle = queryDocUriDisplayName(appContext, uri)
                ?.substringBeforeLast('.')
                ?.ifBlank { null } ?: defaultTimestampTitle("PDF文档")
            visualEditPdfUri = uri
        }
    }

    val reverseOfficeToPdfPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri != null) {
            val rawName = queryDocUriDisplayName(appContext, uri) ?: "办公文档.docx"
            val stem = rawName.substringBeforeLast('.').ifBlank { defaultTimestampTitle("办公转PDF") }
            scope.launch {
                busyMessage = "正在离线解析「$rawName」并排版生成高清 PDF..."
                val res = AndroidDocHubBridge.convertOfficeUriToPdf(appContext, uri, rawName)
                    .mapCatching { (pdfBytes, parsed) ->
                        val rec = recordExportedFile(
                            bytes = pdfBytes,
                            fileName = "$stem.pdf",
                            format = "pdf",
                            sourceTag = "${parsed.format.label}转PDF",
                            mimeType = MIME_PDF
                        ).getOrThrow()
                        rec to parsed.format.label
                    }
                busyMessage = ""
                res.onSuccess { (rec, fmtLabel) ->
                    postMessage("已将 $fmtLabel 转为高清 PDF：${rec.title}（${formatDocBytes(rec.sizeBytes)}）")
                    onShareFile(File(rec.filePath), MIME_PDF)
                }.onFailure { err ->
                    postMessage("办公文档转 PDF 失败：${err.message}")
                }
            }
        }
    }

    val selectedCloudSource = remember(allCloudSources, selectedSourceId) {
        allCloudSources.firstOrNull { it.id == selectedSourceId } ?: allCloudSources.firstOrNull()
    }

    fun loadCloudDir(source: MediaSourceConfig, dir: String) {
        val normDir = DocScannerAlgorithms.normalizeRemoteDir(dir)
        currentRemoteDir = normDir
        cloudLoading = true
        cloudError = ""
        scope.launch {
            val res = AndroidDocHubBridge.listCloudDriveDirectory(source, normDir, appContext)
            cloudLoading = false
            res.onSuccess { items ->
                remoteDocs = items
            }.onFailure { err ->
                remoteDocs = emptyList()
                cloudError = err.message ?: "无法列出远程目录"
            }
        }
    }

    LaunchedEffect(selectedSubTab, selectedCloudSource?.id) {
        if (selectedSubTab == 3 && selectedCloudSource != null) {
            loadCloudDir(selectedCloudSource, currentRemoteDir)
        }
    }

    val cloudUploadLocalDocPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        val src = selectedCloudSource
        if (uri == null || src == null) return@rememberLauncherForActivityResult
        scope.launch {
            busyMessage = "正在读取并上传本机文档到 ${src.name}..."
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    val fileName = queryDocUriDisplayName(appContext, uri)
                        ?: "upload_${System.currentTimeMillis()}.bin"
                    val mime = appContext.contentResolver.getType(uri) ?: guessMimeFromExtension(fileName.substringAfterLast('.', ""))
                    val bytes = appContext.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                        ?: error("无法读取本机文档")
                    AndroidDocHubBridge.uploadFileToCloudDrive(src, currentRemoteDir, fileName, bytes, mime, appContext).getOrThrow()
                }
            }
            busyMessage = ""
            res.onSuccess { path ->
                postMessage("已上传至网盘：$path")
                loadCloudDir(src, currentRemoteDir)
            }.onFailure { err ->
                postMessage("上传网盘失败：${err.message}")
            }
        }
    }

    // =========================================================================
    // Main Screen Shell
    // =========================================================================
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(StudioPalette.Canvas)
    ) {
        // Top Header Bar
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(StudioPalette.NavBar)
                .padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = "文档扫描与格式转换",
                    fontSize = 16.5.sp,
                    fontWeight = FontWeight.Bold,
                    color = StudioPalette.TextPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = "拍照切边 · 识字表格 · PDF 互转 · 网盘文档",
                    fontSize = 11.sp,
                    color = StudioPalette.TextMuted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            OutlinedButton(
                onClick = onClose,
                shape = RoundedCornerShape(9.dp),
                contentPadding = STUDIO_BTN_PAD
            ) {
                Icon(
                    imageVector = Icons.Default.Close,
                    contentDescription = null,
                    modifier = Modifier.size(15.dp)
                )
                Spacer(Modifier.width(4.dp))
                Text(if (standaloneMode) "主工作台" else "返回", fontSize = 12.sp)
            }
        }

        // 5 Segmented Sub-Tab Strip
        val tabLabels = listOf("文档扫描", "识字公式", "PDF转换", "网盘同步", "专项工具")
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(StudioPalette.NavBar)
                .padding(horizontal = 10.dp, vertical = 6.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            tabLabels.forEachIndexed { idx, label ->
                val selected = selectedSubTab == idx
                Surface(
                    shape = RoundedCornerShape(9.dp),
                    color = if (selected) StudioPalette.BrandPrimary else StudioPalette.Elevated,
                    border = BorderStroke(
                        1.dp,
                        if (selected) StudioPalette.BrandText else StudioPalette.BorderSubtle
                    ),
                    modifier = Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(9.dp))
                        .clickable { selectedSubTab = idx }
                ) {
                    Box(
                        modifier = Modifier.padding(vertical = 8.dp),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = label,
                            fontSize = 12.sp,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                            color = if (selected) Color.White else StudioPalette.TextSecondary,
                            maxLines = 1
                        )
                    }
                }
            }
        }

        // Busy Progress Pill
        if (busyMessage.isNotBlank()) {
            Surface(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                shape = RoundedCornerShape(10.dp),
                color = StudioPalette.BrandSoft,
                border = BorderStroke(1.dp, StudioPalette.BrandRing)
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(16.dp),
                        strokeWidth = 2.dp,
                        color = StudioPalette.BrandText
                    )
                    Text(
                        text = busyMessage,
                        fontSize = 12.sp,
                        color = StudioPalette.BrandText,
                        modifier = Modifier.weight(1f)
                    )
                }
            }
        }

        // Inline Notification Banner
        if (localBanner.isNotBlank() && busyMessage.isBlank()) {
            Surface(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                shape = RoundedCornerShape(10.dp),
                color = StudioPalette.Elevated,
                border = BorderStroke(1.dp, StudioPalette.BrandRing)
            ) {
                Row(
                    modifier = Modifier.padding(start = 12.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        text = localBanner,
                        fontSize = 12.sp,
                        color = StudioPalette.BrandText,
                        modifier = Modifier.weight(1f),
                        maxLines = 2
                    )
                    IconButton(onClick = { localBanner = "" }, modifier = Modifier.size(28.dp)) {
                        Icon(
                            Icons.Default.Close,
                            contentDescription = "关闭提示",
                            tint = StudioPalette.TextMuted,
                            modifier = Modifier.size(15.dp)
                        )
                    }
                }
            }
        }

        // Active Tab Body
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
        ) {
            when (selectedSubTab) {
                0 -> ScannerSubTabContent(
                    scanPages = scanPages,
                    activePageIndex = activePageIndex.coerceIn(0, max(0, scanPages.lastIndex)),
                    docTitle = docTitle,
                    watermarkText = scanWatermark,
                    quadEditMode = quadEditMode,
                    bookScanModeEnabled = bookScanModeEnabled,
                    liveAutoShutterEnabled = liveAutoShutterEnabled,
                    liveEdgeState = liveEdgeState,
                    pptxLayoutMode = pptxLayoutMode,
                    docxIncludeImages = pdfEmbedOriginalImages,
                    docxExtractTables = docxExtractTables,
                    onSelectPptxLayoutMode = { pptxLayoutMode = it },
                    onToggleDocxIncludeImages = { pdfEmbedOriginalImages = !pdfEmbedOriginalImages },
                    onToggleDocxExtractTables = { docxExtractTables = !docxExtractTables },
                    onToggleBookScanMode = { enabled ->
                        bookScanModeEnabled = enabled
                        postMessage(if (enabled) "已开启书籍双页拆拍模式：拍摄或导入跨页自动拆左右页、展平书脊曲面并去边缘手指" else "已切换为单页文档扫描模式")
                    },
                    onSplitActiveBookSpread = {
                        val idx = activePageIndex
                        if (idx in scanPages.indices) {
                            val cur = scanPages[idx]
                            scope.launch {
                                busyMessage = "正在检测中缝阴影、去边缘手指并拆分展平左右双页..."
                                val splitRes = withContext(Dispatchers.Default) {
                                    runCatching {
                                        val bmp = StudioBitmapEngine.loadBitmapFromFile(cur.processedPath, 2200)
                                            ?: error("无法读取当前扫描页")
                                        try {
                                            ingestBookSpreadAsPages(bmp, cur.filter)
                                        } finally {
                                            bmp.recycle()
                                        }
                                    }
                                }
                                busyMessage = ""
                                splitRes.onSuccess { twoPages ->
                                    val mutable = scanPages.toMutableList()
                                    mutable.removeAt(idx)
                                    mutable.addAll(idx, twoPages)
                                    scanPages = mutable
                                    activePageIndex = idx
                                    postMessage("已将跨页拆分为左、右两页并完成书脊曲面展平（当前共 ${scanPages.size} 页）")
                                }.onFailure { err -> postMessage("双页拆书失败：${err.message}") }
                            }
                        }
                    },
                    onDecurveActiveBookPage = {
                        val idx = activePageIndex
                        if (idx in scanPages.indices) {
                            val cur = scanPages[idx]
                            scope.launch {
                                busyMessage = "正在执行三维书页曲面展平与书脊阴影补偿..."
                                val res = withContext(Dispatchers.Default) {
                                    runCatching {
                                        val bmp = StudioBitmapEngine.loadBitmapFromFile(cur.processedPath, 2000)
                                            ?: error("无法读取当前扫描页")
                                        val flat = AndroidDocHubBridge.decurveBookPageBitmap(bmp, isLeftPage = (idx % 2 == 0))
                                        val outFile = AndroidDocHubBridge.saveBitmapToScannerDir(appContext, flat, "book_decurve")
                                        flat.recycle()
                                        bmp.recycle()
                                        cur.copy(processedPath = outFile.absolutePath)
                                    }
                                }
                                busyMessage = ""
                                res.onSuccess { updated ->
                                    scanPages = scanPages.mapIndexed { i, p -> if (i == idx) updated else p }
                                    postMessage("已完成当前页书脊曲面展平与阴影匀光")
                                }.onFailure { err -> postMessage("曲面展平失败：${err.message}") }
                            }
                        }
                    },
                    onEraseFingersActivePage = {
                        val idx = activePageIndex
                        if (idx in scanPages.indices) {
                            val cur = scanPages[idx]
                            scope.launch {
                                busyMessage = "正在消除按书边缘手指并智能修补纸张底纹..."
                                val res = withContext(Dispatchers.Default) {
                                    runCatching {
                                        val bmp = StudioBitmapEngine.loadBitmapFromFile(cur.processedPath, 2000)
                                            ?: error("无法读取当前扫描页")
                                        val cleaned = AndroidDocHubBridge.eraseEdgeFingersBitmap(bmp)
                                        val outFile = AndroidDocHubBridge.saveBitmapToScannerDir(appContext, cleaned, "finger_clean")
                                        cleaned.recycle()
                                        bmp.recycle()
                                        cur.copy(processedPath = outFile.absolutePath)
                                    }
                                }
                                busyMessage = ""
                                res.onSuccess { updated ->
                                    scanPages = scanPages.mapIndexed { i, p -> if (i == idx) updated else p }
                                    postMessage("已自动消除边缘手指并融边补全纸张纹理")
                                }.onFailure { err -> postMessage("去边缘手指失败：${err.message}") }
                            }
                        }
                    },
                    onSuppressMoireActivePage = {
                        val idx = activePageIndex
                        if (idx in scanPages.indices) {
                            val cur = scanPages[idx]
                            scope.launch {
                                busyMessage = "正在抑制屏幕拍摄摩尔纹与高频彩纹干扰..."
                                val res = withContext(Dispatchers.Default) {
                                    runCatching {
                                        val bmp = StudioBitmapEngine.loadBitmapFromFile(cur.processedPath, 2000)
                                            ?: error("无法读取当前扫描页")
                                        val cleaned = DocScannerUltimateBridge.applyScreenMoireFilterBitmap(bmp)
                                        val outFile = AndroidDocHubBridge.saveBitmapToScannerDir(appContext, cleaned, "moire_clean")
                                        if (cleaned !== bmp) cleaned.recycle()
                                        bmp.recycle()
                                        cur.copy(processedPath = outFile.absolutePath)
                                    }
                                }
                                busyMessage = ""
                                res.onSuccess { updated ->
                                    scanPages = scanPages.mapIndexed { i, p -> if (i == idx) updated else p }
                                    postMessage("已消除当前页屏幕拍摄摩尔纹与彩纹")
                                }.onFailure { err -> postMessage("去摩尔纹处理失败：${err.message}") }
                            }
                        }
                    },
                    onOpenDualAntiGlare = { showDualAntiGlareDialog = true },
                    onOpenMistakeBank = { showMistakeBankDialog = true },
                    onToggleLiveAutoShutter = { enabled ->
                        liveAutoShutterEnabled = enabled
                        liveEdgeTracker.reset()
                        liveEdgeState = null
                        postMessage(if (enabled) "已开启自动寻边稳拍：连续 3 帧边缘稳定后自动拍摄锁边" else "已关闭自动寻边稳拍")
                    },
                    onDocTitleChange = { docTitle = it },
                    onWatermarkChange = { wm ->
                        scanWatermark = wm
                    },
                    onApplyWatermarkToActive = {
                        val idx = activePageIndex
                        if (idx in scanPages.indices) {
                            rerenderScanPage(idx, scanPages[idx], scanWatermark)
                        }
                    },
                    onToggleQuadEditMode = { quadEditMode = it },
                    onSelectPage = { activePageIndex = it },
                    onCameraCapture = { requestCameraScan(preferLive = true) },
                    onSystemCameraCapture = { requestCameraScan(preferLive = false) },
                    onImportPhotos = { scanBatchPhotoPicker.launch("image/*") },
                    onOpenIdCardComposer = { showIdCardDialog = true },
                    onOpenSignaturePad = {
                        if (activePageIndex in scanPages.indices) showSignatureDialog = true
                    },
                    onUpdateQuad = { newQuad, commit ->
                        val idx = activePageIndex
                        if (idx in scanPages.indices) {
                            val updated = scanPages[idx].copy(quad = newQuad)
                            scanPages = scanPages.mapIndexed { i, p -> if (i == idx) updated else p }
                            if (liveAutoShutterEnabled) {
                                liveEdgeState = liveEdgeTracker.update(newQuad, isValidDocument = newQuad != ScanQuad.FULL)
                            }
                            if (commit) rerenderScanPage(idx, updated)
                        }
                    },
                    onAutoDetectQuad = {
                        val idx = activePageIndex
                        if (idx in scanPages.indices) {
                            val page = scanPages[idx]
                            scope.launch {
                                busyMessage = "正在重新检测纸张边缘..."
                                val q = withContext(Dispatchers.Default) {
                                    val orig = StudioBitmapEngine.loadBitmapFromFile(page.originalPath, 1600)
                                    if (orig != null) {
                                        val det = AndroidDocHubBridge.autoDetectQuad(orig)
                                        orig.recycle()
                                        det
                                    } else ScanQuad.FULL
                                }
                                busyMessage = ""
                                val updated = page.copy(quad = q)
                                scanPages = scanPages.mapIndexed { i, p -> if (i == idx) updated else p }
                                if (liveAutoShutterEnabled) {
                                    liveEdgeState = liveEdgeTracker.update(q, isValidDocument = q != ScanQuad.FULL)
                                }
                                rerenderScanPage(idx, updated)
                                postMessage("已自动定位文档四角边缘")
                            }
                        }
                    },
                    onResetFullQuad = {
                        val idx = activePageIndex
                        if (idx in scanPages.indices) {
                            val updated = scanPages[idx].copy(quad = ScanQuad.FULL)
                            scanPages = scanPages.mapIndexed { i, p -> if (i == idx) updated else p }
                            rerenderScanPage(idx, updated)
                        }
                    },
                    onSelectFilter = { filter ->
                        val idx = activePageIndex
                        if (idx in scanPages.indices) {
                            val updated = scanPages[idx].copy(filter = filter)
                            scanPages = scanPages.mapIndexed { i, p -> if (i == idx) updated else p }
                            rerenderScanPage(idx, updated)
                        }
                    },
                    onApplyFilterToAll = {
                        val idx = activePageIndex
                        if (idx in scanPages.indices && scanPages.isNotEmpty()) {
                            val targetFilter = scanPages[idx].filter
                            scope.launch {
                                busyMessage = "正在将「${targetFilter.label}」应用到全部 ${scanPages.size} 页..."
                                val updatedList = withContext(Dispatchers.Default) {
                                    scanPages.map { p ->
                                        val orig = StudioBitmapEngine.loadBitmapFromFile(p.originalPath, 2200)
                                            ?: return@map p.copy(filter = targetFilter)
                                        val rendered = AndroidDocHubBridge.warpAndEnhancePage(
                                            source = orig,
                                            quad = p.quad,
                                            filter = targetFilter,
                                            rotationDeg = p.rotationDeg,
                                            watermarkText = scanWatermark,
                                            signatureStrokes = p.signatureStrokes,
                                            maxEdge = 1800
                                        )
                                        val outFile = AndroidDocHubBridge.saveBitmapToScannerDir(appContext, rendered, "scan_proc")
                                        if (rendered !== orig) rendered.recycle()
                                        orig.recycle()
                                        p.copy(filter = targetFilter, processedPath = outFile.absolutePath)
                                    }
                                }
                                busyMessage = ""
                                scanPages = updatedList
                                postMessage("已对全部 ${updatedList.size} 页应用「${targetFilter.label}」")
                            }
                        }
                    },
                    onRotateActive = {
                        val idx = activePageIndex
                        if (idx in scanPages.indices) {
                            val cur = scanPages[idx]
                            val updated = cur.copy(rotationDeg = (cur.rotationDeg + 90) % 360)
                            scanPages = scanPages.mapIndexed { i, p -> if (i == idx) updated else p }
                            rerenderScanPage(idx, updated)
                        }
                    },
                    onMovePage = { delta ->
                        val idx = activePageIndex
                        val target = idx + delta
                        if (idx in scanPages.indices && target in scanPages.indices) {
                            val mutable = scanPages.toMutableList()
                            val moved = mutable.removeAt(idx)
                            mutable.add(target, moved)
                            scanPages = mutable
                            activePageIndex = target
                        }
                    },
                    onDeleteActivePage = {
                        val idx = activePageIndex
                        if (idx in scanPages.indices) {
                            scanPages = scanPages.filterIndexed { i, _ -> i != idx }
                            activePageIndex = min(idx, max(0, scanPages.lastIndex))
                        }
                    },
                    onExportPdf = {
                        if (scanPages.isEmpty()) return@ScannerSubTabContent
                        scope.launch {
                            busyMessage = "正在生成多页高清 PDF..."
                            val res = withContext(Dispatchers.IO) {
                                val bitmaps = scanPages.mapNotNull { StudioBitmapEngine.loadBitmapFromFile(it.processedPath, 1800) }
                                if (bitmaps.isEmpty()) {
                                    Result.failure<ConvertedFileRecord>(IllegalStateException("没有可导出的扫描页面"))
                                } else {
                                    try {
                                        val pdfBytes = AndroidDocHubBridge.exportPagesToPdf(
                                            pages = bitmaps,
                                            mode = PdfPageSizeMode.A4_PORTRAIT,
                                            quality = 88,
                                            watermarkText = scanWatermark
                                        ).getOrThrow()
                                        val safeName = sanitizeDocFileName(docTitle, "扫描文档") + ".pdf"
                                        recordExportedFile(pdfBytes, safeName, "pdf", "文档扫描", true, MIME_PDF)
                                    } finally {
                                        bitmaps.forEach { it.recycle() }
                                    }
                                }
                            }
                            busyMessage = ""
                            res.onSuccess { rec ->
                                postMessage("已导出多页 PDF：${rec.title}（${formatDocBytes(rec.sizeBytes)}）")
                                onShareFile(File(rec.filePath), MIME_PDF)
                            }.onFailure { err -> postMessage("导出 PDF 失败：${err.message}") }
                        }
                    },
                    onExportDocx = {
                        if (scanPages.isEmpty()) return@ScannerSubTabContent
                        scope.launch {
                            busyMessage = "正在识别扫描页并生成 Word (.docx)..."
                            val res = withContext(Dispatchers.IO) {
                                val bitmaps = scanPages.mapNotNull { StudioBitmapEngine.loadBitmapFromFile(it.processedPath, 1800) }
                                if (bitmaps.isEmpty()) {
                                    Result.failure<ConvertedFileRecord>(IllegalStateException("没有可导出的扫描页面"))
                                } else {
                                    try {
                                        val ocrRes = AndroidDocHubBridge.batchRecognizeOcr(bitmaps, pageBreak = true).getOrNull()
                                        val paragraphs = ocrRes?.formattedText
                                            ?.split('\n')
                                            ?.map { it.trim() }
                                            ?.filter { it.isNotEmpty() }
                                            .orEmpty()
                                        val jpegs = if (pdfEmbedOriginalImages) {
                                            bitmaps.map { b ->
                                                Triple(
                                                    StudioBitmapEngine.encodeBitmapBytes(b, ExportImageFormat.JPEG, 84),
                                                    b.width,
                                                    b.height
                                                )
                                            }
                                        } else {
                                            emptyList()
                                        }
                                        val titleClean = sanitizeDocFileName(docTitle, "扫描文档")
                                        val docxBytes = OfficeOpenXmlExporter.buildDocx(
                                            title = titleClean,
                                            paragraphs = paragraphs,
                                            tables = if (docxExtractTables) listOfNotNull(ocrRes?.table) else emptyList(),
                                            embeddedPageJpegs = jpegs,
                                            includeImages = pdfEmbedOriginalImages,
                                            formulas = ocrRes?.formulas.orEmpty(),
                                            twoColumnLayout = (ocrRes?.columnLayoutCount ?: 1) >= 2
                                        )
                                        recordExportedFile(docxBytes, "$titleClean.docx", "docx", "扫描转Word", true, MIME_DOCX)
                                    } finally {
                                        bitmaps.forEach { it.recycle() }
                                    }
                                }
                            }
                            busyMessage = ""
                            res.onSuccess { rec ->
                                postMessage("已生成 Word 文档：${rec.title}")
                                onShareFile(File(rec.filePath), MIME_DOCX)
                            }.onFailure { err -> postMessage("导出 Word 失败：${err.message}") }
                        }
                    },
                    onExportPptx = {
                        if (scanPages.isEmpty()) return@ScannerSubTabContent
                        val mode = pptxLayoutMode
                        scope.launch {
                            busyMessage = "正在将 ${scanPages.size} 页扫描件生成 PPT（${mode.label}）..."
                            val res = withContext(Dispatchers.IO) {
                                val bitmaps = scanPages.mapNotNull { StudioBitmapEngine.loadBitmapFromFile(it.processedPath, 1800) }
                                if (bitmaps.isEmpty()) {
                                    Result.failure<ConvertedFileRecord>(IllegalStateException("没有可导出的扫描页面"))
                                } else {
                                    try {
                                        val titleClean = sanitizeDocFileName(docTitle, "扫描演示")
                                        val pptxBytes = AndroidDocHubBridge.exportPagesToEditablePptx(
                                            title = titleClean,
                                            pages = bitmaps,
                                            layoutMode = mode,
                                            quality = 88
                                        ).getOrThrow()
                                        recordExportedFile(pptxBytes, "$titleClean.pptx", "pptx", "扫描转PPT(${mode.label})", true, MIME_PPTX)
                                    } finally {
                                        bitmaps.forEach { it.recycle() }
                                    }
                                }
                            }
                            busyMessage = ""
                            res.onSuccess { rec ->
                                postMessage("已导出 PPT（${mode.label}）：${rec.title}")
                                onShareFile(File(rec.filePath), MIME_PPTX)
                            }.onFailure { err -> postMessage("导出 PPT 失败：${err.message}") }
                        }
                    },
                    onSavePagesToGallery = {
                        if (scanPages.isEmpty()) return@ScannerSubTabContent
                        scope.launch {
                            busyMessage = "正在将 ${scanPages.size} 页扫描件存至系统相册..."
                            val savedCount = withContext(Dispatchers.IO) {
                                val base = sanitizeDocFileName(docTitle, "扫描文档")
                                var count = 0
                                scanPages.forEachIndexed { idx, p ->
                                    val bmp = StudioBitmapEngine.loadBitmapFromFile(p.processedPath, 2200) ?: return@forEachIndexed
                                    val jpg = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, 92)
                                    bmp.recycle()
                                    if (StudioBitmapEngine.saveImageToGallery(appContext, jpg, "${base}_P${idx + 1}.jpg", "image/jpeg").isSuccess) {
                                        count++
                                    }
                                }
                                count
                            }
                            busyMessage = ""
                            postMessage("已将 $savedCount 页高清扫描件保存至系统相册")
                        }
                    },
                    onSaveScannedDoc = {
                        if (scanPages.isEmpty()) return@ScannerSubTabContent
                        val now = System.currentTimeMillis()
                        val record = ScannedDocumentRecord(
                            id = "doc_${UUID.randomUUID().toString().take(8)}",
                            title = docTitle.trim().ifEmpty { defaultTimestampTitle("扫描文档") },
                            folderName = "默认文档",
                            pages = scanPages.map { p ->
                                ScannedPageItem(
                                    id = p.id,
                                    originalPath = p.originalPath,
                                    processedPath = p.processedPath,
                                    quad = p.quad,
                                    filter = p.filter,
                                    rotationDeg = p.rotationDeg,
                                    ocrText = p.ocrText
                                )
                            },
                            createdAtMs = now,
                            updatedAtMs = now,
                            watermarkText = scanWatermark
                        )
                        val updated = listOf(record) + scannedDocs.filterNot { it.id == record.id }
                        scannedDocs = updated
                        scope.launch(Dispatchers.IO) {
                            AndroidDocHubBridge.saveScannedDocs(appContext, updated)
                        }
                        postMessage("已保存到本地扫描文档库「${record.title}」（${record.pages.size} 页）")
                    },
                    onUploadScannedPdfToCloud = {
                        if (scanPages.isEmpty()) return@ScannerSubTabContent
                        if (allCloudSources.isEmpty()) {
                            postMessage("请先快捷连接阿里云盘、百度网盘或 NAS 网盘源")
                            showQuickCloudSetupDialog = true
                            return@ScannerSubTabContent
                        }
                        scope.launch {
                            busyMessage = "正在打包多页 PDF 准备上传网盘..."
                            val res = withContext(Dispatchers.IO) {
                                val bitmaps = scanPages.mapNotNull { StudioBitmapEngine.loadBitmapFromFile(it.processedPath, 1800) }
                                if (bitmaps.isEmpty()) {
                                    Result.failure<ByteArray>(IllegalStateException("没有可上传的扫描页"))
                                } else {
                                    try {
                                        AndroidDocHubBridge.exportPagesToPdf(bitmaps, PdfPageSizeMode.A4_PORTRAIT, 86, scanWatermark)
                                    } finally {
                                        bitmaps.forEach { it.recycle() }
                                    }
                                }
                            }
                            busyMessage = ""
                            res.onSuccess { bytes ->
                                pendingCloudUpload = PendingCloudUploadPayload(
                                    fileName = sanitizeDocFileName(docTitle, "扫描文档") + ".pdf",
                                    bytes = bytes,
                                    mimeType = MIME_PDF
                                )
                            }.onFailure { err -> postMessage("打包 PDF 失败：${err.message}") }
                        }
                    }
                )

                1 -> OcrTableSubTabContent(
                    ocrSourceCount = ocrSourceCount,
                    ocrRawText = ocrRawText,
                    ocrEditedText = ocrEditedText,
                    ocrCharCount = ocrCharCount,
                    ocrColumnLayoutCount = ocrColumnLayoutCount,
                    addCjkSpacing = addCjkSpacing,
                    normalizePunct = normalizePunct,
                    removeBlankLines = removeBlankLines,
                    ocrFields = ocrFields,
                    ocrFormulas = ocrFormulas,
                    onAddOrUpdateFormula = { fm ->
                        ocrFormulas = listOf(fm) + ocrFormulas.filterNot { it.latex == fm.latex }
                        postMessage("已解析${fm.kind.label}：可一键复制 LaTeX / MathML 或导出含公式 Word")
                    },
                    onExportFormulaDocx = { formulasToEmbed ->
                        scope.launch {
                            busyMessage = "正在生成内嵌原生公式的可编辑 Word (.docx)..."
                            val res = withContext(Dispatchers.IO) {
                                val title = defaultTimestampTitle("公式与识字结果")
                                val paragraphs = ocrEditedText.split('\n').map { it.trim() }.filter { it.isNotEmpty() }
                                val tables = if (editableTableRows.isNotEmpty()) {
                                    listOf(RecognizedTable(editableTableRows, editableTableRows.maxOfOrNull { it.size } ?: 1, ocrTableMerges))
                                } else emptyList()
                                val bytes = OfficeOpenXmlExporter.buildDocx(
                                    title = title,
                                    paragraphs = paragraphs,
                                    tables = tables,
                                    formulas = formulasToEmbed,
                                    twoColumnLayout = ocrColumnLayoutCount >= 2
                                )
                                recordExportedFile(bytes, "$title.docx", "docx", "公式Word导出", true, MIME_DOCX)
                            }
                            busyMessage = ""
                            res.onSuccess { rec ->
                                postMessage("已导出含原生公式的 Word 文档：${rec.title}")
                                onShareFile(File(rec.filePath), MIME_DOCX)
                            }.onFailure { err -> postMessage("导出失败：${err.message}") }
                        }
                    },
                    editableTableRows = editableTableRows,
                    showTableEditor = showTableEditor,
                    translatedText = translatedText,
                    translateTargetLang = translateTargetLang,
                    hasTranslateSupport = onTranslateText != null,
                    hasActiveScanPages = scanPages.isNotEmpty(),
                    onPickSingleImage = { ocrSingleImagePicker.launch("image/*") },
                    onPickBatchImages = { ocrBatchImagePicker.launch("image/*") },
                    onRecognizeCurrentScanPages = {
                        if (scanPages.isEmpty()) return@OcrTableSubTabContent
                        scope.launch {
                            busyMessage = "正在识别当前 ${scanPages.size} 页扫描件并自动检测页码顺序..."
                            val res = withContext(Dispatchers.IO) {
                                val bitmaps = scanPages.mapNotNull { StudioBitmapEngine.loadBitmapFromFile(it.processedPath, 2000) }
                                if (bitmaps.isEmpty()) {
                                    Result.failure<OcrStructuredResult>(IllegalStateException("无法载入扫描页面"))
                                } else {
                                    try {
                                        AndroidDocHubBridge.batchRecognizeOcr(bitmaps, pageBreak = true)
                                    } finally {
                                        bitmaps.forEach { it.recycle() }
                                    }
                                }
                            }
                            busyMessage = ""
                            res.onSuccess { data ->
                                applyOcrResult(data, scanPages.size)
                                val reorder = DocUltimateV17Engine.reorderScannedBookPages(scanPages.map { it.ocrText })
                                val gapHint = if (reorder.missingPageNumbers.isNotEmpty()) {
                                    "（检测到可能缺页：${reorder.missingPageNumbers.joinToString(",")}）"
                                } else ""
                                val planHint = if (data.rawText.isNotEmpty()) {
                                    val plan = CloudVaultV17Client.planChunkedUpload("scan_ocr.txt", data.rawText.toByteArray())
                                    " · 云端分片就绪(${plan.chunks.size}片)"
                                } else ""
                                postMessage("已识别 ${scanPages.size} 页扫描件：共 ${data.charCount} 字$gapHint$planHint")
                            }.onFailure { err -> postMessage("识别扫描件失败：${err.message}") }
                        }
                    },
                    onEditedTextChange = {
                        ocrEditedText = it
                        ocrCharCount = it.length
                    },
                    onToggleCjkSpacing = { addCjkSpacing = !addCjkSpacing },
                    onToggleNormalizePunct = { normalizePunct = !normalizePunct },
                    onToggleRemoveBlankLines = { removeBlankLines = !removeBlankLines },
                    onApplyFormatting = {
                        val src = ocrRawText.ifBlank { ocrEditedText }
                        if (src.isNotBlank()) {
                            ocrEditedText = DocScannerAlgorithms.cleanAndFormatOcrText(
                                raw = src,
                                addCjkSpacing = addCjkSpacing,
                                normalizePunctuation = normalizePunct,
                                removeBlankLines = removeBlankLines
                            )
                            ocrCharCount = ocrEditedText.length
                            postMessage("已按所选排版规则整理全文")
                        }
                    },
                    onTranslateTargetChange = { translateTargetLang = it },
                    onRunTranslate = {
                        val translator = onTranslateText ?: return@OcrTableSubTabContent
                        if (ocrEditedText.isBlank()) {
                            postMessage("请先识别或输入待翻译文本")
                            return@OcrTableSubTabContent
                        }
                        scope.launch {
                            busyMessage = "正在翻译为${translateTargetLang}..."
                            val res = translator(ocrEditedText, translateTargetLang)
                            busyMessage = ""
                            res.onSuccess { tr ->
                                translatedText = tr
                                postMessage("翻译完成")
                            }.onFailure { err -> postMessage("翻译失败：${err.message}") }
                        }
                    },
                    onCopyText = onCopyText,
                    onExportTextFile = { ext ->
                        if (ocrEditedText.isBlank()) return@OcrTableSubTabContent
                        scope.launch {
                            val title = defaultTimestampTitle("识字结果")
                            val res = withContext(Dispatchers.IO) {
                                when (ext) {
                                    "docx" -> {
                                        val paragraphs = ocrEditedText.split('\n').map { it.trim() }.filter { it.isNotEmpty() }
                                        val tables = if (editableTableRows.isNotEmpty()) {
                                            listOf(RecognizedTable(editableTableRows, editableTableRows.maxOfOrNull { it.size } ?: 1, ocrTableMerges))
                                        } else emptyList()
                                        val bytes = OfficeOpenXmlExporter.buildDocx(
                                            title = title,
                                            paragraphs = paragraphs,
                                            tables = tables,
                                            formulas = ocrFormulas,
                                            twoColumnLayout = ocrColumnLayoutCount >= 2
                                        )
                                        recordExportedFile(bytes, "$title.docx", "docx", "识字转Word", true, MIME_DOCX)
                                    }
                                    "md" -> {
                                        val md = "# $title\n\n$ocrEditedText"
                                        recordExportedFile(md.toByteArray(Charsets.UTF_8), "$title.md", "md", "识字导出", true, "text/markdown")
                                    }
                                    else -> {
                                        recordExportedFile(ocrEditedText.toByteArray(Charsets.UTF_8), "$title.txt", "txt", "识字导出", true, "text/plain")
                                    }
                                }
                            }
                            res.onSuccess { rec ->
                                postMessage("已导出：${rec.title}")
                                val mime = when (ext) {
                                    "docx" -> MIME_DOCX
                                    "md" -> "text/markdown"
                                    else -> "text/plain"
                                }
                                onShareFile(File(rec.filePath), mime)
                            }.onFailure { err -> postMessage("导出失败：${err.message}") }
                        }
                    },
                    onToggleTableEditor = {
                        if (!showTableEditor && editableTableRows.isEmpty()) {
                            editableTableRows = buildInitialTableFromText(ocrEditedText)
                        }
                        showTableEditor = !showTableEditor
                    },
                    onTapTableCell = { r, c -> editingCell = r to c },
                    onAddTableRow = {
                        val cols = max(2, editableTableRows.maxOfOrNull { it.size } ?: 3)
                        editableTableRows = editableTableRows + listOf(List(cols) { "" })
                    },
                    onAddTableColumn = {
                        editableTableRows = if (editableTableRows.isEmpty()) {
                            listOf(listOf("列 1", "列 2"), listOf("", ""))
                        } else {
                            editableTableRows.mapIndexed { idx, row ->
                                row + if (idx == 0) "列 ${row.size + 1}" else ""
                            }
                        }
                    },
                    onRemoveLastTableRow = {
                        if (editableTableRows.size > 1) {
                            editableTableRows = editableTableRows.dropLast(1)
                        }
                    },
                    onRemoveLastTableColumn = {
                        val cols = editableTableRows.maxOfOrNull { it.size } ?: 0
                        if (cols > 1) {
                            editableTableRows = editableTableRows.map { row ->
                                if (row.size > 1) row.dropLast(1) else row
                            }
                        }
                    },
                    onExportTableXlsx = {
                        if (editableTableRows.isEmpty()) return@OcrTableSubTabContent
                        scope.launch {
                            busyMessage = "正在生成 Excel (.xlsx)..."
                            val res = withContext(Dispatchers.IO) {
                                val cols = max(1, editableTableRows.maxOfOrNull { it.size } ?: 1)
                                val norm = normalizeTableRows(editableTableRows, cols)
                                val bytes = OfficeOpenXmlExporter.buildXlsx("识别表格", RecognizedTable(norm, cols, ocrTableMerges))
                                val fname = "${defaultTimestampTitle("识字表格")}.xlsx"
                                recordExportedFile(bytes, fname, "xlsx", "表格识别", true, MIME_XLSX)
                            }
                            busyMessage = ""
                            res.onSuccess { rec ->
                                postMessage("已导出 Excel：${rec.title}")
                                onShareFile(File(rec.filePath), MIME_XLSX)
                            }.onFailure { err -> postMessage("导出 Excel 失败：${err.message}") }
                        }
                    },
                    onExportTableCsv = {
                        if (editableTableRows.isEmpty()) return@OcrTableSubTabContent
                        scope.launch {
                            val res = withContext(Dispatchers.IO) {
                                val cols = max(1, editableTableRows.maxOfOrNull { it.size } ?: 1)
                                val norm = normalizeTableRows(editableTableRows, cols)
                                val bytes = DocScannerAlgorithms.tableToCsvBytes(RecognizedTable(norm, cols))
                                val fname = "${defaultTimestampTitle("识字表格")}.csv"
                                recordExportedFile(bytes, fname, "csv", "表格识别", true, "text/csv")
                            }
                            res.onSuccess { rec ->
                                postMessage("已导出 CSV：${rec.title}")
                                onShareFile(File(rec.filePath), "text/csv")
                            }.onFailure { err -> postMessage("导出 CSV 失败：${err.message}") }
                        }
                    },
                    onCopyTableMarkdown = {
                        if (editableTableRows.isEmpty()) return@OcrTableSubTabContent
                        val cols = max(1, editableTableRows.maxOfOrNull { it.size } ?: 1)
                        val norm = normalizeTableRows(editableTableRows, cols)
                        val md = DocScannerAlgorithms.tableToMarkdown(RecognizedTable(norm, cols))
                        onCopyText("Markdown 表格", md)
                    },
                    ocrProofreadBitmap = ocrProofreadBitmap,
                    ocrSyncLines = ocrSyncLines,
                    selectedProofreadLineIdx = selectedProofreadLineIdx,
                    onSelectProofreadLineIdx = { selectedProofreadLineIdx = it },
                    onUpdateProofreadLineText = { idx, newTxt ->
                        ocrSyncLines = ocrSyncLines.mapIndexed { i, ln -> if (i == idx) ln.copy(text = newTxt) else ln }
                        ocrEditedText = ocrSyncLines.joinToString("\n") { it.text }
                        ocrCharCount = ocrEditedText.length
                    },
                    onExportMergedTablesXlsx = { mergeMode ->
                        if (editableTableRows.isEmpty()) return@OcrTableSubTabContent
                        scope.launch {
                            busyMessage = "正在按「${mergeMode.label}」生成单工作簿 Excel..."
                            val res = withContext(Dispatchers.IO) {
                                val cols = max(1, editableTableRows.maxOfOrNull { it.size } ?: 1)
                                val norm = normalizeTableRows(editableTableRows, cols)
                                val tbl = RecognizedTable(norm, cols, ocrTableMerges)
                                val bytes = AndroidDocHubBridge.exportMultiTablesMergedXlsxV18(
                                    tables = listOf("表格1" to tbl),
                                    mode = mergeMode,
                                    masterSheetName = "合并汇总表"
                                ).getOrThrow()
                                val fname = "${defaultTimestampTitle("多表合并")}.xlsx"
                                recordExportedFile(bytes, fname, "xlsx", "多表合并Excel", true, MIME_XLSX)
                            }
                            busyMessage = ""
                            res.onSuccess { rec ->
                                postMessage("已导出合并 Excel：${rec.title}")
                                onShareFile(File(rec.filePath), MIME_XLSX)
                            }.onFailure { err -> postMessage("多表合并导出失败：${err.message}") }
                        }
                    },
                    onNotify = { postMessage(it) }
                )

                2 -> PdfConverterSubTabContent(
                    convertedFiles = convertedFiles,
                    onStartVisualPdfEditor = { visualPdfEditorPicker.launch(arrayOf(MIME_PDF)) },
                    onStartReverseOfficeToPdf = {
                        reverseOfficeToPdfPicker.launch(
                            arrayOf(MIME_DOCX, MIME_XLSX, MIME_PPTX, "application/zip", "*/*")
                        )
                    },
                    onStartFullPdfTranslate = { showFullPdfTranslateDialog = true },
                    onStartContractStraddleSeal = {
                        straddleAndFormInitialTab = 0
                        showStraddleAndFormDialog = true
                    },
                    onStartPdfAcroFormFill = {
                        straddleAndFormInitialTab = 1
                        showStraddleAndFormDialog = true
                    },
                    onStartPdfDigitalSeal = { showDigitalSealV18Dialog = true },
                    onStartExamMistakeComposer = { showMistakeBankDialog = true },
                    onStartPdfToImages = { showPdfToImagesOptionsDialog = true },
                    onStartPdfToWord = { showPdfToWordOptionsDialog = true },
                    onStartPdfToExcel = {
                        pendingPdfOp = PdfConversionOp.PDF_TO_XLSX
                        singlePdfPicker.launch(arrayOf(MIME_PDF))
                    },
                    onStartPdfToPptx = { showPdfToPptxOptionsDialog = true },
                    onStartPdfToMarkdown = {
                        pendingPdfOp = PdfConversionOp.PDF_TO_MARKDOWN
                        singlePdfPicker.launch(arrayOf(MIME_PDF))
                    },
                    onStartMultiImagesToPdf = {
                        multiImgTarget = MultiImgExportTarget.PDF
                        multiImgConvertPicker.launch("image/*")
                    },
                    onStartMultiImagesToWord = {
                        multiImgTarget = MultiImgExportTarget.DOCX
                        multiImgConvertPicker.launch("image/*")
                    },
                    onStartMultiImagesToPptx = {
                        multiImgTarget = MultiImgExportTarget.PPTX
                        multiImgConvertPicker.launch("image/*")
                    },
                    onStartMergePdfs = {
                        mergePdfsPicker.launch(arrayOf(MIME_PDF))
                    },
                    onStartSplitPdf = { showPdfSplitDialog = true },
                    onStartCompressWatermarkPdf = { showPdfCompressDialog = true },
                    onStartEncryptPdf = { showPdfEncryptDialog = true },
                    onStartUnlockPdf = { showPdfUnlockDialog = true },
                    onStartTextToDoc = { showTextConvertDialog = true },
                    onShareConverted = { rec ->
                        val f = File(rec.filePath)
                        if (f.isFile) {
                            onShareFile(f, guessMimeFromExtension(rec.format))
                        } else {
                            postMessage("文件不存在或已被移除")
                        }
                    },
                    onUploadConverted = { rec ->
                        val f = File(rec.filePath)
                        if (!f.isFile) {
                            postMessage("本地文件不存在")
                        } else if (allCloudSources.isEmpty()) {
                            postMessage("请先快捷直连阿里云盘、百度网盘或 NAS 源")
                            showQuickCloudSetupDialog = true
                        } else {
                            scope.launch {
                                val bytes = withContext(Dispatchers.IO) { runCatching { f.readBytes() }.getOrNull() }
                                if (bytes != null) {
                                    pendingCloudUpload = PendingCloudUploadPayload(
                                        fileName = rec.title,
                                        bytes = bytes,
                                        mimeType = guessMimeFromExtension(rec.format)
                                    )
                                }
                            }
                        }
                    },
                    onDeleteConverted = { rec ->
                        runCatching { File(rec.filePath).delete() }
                        val updated = convertedFiles.filterNot { it.id == rec.id }
                        convertedFiles = updated
                        scope.launch(Dispatchers.IO) { AndroidDocHubBridge.saveConvertedFiles(appContext, updated) }
                        postMessage("已删除转换成品「${rec.title}」")
                    }
                )

                3 -> CloudDriveAndVaultSubTabContent(
                    mediaSources = allCloudSources,
                    removableDocCloudIds = docCloudSources.map { it.id }.toSet(),
                    selectedSource = selectedCloudSource,
                    currentRemoteDir = currentRemoteDir,
                    remoteDocs = remoteDocs,
                    cloudFilter = cloudFilter,
                    cloudSearchQuery = cloudSearchQuery,
                    cloudLoading = cloudLoading,
                    cloudError = cloudError,
                    vaultSyncStatusText = vaultSyncStatusText,
                    scannedDocs = scannedDocs,
                    convertedFiles = convertedFiles,
                    onSelectSource = { src ->
                        selectedSourceId = src.id
                        loadCloudDir(src, "/")
                    },
                    onOpenQuickCloudSetup = { showQuickCloudSetupDialog = true },
                    onOpenOAuthPkceAuth = { showOAuthPkceDialog = true },
                    onOpenCollectionShare = { showCollectionShareDialog = true },
                    onSyncDocVaultBidirectional = {
                        val src = selectedCloudSource
                        if (src == null) {
                            postMessage("请先连接阿里云盘、百度网盘、OneDrive 或 NAS 网盘源")
                            showQuickCloudSetupDialog = true
                        } else {
                            scope.launch {
                                busyMessage = "正在双向同步 ${src.name} 的 /PinShot-DocVault/ 文档库..."
                                val syncRes = AndroidDocHubBridge.syncDocVaultBidirectional(appContext, src)
                                val refreshedLocal = withContext(Dispatchers.IO) {
                                    AndroidDocHubBridge.loadConvertedFiles(appContext)
                                }
                                convertedFiles = refreshedLocal
                                busyMessage = ""
                                syncRes.onSuccess { report ->
                                    vaultSyncStatusText = report.summary
                                    postMessage(report.summary)
                                    loadCloudDir(src, currentRemoteDir)
                                }.onFailure { err ->
                                    postMessage("双向同步失败：${err.message}")
                                }
                            }
                        }
                    },
                    onConvertCloudOfficeToPdf = { item ->
                        val src = selectedCloudSource ?: return@CloudDriveAndVaultSubTabContent
                        scope.launch {
                            busyMessage = "正在下载「${item.name}」并离线排版转为 PDF..."
                            val res = withContext(Dispatchers.IO) {
                                AndroidDocHubBridge.downloadCloudDriveFile(appContext, src, item).mapCatching { file ->
                                    val (pdfBytes, parsed) = AndroidDocHubBridge.convertOfficeUriToPdf(
                                        appContext, Uri.fromFile(file), item.name
                                    ).getOrThrow()
                                    val stem = item.name.substringBeforeLast('.').ifBlank { "网盘文档" }
                                    recordExportedFile(pdfBytes, "$stem.pdf", "pdf", "网盘${parsed.format.label}转PDF", true, MIME_PDF).getOrThrow()
                                }
                            }
                            busyMessage = ""
                            res.onSuccess { rec ->
                                postMessage("已将网盘办公文档转为 PDF：${rec.title}")
                                onShareFile(File(rec.filePath), MIME_PDF)
                            }.onFailure { err -> postMessage("网盘办公文档转 PDF 失败：${err.message}") }
                        }
                    },
                    onDeleteDocCloudSource = { src ->
                        scope.launch {
                            val remaining = withContext(Dispatchers.IO) {
                                AndroidDocHubBridge.deleteDocCloudSource(appContext, src.id)
                            }
                            currentRemoteDir = "/"
                            docCloudSources = remaining
                            postMessage("已移除网盘源「${src.name}」")
                        }
                    },
                    onOpenCloudConfigTab = onOpenCloudConfigTab,
                    onNavigateUp = {
                        val src = selectedCloudSource ?: return@CloudDriveAndVaultSubTabContent
                        val parent = computeParentRemoteDir(currentRemoteDir)
                        loadCloudDir(src, parent)
                    },
                    onRefreshDir = {
                        val src = selectedCloudSource ?: return@CloudDriveAndVaultSubTabContent
                        loadCloudDir(src, currentRemoteDir)
                    },
                    onOpenDirectory = { item ->
                        val src = selectedCloudSource ?: return@CloudDriveAndVaultSubTabContent
                        loadCloudDir(src, item.remotePath)
                    },
                    onFilterChange = { cloudFilter = it },
                    onSearchChange = { cloudSearchQuery = it },
                    onUploadLocalDocHere = {
                        if (selectedCloudSource == null) {
                            postMessage("请先选择或配置网盘源")
                        } else {
                            cloudUploadLocalDocPicker.launch(arrayOf("*/*"))
                        }
                    },
                    onDownloadAndShareCloudItem = { item ->
                        val src = selectedCloudSource ?: return@CloudDriveAndVaultSubTabContent
                        scope.launch {
                            busyMessage = "正在从网盘下载「${item.name}」..."
                            val res = AndroidDocHubBridge.downloadCloudDriveFile(appContext, src, item)
                            busyMessage = ""
                            res.onSuccess { file ->
                                val mime = item.mimeType.ifBlank { guessMimeFromExtension(item.extension) }
                                onShareFile(file, mime)
                            }.onFailure { err -> postMessage("下载失败：${err.message}") }
                        }
                    },
                    onConvertCloudPdf = { item, targetFormat ->
                        val src = selectedCloudSource ?: return@CloudDriveAndVaultSubTabContent
                        scope.launch {
                            busyMessage = "正在下载并转换网盘 PDF 为 ${targetFormat.uppercase(Locale.ROOT)}..."
                            val res = withContext(Dispatchers.IO) {
                                AndroidDocHubBridge.downloadCloudDriveFile(appContext, src, item).mapCatching { file ->
                                    val pdfUri = Uri.fromFile(file)
                                    val baseTitle = item.name.substringBeforeLast('.').ifBlank { "网盘文档" }
                                    when (targetFormat) {
                                        "docx" -> {
                                            val (bytes, _) = AndroidDocHubBridge.convertPdfToDocx(
                                                appContext, pdfUri, baseTitle,
                                                embedOriginalImages = pdfEmbedOriginalImages,
                                                extractTables = docxExtractTables
                                            ).getOrThrow()
                                            val rec = recordExportedFile(bytes, "$baseTitle.docx", "docx", "网盘PDF转Word", true, MIME_DOCX).getOrThrow()
                                            rec to MIME_DOCX
                                        }
                                        "xlsx" -> {
                                            val (bytes, _) = AndroidDocHubBridge.convertPdfToXlsx(
                                                appContext, pdfUri, baseTitle.take(24)
                                            ).getOrThrow()
                                            val rec = recordExportedFile(bytes, "$baseTitle.xlsx", "xlsx", "网盘PDF转Excel", true, MIME_XLSX).getOrThrow()
                                            rec to MIME_XLSX
                                        }
                                        "pptx" -> {
                                            val (bytes, _) = AndroidDocHubBridge.convertPdfToPptx(
                                                appContext, pdfUri, baseTitle,
                                                quality = 86,
                                                layoutMode = pptxLayoutMode
                                            ).getOrThrow()
                                            val rec = recordExportedFile(bytes, "$baseTitle.pptx", "pptx", "网盘PDF转PPT", true, MIME_PPTX).getOrThrow()
                                            rec to MIME_PPTX
                                        }
                                        else -> {
                                            val pages = AndroidDocHubBridge.renderPdfPagesToBitmaps(appContext, pdfUri, 20, 1600).getOrThrow()
                                            var count = 0
                                            pages.forEachIndexed { idx, bmp ->
                                                val jpg = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, 92)
                                                bmp.recycle()
                                                if (StudioBitmapEngine.saveImageToGallery(appContext, jpg, "${baseTitle}_P${idx + 1}.jpg", "image/jpeg").isSuccess) {
                                                    count++
                                                }
                                            }
                                            null to "gallery:$count"
                                        }
                                    }
                                }
                            }
                            busyMessage = ""
                            res.onSuccess { (rec, mimeOrMsg) ->
                                if (rec != null) {
                                    postMessage("网盘文档转换成功：${rec.title}")
                                    onShareFile(File(rec.filePath), mimeOrMsg)
                                } else {
                                    val cnt = mimeOrMsg.removePrefix("gallery:")
                                    postMessage("已将网盘 PDF 转为 $cnt 张高清图片并存入相册")
                                }
                            }.onFailure { err -> postMessage("网盘文档转换失败：${err.message}") }
                        }
                    },
                    onImportCloudImageToScanner = { item, runOcr ->
                        val src = selectedCloudSource ?: return@CloudDriveAndVaultSubTabContent
                        scope.launch {
                            busyMessage = "正在从网盘下载「${item.name}」..."
                            val res = withContext(Dispatchers.IO) {
                                AndroidDocHubBridge.downloadCloudDriveFile(appContext, src, item).mapCatching { file ->
                                    val bmp = StudioBitmapEngine.loadBitmapFromFile(file.absolutePath, 2200)
                                        ?: error("无法解析网盘图片")
                                    try {
                                        if (runOcr) {
                                            AndroidDocHubBridge.recognizeStructuredOcr(bmp).getOrThrow() to null
                                        } else {
                                            null to ingestBitmapAsScanPage(bmp)
                                        }
                                    } finally {
                                        bmp.recycle()
                                    }
                                }
                            }
                            busyMessage = ""
                            res.onSuccess { (ocrData, scanPage) ->
                                if (ocrData != null) {
                                    applyOcrResult(ocrData, 1)
                                    selectedSubTab = 1
                                    postMessage("已识别网盘图片：共 ${ocrData.charCount} 字")
                                } else if (scanPage != null) {
                                    scanPages = scanPages + scanPage
                                    activePageIndex = scanPages.lastIndex
                                    selectedSubTab = 0
                                    postMessage("已导入网盘图片到文档扫描器")
                                }
                            }.onFailure { err -> postMessage("处理网盘图片失败：${err.message}") }
                        }
                    },
                    onOpenSavedScannedDoc = { record ->
                        val loaded = record.pages.map { p ->
                            ActiveScanPage(
                                id = p.id,
                                originalPath = p.originalPath,
                                processedPath = p.processedPath,
                                quad = p.quad,
                                filter = p.filter,
                                rotationDeg = p.rotationDeg,
                                ocrText = p.ocrText
                            )
                        }
                        if (loaded.isNotEmpty()) {
                            scanPages = loaded
                            activePageIndex = 0
                            docTitle = record.title
                            scanWatermark = record.watermarkText
                            selectedSubTab = 0
                            postMessage("已载入扫描文档「${record.title}」（${loaded.size} 页）")
                        }
                    },
                    onExportSavedScannedDocPdf = { record ->
                        scope.launch {
                            busyMessage = "正在导出「${record.title}」为 PDF..."
                            val res = withContext(Dispatchers.IO) {
                                val bitmaps = record.pages.mapNotNull { StudioBitmapEngine.loadBitmapFromFile(it.processedPath, 1800) }
                                if (bitmaps.isEmpty()) {
                                    Result.failure<ConvertedFileRecord>(IllegalStateException("扫描页面文件已丢失"))
                                } else {
                                    try {
                                        val bytes = AndroidDocHubBridge.exportPagesToPdf(
                                            bitmaps, PdfPageSizeMode.A4_PORTRAIT, 88, record.watermarkText
                                        ).getOrThrow()
                                        val fname = sanitizeDocFileName(record.title, "扫描文档") + ".pdf"
                                        recordExportedFile(bytes, fname, "pdf", "文档库导出", true, MIME_PDF)
                                    } finally {
                                        bitmaps.forEach { it.recycle() }
                                    }
                                }
                            }
                            busyMessage = ""
                            res.onSuccess { rec ->
                                postMessage("已导出 PDF：${rec.title}")
                                onShareFile(File(rec.filePath), MIME_PDF)
                            }.onFailure { err -> postMessage("导出失败：${err.message}") }
                        }
                    },
                    onDeleteSavedScannedDoc = { record ->
                        val updated = scannedDocs.filterNot { it.id == record.id }
                        scannedDocs = updated
                        scope.launch(Dispatchers.IO) { AndroidDocHubBridge.saveScannedDocs(appContext, updated) }
                        postMessage("已从文档库删除「${record.title}」")
                    },
                    onShareConvertedFile = { rec ->
                        val f = File(rec.filePath)
                        if (f.isFile) onShareFile(f, guessMimeFromExtension(rec.format)) else postMessage("本地文件不存在")
                    },
                    onUploadConvertedFileToCurrentDir = { rec ->
                        val src = selectedCloudSource
                        val f = File(rec.filePath)
                        if (src == null) {
                            postMessage("请先在上方选择网盘源")
                        } else if (!f.isFile) {
                            postMessage("本地文件不存在")
                        } else {
                            scope.launch {
                                busyMessage = "正在上传「${rec.title}」至 ${src.name}..."
                                val res = withContext(Dispatchers.IO) {
                                    runCatching {
                                        val bytes = f.readBytes()
                                        AndroidDocHubBridge.uploadFileToCloudDrive(
                                            src, currentRemoteDir, rec.title, bytes, guessMimeFromExtension(rec.format), appContext
                                        ).getOrThrow()
                                    }
                                }
                                busyMessage = ""
                                res.onSuccess { path ->
                                    postMessage("已上传至网盘：$path")
                                    loadCloudDir(src, currentRemoteDir)
                                }.onFailure { err -> postMessage("上传失败：${err.message}") }
                            }
                        }
                    },
                    onDeleteConvertedFile = { rec ->
                        runCatching { File(rec.filePath).delete() }
                        val updated = convertedFiles.filterNot { it.id == rec.id }
                        convertedFiles = updated
                        scope.launch(Dispatchers.IO) { AndroidDocHubBridge.saveConvertedFiles(appContext, updated) }
                        postMessage("已删除「${rec.title}」")
                    },
                    onSaveVaultDownloadedFile = { bytes, fname, fmt, tag, mime ->
                        recordExportedFile(bytes, fname, fmt, tag, true, mime)
                    },
                    onShareRawFile = onShareFile,
                    onSetBusy = { busyMessage = it },
                    onNotify = { postMessage(it) }
                )

                else -> VerticalProToolsSubTabContent(
                    onSaveExportedBytes = { bytes, fileName, fmt, tag, mime ->
                        recordExportedFile(bytes, fileName, fmt, tag, true, mime)
                    },
                    onShareFile = onShareFile,
                    onCopyText = onCopyText,
                    onSetBusy = { busyMessage = it },
                    onNotify = { postMessage(it) }
                )
            }
        }
    }

    // =========================================================================
    // Dialogs & Modal Sheets
    // =========================================================================

    if (showMistakeBankDialog) {
        ExamMistakeBankDialog(
            activeScanBitmapPaths = scanPages.map { it.originalPath },
            onSavePracticePdf = { bytes, fileName ->
                recordExportedFile(bytes, fileName, "pdf", "错题练习卷", true, MIME_PDF)
            },
            onShareFile = onShareFile,
            onNotify = { postMessage(it) },
            onDismiss = { showMistakeBankDialog = false }
        )
    }

    if (showDualAntiGlareDialog) {
        DualShotAntiGlareDialog(
            onAddFusedToScanner = { fusedBmp ->
                showDualAntiGlareDialog = false
                scope.launch {
                    busyMessage = "正在将无反光合成证件照导入扫描工作台..."
                    val pageRes = withContext(Dispatchers.IO) {
                        runCatching {
                            try {
                                ingestBitmapAsScanPage(fusedBmp)
                            } finally {
                                fusedBmp.recycle()
                            }
                        }
                    }
                    busyMessage = ""
                    pageRes.onSuccess { newPage ->
                        scanPages = scanPages + newPage
                        activePageIndex = scanPages.lastIndex
                        selectedSubTab = 0
                        postMessage("已合成无反光证件扫描页并加入列表（当前共 ${scanPages.size} 页）")
                    }.onFailure { err ->
                        postMessage("导入无反光合成图失败：${err.message}")
                    }
                }
            },
            onNotify = { postMessage(it) },
            onDismiss = { showDualAntiGlareDialog = false }
        )
    }

    if (showFullPdfTranslateDialog) {
        PdfFullTranslationDialog(
            onTranslateText = onTranslateText,
            onSaveExportedPdf = { bytes, fileName ->
                recordExportedFile(bytes, fileName, "pdf", "PDF双语翻译", true, MIME_PDF)
            },
            onShareFile = onShareFile,
            onNotify = { postMessage(it) },
            onDismiss = { showFullPdfTranslateDialog = false }
        )
    }

    if (showStraddleAndFormDialog) {
        PdfStraddleSealAndAcroFormDialog(
            initialTab = straddleAndFormInitialTab,
            onSaveExportedPdf = { bytes, fileName, tag ->
                val enhanced = if (tag == "PDF表单填写") {
                    bytes
                } else {
                    DocUltimateV18Engine.appendLosslessAcroFormUpdateV18(
                        bytes,
                        listOf(IncrementalAcroFieldSpec("pinshot_verified", tag, 0, 36f, 24f, 160f, 18f))
                    ).getOrDefault(bytes)
                }
                recordExportedFile(enhanced, fileName, "pdf", tag, true, MIME_PDF)
            },
            onShareFile = onShareFile,
            onNotify = { postMessage(it) },
            onDismiss = { showStraddleAndFormDialog = false }
        )
    }

    if (showDigitalSealV18Dialog) {
        PdfDigitalSealV18Dialog(
            onSaveSignedPdf = { bytes, fileName, tag ->
                recordExportedFile(bytes, fileName, "pdf", tag, true, MIME_PDF)
            },
            onShareFile = onShareFile,
            onNotify = { postMessage(it) },
            onDismiss = { showDigitalSealV18Dialog = false }
        )
    }

    val editingPdfUri = visualEditPdfUri
    if (editingPdfUri != null) {
        VisualPdfPageEditorDialog(
            pdfUri = editingPdfUri,
            initialTitle = visualEditPdfTitle.ifBlank { "PDF文档" },
            onDismiss = { visualEditPdfUri = null },
            onSaveEditedPdf = { pdfBytes, fileName ->
                visualEditPdfUri = null
                scope.launch {
                    val saved = recordExportedFile(pdfBytes, fileName, "pdf", "PDF可视化精编", true, MIME_PDF)
                    saved.onSuccess { rec ->
                        postMessage("已保存精编盖章后的标准 PDF：${rec.title}（${formatDocBytes(rec.sizeBytes)}）")
                        onShareFile(File(rec.filePath), MIME_PDF)
                    }.onFailure { err ->
                        postMessage("保存精编 PDF 失败：${err.message}")
                    }
                }
            },
            onNotify = { postMessage(it) }
        )
    }

    if (showOAuthPkceDialog) {
        OAuthPkceCloudAuthDialog(
            initialSource = selectedCloudSource,
            onDismiss = { showOAuthPkceDialog = false },
            onAuthorizedAndSaved = { savedSrc, _ ->
                showOAuthPkceDialog = false
                scope.launch {
                    docCloudSources = withContext(Dispatchers.IO) {
                        AndroidDocHubBridge.loadDocCloudSources(appContext)
                    }
                    selectedSourceId = savedSrc.id
                    selectedSubTab = 3
                    loadCloudDir(savedSrc, "/")
                    postMessage("已完成「${savedSrc.name}」安全授权并启用后台静默续期")
                }
            },
            onNotify = { postMessage(it) }
        )
    }

    if (showLiveCameraDialog) {
        LiveDocumentCameraDialog(
            initialAutoShutter = liveAutoShutterEnabled,
            existingPageCount = scanPages.size,
            onAutoShutterChanged = { enabled ->
                liveAutoShutterEnabled = enabled
                liveEdgeTracker.reset()
                liveEdgeState = null
            },
            onPhotoCaptured = { camFile, liveQuad ->
                scope.launch {
                    busyMessage = if (bookScanModeEnabled) "正在双页拆书与书脊曲面展平..." else "正在自动切边与文档增白..."
                    val res = withContext(Dispatchers.IO) {
                        runCatching {
                            val bmp = StudioBitmapEngine.loadBitmapFromFile(camFile.absolutePath, 2400)
                                ?: error("无法解析实时拍摄的照片")
                            val pages = if (bookScanModeEnabled) {
                                ingestBookSpreadAsPages(bmp)
                            } else {
                                listOf(ingestBitmapAsScanPage(bmp, fallbackQuad = liveQuad))
                            }
                            bmp.recycle()
                            runCatching { camFile.delete() }
                            pages
                        }
                    }
                    busyMessage = ""
                    res.onSuccess { pages ->
                        scanPages = scanPages + pages
                        activePageIndex = scanPages.lastIndex
                        quadEditMode = false
                        val lastPage = pages.last()
                        val meaningful = lastPage.quad != ScanQuad.FULL
                        liveEdgeState = liveEdgeTracker.update(lastPage.quad, isValidDocument = meaningful)
                        postMessage(
                            if (bookScanModeEnabled) "已连续拍摄并拆分为左右双页（当前共 ${scanPages.size} 页）"
                            else "已连续拍摄并自动切边（当前共 ${scanPages.size} 页）"
                        )
                    }.onFailure { err ->
                        runCatching { camFile.delete() }
                        postMessage("扫描页处理失败：${err.message}")
                    }
                }
            },
            onFallbackToSystemCamera = {
                showLiveCameraDialog = false
                startCameraCaptureInternal()
            },
            onDismiss = { showLiveCameraDialog = false }
        )
    }

    if (showCollectionShareDialog) {
        val vaultToken = remember {
            cn.fwpt.pinshot.mobile.core.SecureSecretStore(appContext).getSecret("fwpt_oneid_access_token")
        }
        VaultFolderCollectionShareDialog(
            accessToken = vaultToken,
            defaultFolderPath = currentRemoteDir,
            onCopyLink = { url -> onCopyText("合集分享链接", url) },
            onDownloadedCollectionZip = { zipBytes, fname ->
                scope.launch {
                    val res = recordExportedFile(zipBytes, fname, "zip", "云合集ZIP", true, "application/zip")
                    res.onSuccess { rec ->
                        postMessage("已保存云空间合集压缩包：${rec.title}")
                        onShareFile(File(rec.filePath), "application/zip")
                    }.onFailure { err -> postMessage("保存合集压缩包失败：${err.message}") }
                }
            },
            onNotify = { postMessage(it) },
            onDismiss = { showCollectionShareDialog = false }
        )
    }

    if (showQuickCloudSetupDialog) {
        QuickCloudDriveSetupDialog(
            onDismiss = { showQuickCloudSetupDialog = false },
            onSaveSource = { cfg ->
                showQuickCloudSetupDialog = false
                scope.launch {
                    val savedList = withContext(Dispatchers.IO) {
                        AndroidDocHubBridge.saveDocCloudSource(appContext, cfg)
                    }
                    currentRemoteDir = "/"
                    docCloudSources = savedList
                    selectedSourceId = cfg.id
                    selectedSubTab = 3
                    postMessage("已安全保存网盘源「${cfg.name}」")
                }
            }
        )
    }

    if (showIdCardDialog) {
        IdCardA4ComposerDialog(
            onDismiss = { showIdCardDialog = false },
            onAddToScanner = { bmp, title ->
                showIdCardDialog = false
                scope.launch {
                    val file = withContext(Dispatchers.IO) {
                        AndroidDocHubBridge.saveBitmapToScannerDir(appContext, bmp, "idcard_a4")
                    }
                    bmp.recycle()
                    val page = ActiveScanPage(
                        id = "pg_${UUID.randomUUID().toString().take(8)}",
                        originalPath = file.absolutePath,
                        processedPath = file.absolutePath,
                        quad = ScanQuad.FULL,
                        filter = ScanEnhanceFilter.ORIGINAL,
                        rotationDeg = 0
                    )
                    scanPages = scanPages + page
                    activePageIndex = scanPages.lastIndex
                    docTitle = title
                    postMessage("已将「$title」加入扫描页列表")
                }
            },
            onExportPdf = { bmp, title ->
                showIdCardDialog = false
                scope.launch {
                    busyMessage = "正在导出证件 A4 PDF..."
                    val res = withContext(Dispatchers.IO) {
                        try {
                            val bytes = AndroidDocHubBridge.exportPagesToPdf(
                                listOf(bmp), PdfPageSizeMode.A4_PORTRAIT, 92
                            ).getOrThrow()
                            recordExportedFile(bytes, "$title.pdf", "pdf", "证件双面A4", true, MIME_PDF)
                        } finally {
                            bmp.recycle()
                        }
                    }
                    busyMessage = ""
                    res.onSuccess { rec ->
                        postMessage("已生成证件 A4 PDF：${rec.title}")
                        onShareFile(File(rec.filePath), MIME_PDF)
                    }.onFailure { err -> postMessage("导出失败：${err.message}") }
                }
            },
            onSaveGallery = { bmp, title ->
                showIdCardDialog = false
                scope.launch {
                    val res = withContext(Dispatchers.IO) {
                        try {
                            val jpg = StudioBitmapEngine.encodeBitmapBytes(bmp, ExportImageFormat.JPEG, 94)
                            StudioBitmapEngine.saveImageToGallery(appContext, jpg, "$title.jpg", "image/jpeg")
                        } finally {
                            bmp.recycle()
                        }
                    }
                    res.onSuccess { postMessage("证件 A4 排版图已存入系统相册") }
                        .onFailure { err -> postMessage("保存相册失败：${err.message}") }
                }
            }
        )
    }

    if (showSignatureDialog && activePageIndex in scanPages.indices) {
        val currentPage = scanPages[activePageIndex]
        SignaturePadDialog(
            initialStrokes = currentPage.rawSignaturePadStrokes,
            onDismiss = { showSignatureDialog = false },
            onConfirmStrokes = { rawPadStrokes, mappedPageStrokes ->
                showSignatureDialog = false
                val idx = activePageIndex
                if (idx in scanPages.indices) {
                    val updated = scanPages[idx].copy(
                        signatureStrokes = mappedPageStrokes,
                        rawSignaturePadStrokes = rawPadStrokes
                    )
                    scanPages = scanPages.mapIndexed { i, p -> if (i == idx) updated else p }
                    rerenderScanPage(idx, updated)
                    postMessage(if (mappedPageStrokes.isEmpty()) "已清除本页手写签名" else "已将手写电子签名盖章到当前页")
                }
            }
        )
    }

    // Table Cell Quick Edit Dialog
    val cellPos = editingCell
    if (cellPos != null && cellPos.first in editableTableRows.indices && cellPos.second in editableTableRows[cellPos.first].indices) {
        var cellDraft by remember(cellPos) { mutableStateOf(editableTableRows[cellPos.first][cellPos.second]) }
        AlertDialog(
            onDismissRequest = { editingCell = null },
            title = { Text("编辑单元格（第 ${cellPos.first + 1} 行 · 第 ${cellPos.second + 1} 列）", fontSize = 15.sp) },
            text = {
                OutlinedTextField(
                    value = cellDraft,
                    onValueChange = { cellDraft = it },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("单元格内容") }
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    editableTableRows = editableTableRows.mapIndexed { rIdx, row ->
                        if (rIdx != cellPos.first) row
                        else row.mapIndexed { cIdx, v -> if (cIdx == cellPos.second) cellDraft else v }
                    }
                    editingCell = null
                }) { Text("保存") }
            },
            dismissButton = {
                TextButton(onClick = { editingCell = null }) { Text("取消") }
            }
        )
    }

    // PDF -> Images Options Dialog
    if (showPdfToImagesOptionsDialog) {
        AlertDialog(
            onDismissRequest = { showPdfToImagesOptionsDialog = false },
            title = { Text("PDF 转高清图片") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("选择输出方式后，请选择要转换的 PDF 文档：", fontSize = 12.5.sp, color = StudioPalette.TextSecondary)
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("拼接为单张高清长图（关闭则逐页保存）", fontSize = 12.5.sp, modifier = Modifier.weight(1f))
                        Switch(checked = pdfToImagesLongStitch, onCheckedChange = { pdfToImagesLongStitch = it })
                    }
                }
            },
            confirmButton = {
                Button(onClick = {
                    showPdfToImagesOptionsDialog = false
                    pendingPdfOp = PdfConversionOp.PDF_TO_IMAGES
                    singlePdfPicker.launch(arrayOf(MIME_PDF))
                }) { Text("选择 PDF 开始") }
            },
            dismissButton = {
                TextButton(onClick = { showPdfToImagesOptionsDialog = false }) { Text("取消") }
            }
        )
    }

    // PDF -> Word Options Dialog
    if (showPdfToWordOptionsDialog) {
        AlertDialog(
            onDismissRequest = { showPdfToWordOptionsDialog = false },
            title = { Text("PDF 转可编辑 Word (.docx)") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("离线智能识别正文段落与二维表格，导出可直接编辑排版与单元格的 Word 文档。", fontSize = 12.5.sp, color = StudioPalette.TextSecondary)
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("自动提取并生成原生可编辑 Word 表格", fontSize = 12.5.sp, modifier = Modifier.weight(1f))
                        Switch(checked = docxExtractTables, onCheckedChange = { docxExtractTables = it })
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("同时嵌入原始页面图像（保留复杂版式）", fontSize = 12.5.sp, modifier = Modifier.weight(1f))
                        Switch(checked = pdfEmbedOriginalImages, onCheckedChange = { pdfEmbedOriginalImages = it })
                    }
                }
            },
            confirmButton = {
                Button(onClick = {
                    showPdfToWordOptionsDialog = false
                    pendingPdfOp = PdfConversionOp.PDF_TO_DOCX
                    singlePdfPicker.launch(arrayOf(MIME_PDF))
                }) { Text("选择 PDF 开始") }
            },
            dismissButton = {
                TextButton(onClick = { showPdfToWordOptionsDialog = false }) { Text("取消") }
            }
        )
    }

    // PDF -> PPTX Layout Mode Options Dialog
    if (showPdfToPptxOptionsDialog) {
        AlertDialog(
            onDismissRequest = { showPdfToPptxOptionsDialog = false },
            title = { Text("PDF 转可编辑 PPT (.pptx)") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("选择幻灯片版式后，选择要转换的 PDF 文档：", fontSize = 12.5.sp, color = StudioPalette.TextSecondary)
                    PptxLayoutMode.entries.forEach { mode ->
                        val selected = pptxLayoutMode == mode
                        Surface(
                            shape = RoundedCornerShape(10.dp),
                            color = if (selected) StudioPalette.BrandSoft else StudioPalette.Elevated,
                            border = BorderStroke(
                                1.dp,
                                if (selected) StudioPalette.BrandText else StudioPalette.BorderSubtle
                            ),
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .clickable { pptxLayoutMode = mode }
                        ) {
                            Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text(
                                    text = mode.label,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.Bold,
                                    color = if (selected) StudioPalette.BrandText else StudioPalette.TextPrimary
                                )
                                Text(
                                    text = mode.summary,
                                    fontSize = 11.sp,
                                    color = StudioPalette.TextMuted
                                )
                            }
                        }
                    }
                }
            },
            confirmButton = {
                Button(onClick = {
                    showPdfToPptxOptionsDialog = false
                    pendingPdfOp = PdfConversionOp.PDF_TO_PPTX
                    singlePdfPicker.launch(arrayOf(MIME_PDF))
                }) { Text("选择 PDF 开始") }
            },
            dismissButton = {
                TextButton(onClick = { showPdfToPptxOptionsDialog = false }) { Text("取消") }
            }
        )
    }

    // PDF Split Range Dialog
    if (showPdfSplitDialog) {
        val parsedPreview = remember(pdfSplitRangeInput) {
            DocScannerAlgorithms.parsePdfPageRange(pdfSplitRangeInput, 100)
        }
        val rangeInvalid = pdfSplitRangeInput.isNotBlank() && parsedPreview.isEmpty()
        AlertDialog(
            onDismissRequest = { showPdfSplitDialog = false },
            title = { Text("PDF 拆分提取") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("输入要提取的页码范围（如 1-3, 5, 8-10），留空则保留全部页：", fontSize = 12.sp, color = StudioPalette.TextSecondary)
                    OutlinedTextField(
                        value = pdfSplitRangeInput,
                        onValueChange = { pdfSplitRangeInput = it },
                        singleLine = true,
                        isError = rangeInvalid,
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("页码范围") },
                        placeholder = { Text("例如 1-3, 5") }
                    )
                    if (rangeInvalid) {
                        Text("页码范围格式无效，请使用数字、逗号与连字符（如 1-3, 5）", fontSize = 11.sp, color = StudioPalette.Danger)
                    } else if (pdfSplitRangeInput.isNotBlank()) {
                        val previewPages = parsedPreview.take(12).joinToString(", ") { "第${it + 1}页" }
                        Text("将提取：$previewPages${if (parsedPreview.size > 12) " 等共 ${parsedPreview.size} 页" else ""}", fontSize = 11.sp, color = StudioPalette.BrandText)
                    }
                }
            },
            confirmButton = {
                Button(
                    enabled = !rangeInvalid,
                    onClick = {
                        showPdfSplitDialog = false
                        pendingPdfOp = PdfConversionOp.PDF_SPLIT
                        singlePdfPicker.launch(arrayOf(MIME_PDF))
                    }
                ) { Text("选择 PDF 拆分") }
            },
            dismissButton = {
                TextButton(onClick = { showPdfSplitDialog = false }) { Text("取消") }
            }
        )
    }

    // PDF Compress & Watermark Dialog
    if (showPdfCompressDialog) {
        AlertDialog(
            onDismissRequest = { showPdfCompressDialog = false },
            title = { Text("PDF 压缩瘦身与防盗水印") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("压缩画质：${pdfCompressQuality.roundToInt()}%（越低体积越小）", fontSize = 12.5.sp)
                    Slider(
                        value = pdfCompressQuality,
                        onValueChange = { pdfCompressQuality = it },
                        valueRange = 40f..90f
                    )
                    Text("页面清晰度上限", fontSize = 12.sp, color = StudioPalette.TextMuted)
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        listOf(1000 to "轻巧", 1280 to "均衡", 1600 to "高清").forEach { (edge, label) ->
                            StudioChipButton(label, selected = pdfCompressMaxEdge == edge) {
                                pdfCompressMaxEdge = edge
                            }
                        }
                    }
                    OutlinedTextField(
                        value = pdfCompressWatermark,
                        onValueChange = { pdfCompressWatermark = it },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("防盗水印文字（选填）") },
                        placeholder = { Text("例如：仅供内部审阅，严禁外传") }
                    )
                }
            },
            confirmButton = {
                Button(onClick = {
                    showPdfCompressDialog = false
                    pendingPdfOp = PdfConversionOp.PDF_COMPRESS_WATERMARK
                    singlePdfPicker.launch(arrayOf(MIME_PDF))
                }) { Text("选择 PDF 处理") }
            },
            dismissButton = {
                TextButton(onClick = { showPdfCompressDialog = false }) { Text("取消") }
            }
        )
    }

    // PDF Encrypt Protection Dialog
    if (showPdfEncryptDialog) {
        AlertDialog(
            onDismissRequest = { showPdfEncryptDialog = false },
            title = { Text("PDF 加密保护") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        "设置打开密码后，任意 PDF 阅读器打开该文件时均需输入密码。请选择要加密保护的 PDF：",
                        fontSize = 12.sp,
                        color = StudioPalette.TextSecondary
                    )
                    OutlinedTextField(
                        value = pdfEncryptPasswordInput,
                        onValueChange = { pdfEncryptPasswordInput = it },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("设置打开密码") },
                        placeholder = { Text("请输入 4~32 位打开密码") }
                    )
                }
            },
            confirmButton = {
                Button(
                    enabled = pdfEncryptPasswordInput.trim().isNotEmpty(),
                    onClick = {
                        showPdfEncryptDialog = false
                        pendingPdfOp = PdfConversionOp.PDF_ENCRYPT
                        singlePdfPicker.launch(arrayOf(MIME_PDF))
                    }
                ) { Text("选择 PDF 并加密") }
            },
            dismissButton = {
                TextButton(onClick = { showPdfEncryptDialog = false }) { Text("取消") }
            }
        )
    }

    // PDF Unlock Password Dialog
    if (showPdfUnlockDialog) {
        AlertDialog(
            onDismissRequest = { showPdfUnlockDialog = false },
            title = { Text("PDF 密码解锁") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        "输入原 PDF 的打开密码，验证通过后将导出可直接阅读的无密码版本：",
                        fontSize = 12.sp,
                        color = StudioPalette.TextSecondary
                    )
                    OutlinedTextField(
                        value = pdfUnlockPasswordInput,
                        onValueChange = { pdfUnlockPasswordInput = it },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("原文档打开密码") },
                        placeholder = { Text("请输入当前 PDF 打开密码") }
                    )
                }
            },
            confirmButton = {
                Button(
                    enabled = pdfUnlockPasswordInput.trim().isNotEmpty(),
                    onClick = {
                        showPdfUnlockDialog = false
                        pendingPdfOp = PdfConversionOp.PDF_UNLOCK
                        singlePdfPicker.launch(arrayOf(MIME_PDF))
                    }
                ) { Text("选择 PDF 并解锁") }
            },
            dismissButton = {
                TextButton(onClick = { showPdfUnlockDialog = false }) { Text("取消") }
            }
        )
    }

    // Plain Text / Markdown -> Word / PDF Dialog
    if (showTextConvertDialog) {
        AlertDialog(
            onDismissRequest = { showTextConvertDialog = false },
            title = { Text("纯文本 / Markdown 转 Word 或 PDF") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = textConvertTitle,
                        onValueChange = { textConvertTitle = it },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("文档标题") }
                    )
                    OutlinedTextField(
                        value = textConvertBody,
                        onValueChange = { textConvertBody = it },
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 140.dp, max = 240.dp),
                        label = { Text("输入或粘贴文本 / Markdown 内容") }
                    )
                }
            },
            confirmButton = {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    OutlinedButton(onClick = {
                        if (textConvertBody.isBlank()) {
                            postMessage("请先输入正文内容")
                            return@OutlinedButton
                        }
                        showTextConvertDialog = false
                        scope.launch {
                            busyMessage = "正在生成 Word (.docx)..."
                            val res = withContext(Dispatchers.IO) {
                                val titleClean = sanitizeDocFileName(textConvertTitle, "新建文档")
                                val paragraphs = textConvertBody.split('\n').map { it.trim() }.filter { it.isNotEmpty() }
                                val bytes = OfficeOpenXmlExporter.buildDocx(titleClean, paragraphs)
                                recordExportedFile(bytes, "$titleClean.docx", "docx", "文本转Word", true, MIME_DOCX)
                            }
                            busyMessage = ""
                            res.onSuccess { rec ->
                                postMessage("已生成 Word：${rec.title}")
                                onShareFile(File(rec.filePath), MIME_DOCX)
                            }.onFailure { err -> postMessage("生成 Word 失败：${err.message}") }
                        }
                    }) { Text("导出 Word") }
                    Button(onClick = {
                        if (textConvertBody.isBlank()) {
                            postMessage("请先输入正文内容")
                            return@Button
                        }
                        showTextConvertDialog = false
                        scope.launch {
                            busyMessage = "正在排版生成 PDF..."
                            val res = withContext(Dispatchers.IO) {
                                val titleClean = sanitizeDocFileName(textConvertTitle, "新建文档")
                                AndroidDocHubBridge.convertTextToPdf(titleClean, textConvertBody).mapCatching { bytes ->
                                    recordExportedFile(bytes, "$titleClean.pdf", "pdf", "文本转PDF", true, MIME_PDF).getOrThrow()
                                }
                            }
                            busyMessage = ""
                            res.onSuccess { rec ->
                                postMessage("已生成 PDF：${rec.title}")
                                onShareFile(File(rec.filePath), MIME_PDF)
                            }.onFailure { err -> postMessage("生成 PDF 失败：${err.message}") }
                        }
                    }) { Text("导出 PDF") }
                }
            },
            dismissButton = {
                TextButton(onClick = { showTextConvertDialog = false }) { Text("取消") }
            }
        )
    }

    // Cloud Upload Target Picker Dialog
    val uploadPayload = pendingCloudUpload
    if (uploadPayload != null) {
        var targetSrcId by remember(uploadPayload) { mutableStateOf(selectedCloudSource?.id ?: allCloudSources.firstOrNull()?.id ?: "") }
        var targetDir by remember(uploadPayload) { mutableStateOf(currentRemoteDir.ifBlank { "/" }) }
        AlertDialog(
            onDismissRequest = { pendingCloudUpload = null },
            title = { Text("上传到网盘 / NAS") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(
                        "文件：${uploadPayload.fileName}（${formatDocBytes(uploadPayload.bytes.size.toLong())}）",
                        fontSize = 12.sp,
                        color = StudioPalette.TextSecondary
                    )
                    if (allCloudSources.isEmpty()) {
                        Text("尚未配置任何网盘或 NAS 源。", fontSize = 12.sp, color = StudioPalette.Danger)
                    } else {
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            allCloudSources.forEach { src ->
                                StudioChipButton(src.name, selected = src.id == targetSrcId) {
                                    targetSrcId = src.id
                                    targetDir = "/"
                                }
                            }
                        }
                        OutlinedTextField(
                            value = targetDir,
                            onValueChange = { targetDir = it },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                            label = { Text("目标远程目录") }
                        )
                    }
                }
            },
            confirmButton = {
                Button(
                    enabled = allCloudSources.isNotEmpty(),
                    onClick = {
                        val src = allCloudSources.firstOrNull { it.id == targetSrcId } ?: return@Button
                        val payload = uploadPayload
                        pendingCloudUpload = null
                        scope.launch {
                            busyMessage = "正在上传「${payload.fileName}」到 ${src.name}..."
                            val res = AndroidDocHubBridge.uploadFileToCloudDrive(
                                source = src,
                                remoteDir = targetDir,
                                fileName = payload.fileName,
                                bytes = payload.bytes,
                                mimeType = payload.mimeType,
                                context = appContext
                            )
                            busyMessage = ""
                            res.onSuccess { remotePath ->
                                postMessage("已上传至网盘：$remotePath")
                                if (selectedSubTab == 3 && selectedCloudSource?.id == src.id) {
                                    loadCloudDir(src, currentRemoteDir)
                                }
                            }.onFailure { err -> postMessage("上传网盘失败：${err.message}") }
                        }
                    }
                ) { Text("立即上传") }
            },
            dismissButton = {
                TextButton(onClick = { pendingCloudUpload = null }) { Text("取消") }
            }
        )
    }
}

// =============================================================================
// Tab 0 · Document Scanner Sub-Screen
// =============================================================================
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ScannerSubTabContent(
    scanPages: List<ActiveScanPage>,
    activePageIndex: Int,
    docTitle: String,
    watermarkText: String,
    quadEditMode: Boolean,
    bookScanModeEnabled: Boolean,
    liveAutoShutterEnabled: Boolean,
    liveEdgeState: LiveEdgeStabilityState?,
    pptxLayoutMode: PptxLayoutMode,
    docxIncludeImages: Boolean,
    docxExtractTables: Boolean,
    onSelectPptxLayoutMode: (PptxLayoutMode) -> Unit,
    onToggleDocxIncludeImages: () -> Unit,
    onToggleDocxExtractTables: () -> Unit,
    onToggleBookScanMode: (Boolean) -> Unit,
    onSplitActiveBookSpread: () -> Unit,
    onDecurveActiveBookPage: () -> Unit,
    onEraseFingersActivePage: () -> Unit,
    onSuppressMoireActivePage: () -> Unit,
    onOpenDualAntiGlare: () -> Unit,
    onOpenMistakeBank: () -> Unit,
    onToggleLiveAutoShutter: (Boolean) -> Unit,
    onDocTitleChange: (String) -> Unit,
    onWatermarkChange: (String) -> Unit,
    onApplyWatermarkToActive: () -> Unit,
    onToggleQuadEditMode: (Boolean) -> Unit,
    onSelectPage: (Int) -> Unit,
    onCameraCapture: () -> Unit,
    onSystemCameraCapture: () -> Unit,
    onImportPhotos: () -> Unit,
    onOpenIdCardComposer: () -> Unit,
    onOpenSignaturePad: () -> Unit,
    onUpdateQuad: (ScanQuad, Boolean) -> Unit,
    onAutoDetectQuad: () -> Unit,
    onResetFullQuad: () -> Unit,
    onSelectFilter: (ScanEnhanceFilter) -> Unit,
    onApplyFilterToAll: () -> Unit,
    onRotateActive: () -> Unit,
    onMovePage: (Int) -> Unit,
    onDeleteActivePage: () -> Unit,
    onExportPdf: () -> Unit,
    onExportDocx: () -> Unit,
    onExportPptx: () -> Unit,
    onSavePagesToGallery: () -> Unit,
    onSaveScannedDoc: () -> Unit,
    onUploadScannedPdfToCloud: () -> Unit
) {
    val activePage = scanPages.getOrNull(activePageIndex)

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        // Capture & Import Hero Bar
        StudioSectionCard {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                Button(
                    onClick = onCameraCapture,
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Icon(Icons.Default.CameraAlt, contentDescription = null, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(5.dp))
                    Text("实时扫描", fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
                }
                OutlinedButton(
                    onClick = onImportPhotos,
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Icon(Icons.Default.PhotoLibrary, contentDescription = null, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(5.dp))
                    Text("相册批量", fontSize = 12.5.sp)
                }
                OutlinedButton(
                    onClick = onOpenIdCardComposer,
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp),
                    contentPadding = STUDIO_BTN_PAD
                ) {
                    Icon(Icons.Default.Badge, contentDescription = null, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("证件 A4", fontSize = 12.sp)
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                OutlinedButton(
                    onClick = onOpenDualAntiGlare,
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp),
                    contentPadding = STUDIO_BTN_PAD
                ) {
                    Text("双拍防反光", fontSize = 12.sp)
                }
                OutlinedButton(
                    onClick = onOpenMistakeBank,
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp),
                    contentPadding = STUDIO_BTN_PAD
                ) {
                    Text("智能错题本组卷", fontSize = 12.sp)
                }
            }
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(9.dp))
                    .background(StudioPalette.Elevated)
                    .padding(horizontal = 10.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = if (liveAutoShutterEnabled) {
                            val st = liveEdgeState
                            if (st != null && st.shouldAutoCapture) {
                                "实时寻边稳拍 · 已锁定 (${st.steadyFrameCount}/${st.requiredSteadyFrames})"
                            } else if (st != null && st.isDocumentDetected) {
                                "实时寻边稳拍 · 稳定跟踪 (${st.steadyFrameCount}/${st.requiredSteadyFrames})"
                            } else {
                                "实时寻边稳拍 · 连续 3 帧稳定自动拍摄"
                            }
                        } else {
                            "实时寻边稳拍（手动快门模式）"
                        },
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = if (liveEdgeState?.shouldAutoCapture == true) StudioPalette.Success else StudioPalette.TextPrimary
                    )
                    Text(
                        "支持多页连拍、补光灯与实时绿色框寻边，也可切换系统相机",
                        fontSize = 10.5.sp,
                        color = StudioPalette.TextMuted
                    )
                }
                StudioChipButton("系统相机") { onSystemCameraCapture() }
                Switch(
                    checked = liveAutoShutterEnabled,
                    onCheckedChange = onToggleLiveAutoShutter
                )
            }
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(9.dp))
                    .background(StudioPalette.Elevated)
                    .padding(horizontal = 10.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = if (bookScanModeEnabled) "书籍双页拆拍模式 · 已开启" else "书籍双页拆拍模式（跨页自动拆左右页）",
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = if (bookScanModeEnabled) StudioPalette.BrandText else StudioPalette.TextPrimary
                    )
                    Text(
                        "自动识别书脊中缝拆分为左右两页，执行三维书页曲面展平、中缝消影与按书边缘手指消除",
                        fontSize = 10.5.sp,
                        color = StudioPalette.TextMuted
                    )
                }
                Switch(
                    checked = bookScanModeEnabled,
                    onCheckedChange = onToggleBookScanMode
                )
            }
            if (scanPages.isEmpty()) {
                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = StudioPalette.Stage,
                    border = BorderStroke(1.dp, StudioPalette.BorderSubtle),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(
                        modifier = Modifier.padding(18.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Text(
                            "拍摄或导入纸质文档、合同、发票、试卷或证件",
                            fontSize = 13.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            color = StudioPalette.TextPrimary
                        )
                        Text(
                            "支持自动四角透视校正、8 种专业增强滤镜、手写电子签名与防盗水印，一键输出高清多页 PDF 与可编辑 Word",
                            fontSize = 11.5.sp,
                            color = StudioPalette.TextMuted
                        )
                    }
                }
            }
        }

        if (activePage != null) {
            // Interactive Preview & 4-Corner Quad Editor Card
            StudioSectionCard {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    Text(
                        "第 ${activePageIndex + 1} / ${scanPages.size} 页 · ${activePage.filter.label}",
                        fontSize = 13.5.sp,
                        fontWeight = FontWeight.Bold,
                        color = StudioPalette.TextPrimary,
                        modifier = Modifier.weight(1f)
                    )
                    StudioChipButton("增强成片", selected = !quadEditMode) { onToggleQuadEditMode(false) }
                    StudioChipButton("四点切边", selected = quadEditMode) { onToggleQuadEditMode(true) }
                }

                if (quadEditMode) {
                    InteractiveQuadEditorStage(
                        originalPath = activePage.originalPath,
                        quad = activePage.quad,
                        onQuadChanged = onUpdateQuad
                    )
                } else {
                    AsyncFileThumbnail(
                        filePath = activePage.processedPath,
                        maxDim = 1400,
                        contentScale = ContentScale.Fit,
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(340.dp)
                            .border(1.dp, StudioPalette.BorderStrong, RoundedCornerShape(10.dp))
                    )
                }

                // Quick Geometry & Signature Controls
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    OutlinedButton(onClick = onAutoDetectQuad, contentPadding = STUDIO_BTN_PAD, shape = RoundedCornerShape(9.dp)) {
                        Icon(Icons.Default.AutoFixHigh, contentDescription = null, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("自动找边", fontSize = 11.5.sp)
                    }
                    OutlinedButton(onClick = onResetFullQuad, contentPadding = STUDIO_BTN_PAD, shape = RoundedCornerShape(9.dp)) {
                        Icon(Icons.Default.CropFree, contentDescription = null, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("全图", fontSize = 11.5.sp)
                    }
                    OutlinedButton(onClick = onRotateActive, contentPadding = STUDIO_BTN_PAD, shape = RoundedCornerShape(9.dp)) {
                        Icon(Icons.Default.RotateRight, contentDescription = null, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("旋转 90°", fontSize = 11.5.sp)
                    }
                    OutlinedButton(onClick = onOpenSignaturePad, contentPadding = STUDIO_BTN_PAD, shape = RoundedCornerShape(9.dp)) {
                        Icon(Icons.Default.Draw, contentDescription = null, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(4.dp))
                        Text(
                            if (activePage.signatureStrokes.isEmpty()) "电子签名" else "已签名(${activePage.signatureStrokes.size}笔)",
                            fontSize = 11.5.sp
                        )
                    }
                    OutlinedButton(onClick = onSplitActiveBookSpread, contentPadding = STUDIO_BTN_PAD, shape = RoundedCornerShape(9.dp)) {
                        Text("双页拆书", fontSize = 11.5.sp)
                    }
                    OutlinedButton(onClick = onDecurveActiveBookPage, contentPadding = STUDIO_BTN_PAD, shape = RoundedCornerShape(9.dp)) {
                        Text("曲面展平", fontSize = 11.5.sp)
                    }
                    OutlinedButton(onClick = onEraseFingersActivePage, contentPadding = STUDIO_BTN_PAD, shape = RoundedCornerShape(9.dp)) {
                        Text("去边缘手指", fontSize = 11.5.sp)
                    }
                    OutlinedButton(onClick = onSuppressMoireActivePage, contentPadding = STUDIO_BTN_PAD, shape = RoundedCornerShape(9.dp)) {
                        Text("去屏幕摩尔纹", fontSize = 11.5.sp)
                    }
                    OutlinedButton(onClick = onOpenMistakeBank, contentPadding = STUDIO_BTN_PAD, shape = RoundedCornerShape(9.dp)) {
                        Text("拆题入错题本", fontSize = 11.5.sp)
                    }
                }
            }

            // Scan Enhance & Exam Handwriting Eraser Filters Strip
            StudioSectionCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "专业扫描与试卷去手写滤镜 (${ScanEnhanceFilter.entries.size} 种)",
                        fontSize = 13.5.sp,
                        fontWeight = FontWeight.Bold,
                        color = StudioPalette.BrandText,
                        modifier = Modifier.weight(1f)
                    )
                    if (scanPages.size > 1) {
                        TextButton(onClick = onApplyFilterToAll, contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp)) {
                            Text("应用到全部页", fontSize = 11.5.sp)
                        }
                    }
                }
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    ScanEnhanceFilter.entries.forEach { filter ->
                        StudioChipButton(
                            label = filter.label,
                            selected = activePage.filter == filter
                        ) {
                            onSelectFilter(filter)
                        }
                    }
                }
            }

            // Multi-Page Filmstrip & Document Metadata
            StudioSectionCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "多页排序管理 (${scanPages.size} 页)",
                        fontSize = 13.5.sp,
                        fontWeight = FontWeight.Bold,
                        color = StudioPalette.TextPrimary,
                        modifier = Modifier.weight(1f)
                    )
                    IconButton(
                        onClick = { onMovePage(-1) },
                        enabled = activePageIndex > 0,
                        modifier = Modifier.size(30.dp)
                    ) {
                        Icon(Icons.Default.ChevronLeft, contentDescription = "左移", modifier = Modifier.size(18.dp))
                    }
                    IconButton(
                        onClick = { onMovePage(1) },
                        enabled = activePageIndex < scanPages.lastIndex,
                        modifier = Modifier.size(30.dp)
                    ) {
                        Icon(Icons.Default.ChevronRight, contentDescription = "右移", modifier = Modifier.size(18.dp))
                    }
                    IconButton(
                        onClick = onDeleteActivePage,
                        modifier = Modifier.size(30.dp)
                    ) {
                        Icon(Icons.Default.Delete, contentDescription = "删除此页", tint = StudioPalette.Danger, modifier = Modifier.size(17.dp))
                    }
                }

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    scanPages.forEachIndexed { idx, page ->
                        val isSel = idx == activePageIndex
                        Column(
                            modifier = Modifier
                                .width(76.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(if (isSel) StudioPalette.BrandSoft else StudioPalette.Elevated)
                                .border(
                                    width = if (isSel) 2.dp else 1.dp,
                                    color = if (isSel) StudioPalette.BrandText else StudioPalette.BorderSubtle,
                                    shape = RoundedCornerShape(10.dp)
                                )
                                .clickable { onSelectPage(idx) }
                                .padding(4.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(3.dp)
                        ) {
                            AsyncFileThumbnail(
                                filePath = page.processedPath,
                                maxDim = 240,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(82.dp)
                            )
                            Text(
                                "P${idx + 1}",
                                fontSize = 10.5.sp,
                                fontWeight = if (isSel) FontWeight.Bold else FontWeight.Medium,
                                color = if (isSel) StudioPalette.BrandText else StudioPalette.TextMuted
                            )
                        }
                    }
                    // Add Page Tile
                    Box(
                        modifier = Modifier
                            .width(76.dp)
                            .height(104.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(StudioPalette.Elevated)
                            .border(1.dp, StudioPalette.BorderStrong, RoundedCornerShape(10.dp))
                            .clickable(onClick = onCameraCapture),
                        contentAlignment = Alignment.Center
                    ) {
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            Icon(Icons.Default.Add, contentDescription = "加拍一页", tint = StudioPalette.BrandText)
                            Text("加拍", fontSize = 11.sp, color = StudioPalette.BrandText)
                        }
                    }
                }

                OutlinedTextField(
                    value = docTitle,
                    onValueChange = onDocTitleChange,
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("文档名称") }
                )

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    OutlinedTextField(
                        value = watermarkText,
                        onValueChange = onWatermarkChange,
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                        label = { Text("防盗水印（选填）") },
                        placeholder = { Text("仅供办理业务使用，他用无效") }
                    )
                    OutlinedButton(onClick = onApplyWatermarkToActive, contentPadding = STUDIO_BTN_PAD, shape = RoundedCornerShape(9.dp)) {
                        Text("应用", fontSize = 12.sp)
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.horizontalScroll(rememberScrollState())) {
                    StudioChipButton("仅供办理业务使用，他用无效", selected = watermarkText == "仅供办理业务使用，他用无效") {
                        onWatermarkChange("仅供办理业务使用，他用无效")
                        onApplyWatermarkToActive()
                    }
                    StudioChipButton("内部资料 · 严禁外传", selected = watermarkText == "内部资料 · 严禁外传") {
                        onWatermarkChange("内部资料 · 严禁外传")
                        onApplyWatermarkToActive()
                    }
                    if (watermarkText.isNotBlank()) {
                        StudioChipButton("清除水印") {
                            onWatermarkChange("")
                            onApplyWatermarkToActive()
                        }
                    }
                }
            }

            // One-Tap Export Actions
            StudioSectionCard {
                Text("一键导出与分发", fontSize = 13.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText)
                Text("PPT 幻灯片版式", fontSize = 11.sp, color = StudioPalette.TextMuted)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    PptxLayoutMode.entries.forEach { mode ->
                        StudioChipButton(mode.label, selected = pptxLayoutMode == mode) {
                            onSelectPptxLayoutMode(mode)
                        }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    StudioChipButton("Word 自动建表", selected = docxExtractTables, onClick = onToggleDocxExtractTables)
                    StudioChipButton("Word 嵌入原图", selected = docxIncludeImages, onClick = onToggleDocxIncludeImages)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    Button(
                        onClick = onExportPdf,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Icon(Icons.Default.PictureAsPdf, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(5.dp))
                        Text("保存多页 PDF", fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
                    }
                    Button(
                        onClick = onExportDocx,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = StudioPalette.Elevated)
                    ) {
                        Icon(Icons.Default.Description, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(5.dp))
                        Text("转 Word", fontSize = 12.5.sp)
                    }
                    Button(
                        onClick = onExportPptx,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = StudioPalette.Elevated)
                    ) {
                        Icon(Icons.Default.Slideshow, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("导 PPT", fontSize = 12.5.sp)
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                    OutlinedButton(
                        onClick = onSavePagesToGallery,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) {
                        Text("逐页存相册", fontSize = 11.5.sp)
                    }
                    OutlinedButton(
                        onClick = onSaveScannedDoc,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) {
                        Icon(Icons.Default.Save, contentDescription = null, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(3.dp))
                        Text("存文档库", fontSize = 11.5.sp)
                    }
                    OutlinedButton(
                        onClick = onUploadScannedPdfToCloud,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) {
                        Icon(Icons.Default.CloudUpload, contentDescription = null, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(3.dp))
                        Text("上传网盘", fontSize = 11.5.sp)
                    }
                }
            }
        }
    }
}

@Composable
private fun InteractiveQuadEditorStage(
    originalPath: String,
    quad: ScanQuad,
    onQuadChanged: (ScanQuad, Boolean) -> Unit
) {
    val bmp = produceState<Bitmap?>(initialValue = null, key1 = originalPath) {
        value = withContext(Dispatchers.IO) {
            StudioBitmapEngine.loadBitmapFromFile(originalPath, 1400)
        }
    }.value

    var containerSize by remember { mutableStateOf(IntSize.Zero) }
    var activeCornerIndex by remember { mutableIntStateOf(-1) }
    val latestQuad by rememberUpdatedState(quad)
    val latestOnQuadChanged by rememberUpdatedState(onQuadChanged)

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(340.dp)
            .clip(RoundedCornerShape(10.dp))
            .background(StudioPalette.Stage)
            .border(1.dp, StudioPalette.BrandRing, RoundedCornerShape(10.dp))
            .onSizeChanged { containerSize = it },
        contentAlignment = Alignment.Center
    ) {
        if (bmp == null) {
            Text("正在载入扫描原图...", fontSize = 12.sp, color = StudioPalette.TextMuted)
        } else {
            val cw = containerSize.width.toFloat().coerceAtLeast(1f)
            val ch = containerSize.height.toFloat().coerceAtLeast(1f)
            val scale = min(cw / bmp.width.toFloat(), ch / bmp.height.toFloat())
            val drawW = bmp.width * scale
            val drawH = bmp.height * scale
            val drawLeft = (cw - drawW) / 2f
            val drawTop = (ch - drawH) / 2f

            val latestMetrics by rememberUpdatedState(floatArrayOf(drawLeft, drawTop, drawW, drawH))

            Image(
                bitmap = bmp.asImageBitmap(),
                contentDescription = "文档四点切边原图",
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.Fit
            )

            Canvas(
                modifier = Modifier
                    .fillMaxSize()
                    .pointerInput(originalPath) {
                        detectDragGestures(
                            onDragStart = { startOffset ->
                                val m = latestMetrics
                                val q = latestQuad
                                val pts = listOf(q.tl, q.tr, q.br, q.bl).map { p ->
                                    Offset(m[0] + p.x * m[2], m[1] + p.y * m[3])
                                }
                                var bestIdx = 0
                                var bestDist = Float.MAX_VALUE
                                pts.forEachIndexed { idx, pt ->
                                    val d = hypot(pt.x - startOffset.x, pt.y - startOffset.y)
                                    if (d < bestDist) {
                                        bestDist = d
                                        bestIdx = idx
                                    }
                                }
                                activeCornerIndex = bestIdx
                            },
                            onDrag = { change, _ ->
                                change.consume()
                                val idx = activeCornerIndex
                                if (idx !in 0..3) return@detectDragGestures
                                val m = latestMetrics
                                val nx = ((change.position.x - m[0]) / m[2].coerceAtLeast(1f)).coerceIn(0f, 1f)
                                val ny = ((change.position.y - m[1]) / m[3].coerceAtLeast(1f)).coerceIn(0f, 1f)
                                val pt = NormPoint(nx, ny)
                                val cur = latestQuad
                                val next = when (idx) {
                                    0 -> cur.copy(tl = pt)
                                    1 -> cur.copy(tr = pt)
                                    2 -> cur.copy(br = pt)
                                    else -> cur.copy(bl = pt)
                                }
                                latestOnQuadChanged(next, false)
                            },
                            onDragEnd = {
                                activeCornerIndex = -1
                                latestOnQuadChanged(latestQuad, true)
                            },
                            onDragCancel = {
                                activeCornerIndex = -1
                            }
                        )
                    }
            ) {
                val pTl = Offset(drawLeft + quad.tl.x * drawW, drawTop + quad.tl.y * drawH)
                val pTr = Offset(drawLeft + quad.tr.x * drawW, drawTop + quad.tr.y * drawH)
                val pBr = Offset(drawLeft + quad.br.x * drawW, drawTop + quad.br.y * drawH)
                val pBl = Offset(drawLeft + quad.bl.x * drawW, drawTop + quad.bl.y * drawH)

                val polyPath = Path().apply {
                    moveTo(pTl.x, pTl.y)
                    lineTo(pTr.x, pTr.y)
                    lineTo(pBr.x, pBr.y)
                    lineTo(pBl.x, pBl.y)
                    close()
                }
                drawPath(polyPath, color = StudioPalette.BrandPrimary.copy(alpha = 0.16f))
                drawPath(polyPath, color = StudioPalette.BrandText, style = Stroke(width = 3.dp.toPx()))

                listOf(pTl, pTr, pBr, pBl).forEachIndexed { idx, pt ->
                    val isDragging = idx == activeCornerIndex
                    drawCircle(
                        color = Color.White,
                        radius = (if (isDragging) 14.dp else 11.dp).toPx(),
                        center = pt
                    )
                    drawCircle(
                        color = if (isDragging) StudioPalette.Success else StudioPalette.BrandPrimary,
                        radius = (if (isDragging) 10.dp else 7.5.dp).toPx(),
                        center = pt
                    )
                }
            }
        }
    }
}

// =============================================================================
// Tab 1 · High-Precision OCR & Smart Table Sub-Screen
// =============================================================================
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun OcrTableSubTabContent(
    ocrSourceCount: Int,
    ocrRawText: String,
    ocrEditedText: String,
    ocrCharCount: Int,
    ocrColumnLayoutCount: Int,
    addCjkSpacing: Boolean,
    normalizePunct: Boolean,
    removeBlankLines: Boolean,
    ocrFields: List<StructuredDocField>,
    ocrFormulas: List<RecognizedFormula>,
    onAddOrUpdateFormula: (RecognizedFormula) -> Unit,
    onExportFormulaDocx: (List<RecognizedFormula>) -> Unit,
    editableTableRows: List<List<String>>,
    showTableEditor: Boolean,
    translatedText: String,
    translateTargetLang: String,
    hasTranslateSupport: Boolean,
    hasActiveScanPages: Boolean,
    onPickSingleImage: () -> Unit,
    onPickBatchImages: () -> Unit,
    onRecognizeCurrentScanPages: () -> Unit,
    onEditedTextChange: (String) -> Unit,
    onToggleCjkSpacing: () -> Unit,
    onToggleNormalizePunct: () -> Unit,
    onToggleRemoveBlankLines: () -> Unit,
    onApplyFormatting: () -> Unit,
    onTranslateTargetChange: (String) -> Unit,
    onRunTranslate: () -> Unit,
    onCopyText: (String, String) -> Unit,
    onExportTextFile: (String) -> Unit,
    onToggleTableEditor: () -> Unit,
    onTapTableCell: (Int, Int) -> Unit,
    onAddTableRow: () -> Unit,
    onAddTableColumn: () -> Unit,
    onRemoveLastTableRow: () -> Unit,
    onRemoveLastTableColumn: () -> Unit,
    onExportTableXlsx: () -> Unit,
    onExportTableCsv: () -> Unit,
    onCopyTableMarkdown: () -> Unit,
    ocrProofreadBitmap: Bitmap? = null,
    ocrSyncLines: List<ProofreadSyncLine> = emptyList(),
    selectedProofreadLineIdx: Int = 0,
    onSelectProofreadLineIdx: (Int) -> Unit = {},
    onUpdateProofreadLineText: (Int, String) -> Unit = { _, _ -> },
    onExportMergedTablesXlsx: (XlsxTableMergeMode) -> Unit = {},
    onNotify: (String) -> Unit
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        // OCR Import Actions
        StudioSectionCard {
            Text("离线高精度识字与智能表格还原", fontSize = 14.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                Button(
                    onClick = onPickSingleImage,
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text("单图识字", fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
                }
                OutlinedButton(
                    onClick = onPickBatchImages,
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text("多图批量识字", fontSize = 12.5.sp)
                }
            }
            if (hasActiveScanPages) {
                OutlinedButton(
                    onClick = onRecognizeCurrentScanPages,
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text("直接识别当前文档扫描页", fontSize = 12.5.sp, color = StudioPalette.BrandText)
                }
            }
        }

        // Proofread & Formatting Card
        StudioSectionCard {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "识字校对" +
                        (if (ocrSourceCount > 0) " · $ocrSourceCount 页 · $ocrCharCount 字" else "") +
                        (if (ocrColumnLayoutCount >= 2) " · 双栏版式" else ""),
                    fontSize = 13.5.sp,
                    fontWeight = FontWeight.Bold,
                    color = StudioPalette.BrandText,
                    modifier = Modifier.weight(1f)
                )
                if (ocrEditedText.isNotBlank()) {
                    TextButton(
                        onClick = { onCopyText("识字全文", ocrEditedText) },
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp)
                    ) {
                        Icon(Icons.Default.ContentCopy, contentDescription = null, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("复制全文", fontSize = 11.5.sp)
                    }
                }
            }

            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                StudioChipButton("中英混排加空格", selected = addCjkSpacing, onClick = onToggleCjkSpacing)
                StudioChipButton("规范标点", selected = normalizePunct, onClick = onToggleNormalizePunct)
                StudioChipButton("去除空行", selected = removeBlankLines, onClick = onToggleRemoveBlankLines)
                if (ocrRawText.isNotBlank() || ocrEditedText.isNotBlank()) {
                    StudioChipButton("重新排版", onClick = onApplyFormatting)
                }
            }

            OutlinedTextField(
                value = ocrEditedText,
                onValueChange = onEditedTextChange,
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 150.dp, max = 280.dp),
                label = { Text("识别正文（支持直接编辑校对）") },
                placeholder = { Text("点击上方「单图识字」或「多图批量识字」，识别结果将显示在此处") }
            )

            if (ocrEditedText.isNotBlank()) {
                OcrTtsProofreadingBar(
                    ocrText = ocrEditedText,
                    onNotify = onNotify
                )
            }

            if (ocrProofreadBitmap != null && ocrSyncLines.isNotEmpty()) {
                ImageTextSyncProofreadCard(
                    sourceBitmap = ocrProofreadBitmap,
                    syncLines = ocrSyncLines,
                    selectedLineIndex = selectedProofreadLineIdx,
                    onSelectLineIndex = onSelectProofreadLineIdx,
                    onUpdateLineText = onUpdateProofreadLineText
                )
            }

            if (editableTableRows.isNotEmpty()) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    OutlinedButton(
                        onClick = { onExportMergedTablesXlsx(XlsxTableMergeMode.MULTI_SHEET) },
                        contentPadding = STUDIO_BTN_PAD,
                        shape = RoundedCornerShape(9.dp)
                    ) { Text("多表同簿 (Sheet1..N)", fontSize = 11.sp) }
                    OutlinedButton(
                        onClick = { onExportMergedTablesXlsx(XlsxTableMergeMode.APPEND_SAME_HEADER) },
                        contentPadding = STUDIO_BTN_PAD,
                        shape = RoundedCornerShape(9.dp)
                    ) { Text("同表头纵向合并 XLSX", fontSize = 11.sp) }
                }
            }

            // Export & Translate Controls
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                OutlinedButton(
                    onClick = { onExportTextFile("docx") },
                    enabled = ocrEditedText.isNotBlank(),
                    contentPadding = STUDIO_BTN_PAD,
                    shape = RoundedCornerShape(9.dp)
                ) { Text("导出 Word", fontSize = 11.5.sp) }
                OutlinedButton(
                    onClick = { onExportTextFile("txt") },
                    enabled = ocrEditedText.isNotBlank(),
                    contentPadding = STUDIO_BTN_PAD,
                    shape = RoundedCornerShape(9.dp)
                ) { Text("导出 TXT", fontSize = 11.5.sp) }
                OutlinedButton(
                    onClick = { onExportTextFile("md") },
                    enabled = ocrEditedText.isNotBlank(),
                    contentPadding = STUDIO_BTN_PAD,
                    shape = RoundedCornerShape(9.dp)
                ) { Text("导出 MD", fontSize = 11.5.sp) }
                if (hasTranslateSupport) {
                    OutlinedButton(
                        onClick = onRunTranslate,
                        enabled = ocrEditedText.isNotBlank(),
                        contentPadding = STUDIO_BTN_PAD,
                        shape = RoundedCornerShape(9.dp)
                    ) {
                        Icon(Icons.Default.Translate, contentDescription = null, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("翻译为$translateTargetLang", fontSize = 11.5.sp)
                    }
                }
            }

            if (hasTranslateSupport && ocrEditedText.isNotBlank()) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf("中文", "英文", "日文").forEach { lang ->
                        StudioChipButton(lang, selected = translateTargetLang == lang) {
                            onTranslateTargetChange(lang)
                        }
                    }
                }
            }

            if (translatedText.isNotBlank()) {
                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = StudioPalette.Elevated,
                    border = BorderStroke(1.dp, StudioPalette.BrandRing),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text("译文对照（$translateTargetLang）", fontSize = 12.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText, modifier = Modifier.weight(1f))
                            TextButton(onClick = { onCopyText("译文", translatedText) }, contentPadding = PaddingValues(horizontal = 6.dp, vertical = 0.dp)) {
                                Text("复制译文", fontSize = 11.sp)
                            }
                        }
                        Text(translatedText, fontSize = 12.5.sp, color = StudioPalette.TextPrimary)
                    }
                }
            }
        }

        // Structured Invoice / Card Extracted Fields Panel
        if (ocrFields.isNotEmpty()) {
            StudioSectionCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "发票 / 证件 / 名片智能字段提取 (${ocrFields.size})",
                        fontSize = 13.5.sp,
                        fontWeight = FontWeight.Bold,
                        color = StudioPalette.Success,
                        modifier = Modifier.weight(1f)
                    )
                    TextButton(
                        onClick = {
                            val summary = ocrFields.joinToString("\n") { "${it.label}: ${it.value}" }
                            onCopyText("提取字段", summary)
                        },
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp)
                    ) { Text("复制全部", fontSize = 11.5.sp) }
                }
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    ocrFields.forEach { field ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(9.dp))
                                .background(StudioPalette.Elevated)
                                .border(1.dp, StudioPalette.BorderSubtle, RoundedCornerShape(9.dp))
                                .padding(horizontal = 10.dp, vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Surface(
                                shape = RoundedCornerShape(6.dp),
                                color = StudioPalette.BrandSoft
                            ) {
                                Text(
                                    field.category.ifBlank { "字段" },
                                    fontSize = 10.sp,
                                    color = StudioPalette.BrandText,
                                    modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)
                                )
                            }
                            Column(modifier = Modifier.weight(1f)) {
                                Text(field.label, fontSize = 11.sp, color = StudioPalette.TextMuted)
                                Text(field.value, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = StudioPalette.TextPrimary)
                            }
                            OutlinedButton(
                                onClick = { onCopyText(field.label, field.value) },
                                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                                shape = RoundedCornerShape(8.dp)
                            ) {
                                Text("复制", fontSize = 11.sp)
                            }
                        }
                    }
                }
            }
        }

        // Math & Chemical Formula Recognition Card
        FormulaRecognitionSectionCard(
            formulas = ocrFormulas,
            onAddOrUpdateFormula = onAddOrUpdateFormula,
            onCopyText = onCopyText,
            onExportFormulaDocx = onExportFormulaDocx
        )

        // Interactive Smart Table Editor Card
        StudioSectionCard {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Default.TableChart, contentDescription = null, tint = StudioPalette.BrandText, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(6.dp))
                Text(
                    "智能表格编辑与导出",
                    fontSize = 13.5.sp,
                    fontWeight = FontWeight.Bold,
                    color = StudioPalette.TextPrimary,
                    modifier = Modifier.weight(1f)
                )
                StudioChipButton(if (showTableEditor) "收起表格" else "展开 / 建表", selected = showTableEditor) {
                    onToggleTableEditor()
                }
            }

            if (!showTableEditor) {
                Text(
                    "识别包含行列结构的单据、成绩表、报价单时将自动还原二维表格，也可点「展开 / 建表」手动微调并导出 Excel。",
                    fontSize = 11.5.sp,
                    color = StudioPalette.TextMuted
                )
            } else {
                Text("点击任意单元格即可修改内容：", fontSize = 11.5.sp, color = StudioPalette.TextMuted)
                val colCount = max(1, editableTableRows.maxOfOrNull { it.size } ?: 1)
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState())
                        .clip(RoundedCornerShape(8.dp))
                        .border(1.dp, StudioPalette.BorderStrong, RoundedCornerShape(8.dp))
                ) {
                    editableTableRows.forEachIndexed { rIdx, row ->
                        val isHeader = rIdx == 0
                        Row(
                            modifier = Modifier.background(
                                when {
                                    isHeader -> StudioPalette.BrandSoft
                                    rIdx % 2 == 1 -> StudioPalette.Elevated
                                    else -> StudioPalette.Card
                                }
                            )
                        ) {
                            for (cIdx in 0 until colCount) {
                                val cellText = row.getOrElse(cIdx) { "" }
                                Box(
                                    modifier = Modifier
                                        .widthIn(min = 96.dp, max = 160.dp)
                                        .heightIn(min = 38.dp)
                                        .border(0.5.dp, StudioPalette.BorderSubtle)
                                        .clickable { onTapTableCell(rIdx, cIdx) }
                                        .padding(horizontal = 8.dp, vertical = 6.dp),
                                    contentAlignment = Alignment.CenterStart
                                ) {
                                    Text(
                                        text = cellText.ifEmpty { "—" },
                                        fontSize = 12.sp,
                                        fontWeight = if (isHeader) FontWeight.Bold else FontWeight.Normal,
                                        color = if (cellText.isEmpty()) StudioPalette.TextMuted else StudioPalette.TextPrimary,
                                        maxLines = 2,
                                        overflow = TextOverflow.Ellipsis
                                    )
                                }
                            }
                        }
                    }
                }

                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    StudioChipButton("+ 加一行", onClick = onAddTableRow)
                    StudioChipButton("+ 加一列", onClick = onAddTableColumn)
                    StudioChipButton("- 删末行", onClick = onRemoveLastTableRow)
                    StudioChipButton("- 删末列", onClick = onRemoveLastTableColumn)
                }

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    Button(
                        onClick = onExportTableXlsx,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) {
                        Text("导出 Excel (.xlsx)", fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                    }
                    OutlinedButton(
                        onClick = onExportTableCsv,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) {
                        Text("导出 CSV", fontSize = 12.sp)
                    }
                    OutlinedButton(
                        onClick = onCopyTableMarkdown,
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) {
                        Text("MD 表格", fontSize = 12.sp)
                    }
                }
            }
        }
    }
}

// =============================================================================
// Tab 2 · PDF & All-Format Conversion Sub-Screen
// =============================================================================
@Composable
private fun PdfConverterSubTabContent(
    convertedFiles: List<ConvertedFileRecord>,
    onStartVisualPdfEditor: () -> Unit,
    onStartReverseOfficeToPdf: () -> Unit,
    onStartFullPdfTranslate: () -> Unit,
    onStartContractStraddleSeal: () -> Unit,
    onStartPdfAcroFormFill: () -> Unit,
    onStartPdfDigitalSeal: () -> Unit,
    onStartExamMistakeComposer: () -> Unit,
    onStartPdfToImages: () -> Unit,
    onStartPdfToWord: () -> Unit,
    onStartPdfToExcel: () -> Unit,
    onStartPdfToPptx: () -> Unit,
    onStartPdfToMarkdown: () -> Unit,
    onStartMultiImagesToPdf: () -> Unit,
    onStartMultiImagesToWord: () -> Unit,
    onStartMultiImagesToPptx: () -> Unit,
    onStartMergePdfs: () -> Unit,
    onStartSplitPdf: () -> Unit,
    onStartCompressWatermarkPdf: () -> Unit,
    onStartEncryptPdf: () -> Unit,
    onStartUnlockPdf: () -> Unit,
    onStartTextToDoc: () -> Unit,
    onShareConverted: (ConvertedFileRecord) -> Unit,
    onUploadConverted: (ConvertedFileRecord) -> Unit,
    onDeleteConverted: (ConvertedFileRecord) -> Unit
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        StudioSectionCard {
            Text("PDF 页面精编、盖章与全格式双向互转", fontSize = 14.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary)
            Text("全流程端侧离线处理，支持可视化页面重排改字盖红章，以及 Word / Excel / PPT 与 PDF 双向离线互转", fontSize = 11.5.sp, color = StudioPalette.TextMuted)

            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ConverterActionTile("PDF 页面精编与红章", "重排旋转 · 涂改液改字 · 高亮 · 电子红章", "精编", Modifier.weight(1f), onStartVisualPdfEditor)
                    ConverterActionTile("Word/Excel/PPT 转 PDF", "离线高保真反向排版生成多页 PDF", "转PDF", Modifier.weight(1f), onStartReverseOfficeToPdf)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ConverterActionTile("PDF 整篇双语翻译", "多页版式保持 · 左右双栏对照或原位回填", "双语", Modifier.weight(1f), onStartFullPdfTranslate)
                    ConverterActionTile("多页合同骑缝章", "矢量红章按总页数自动纵向均分贴右缘", "骑缝章", Modifier.weight(1f), onStartContractStraddleSeal)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ConverterActionTile("PDF 表单识别填写", "无损增量填表 · 兼容加密与交叉引用流 PDF", "填表", Modifier.weight(1f), onStartPdfAcroFormFill)
                    ConverterActionTile("PDF 数字签章与验签", "RSA / ECDSA / 国密 SM2+SM3 · .p12 证书", "签章", Modifier.weight(1f), onStartPdfDigitalSeal)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ConverterActionTile("试卷错题本组卷", "自动切题去手写 · 按学科筛题排 A4 练习卷", "组卷", Modifier.weight(1f), onStartExamMistakeComposer)
                    Spacer(modifier = Modifier.weight(1f))
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ConverterActionTile("PDF 转 Word", "还原段落与表格 (.docx)", "DOCX", Modifier.weight(1f), onStartPdfToWord)
                    ConverterActionTile("PDF 转 Excel", "智能提取表格 (.xlsx)", "XLSX", Modifier.weight(1f), onStartPdfToExcel)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ConverterActionTile("PDF 转高清图片", "逐页存相册或合成长图", "JPG", Modifier.weight(1f), onStartPdfToImages)
                    ConverterActionTile("PDF 转文本 / MD", "全文提取并复制 Markdown", "MD", Modifier.weight(1f), onStartPdfToMarkdown)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ConverterActionTile("多图转 PDF", "多张照片一键排成 A4 PDF", "PDF", Modifier.weight(1f), onStartMultiImagesToPdf)
                    ConverterActionTile("多图转 Word", "批量图文转可编辑 .docx", "DOCX", Modifier.weight(1f), onStartMultiImagesToWord)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ConverterActionTile("PDF 合并", "多份 PDF 按序合为一份", "合并", Modifier.weight(1f), onStartMergePdfs)
                    ConverterActionTile("PDF 拆分提取", "按页码范围提取子文档", "拆分", Modifier.weight(1f), onStartSplitPdf)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ConverterActionTile("PDF 转 PPT", "逐页生成演示文稿 (.pptx)", "PPTX", Modifier.weight(1f), onStartPdfToPptx)
                    ConverterActionTile("多图转 PPT", "多张图片一键排成幻灯片", "PPTX", Modifier.weight(1f), onStartMultiImagesToPptx)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ConverterActionTile("PDF 加密保护", "设置打开密码保护文档隐私", "加密", Modifier.weight(1f), onStartEncryptPdf)
                    ConverterActionTile("PDF 密码解锁", "输入密码解除保护导出无密版", "解锁", Modifier.weight(1f), onStartUnlockPdf)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ConverterActionTile("PDF 压缩与水印", "调画质瘦身并加防盗水印", "瘦身", Modifier.weight(1f), onStartCompressWatermarkPdf)
                    ConverterActionTile("纯文本转 Word/PDF", "文字或 MD 一键成文", "排版", Modifier.weight(1f), onStartTextToDoc)
                }
            }
        }

        // Recent Converted Files
        StudioSectionCard {
            Text(
                "最近转换成品 (${convertedFiles.size})",
                fontSize = 14.sp,
                fontWeight = FontWeight.Bold,
                color = StudioPalette.BrandText
            )
            if (convertedFiles.isEmpty()) {
                Text(
                    "暂无转换记录，选择上方任意格式转换功能后，成品将自动归档在此并同步保存至系统下载目录。",
                    fontSize = 12.sp,
                    color = StudioPalette.TextMuted
                )
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    convertedFiles.take(30).forEach { rec ->
                        ConvertedFileRowCard(
                            rec = rec,
                            onShare = { onShareConverted(rec) },
                            onUpload = { onUploadConverted(rec) },
                            onDelete = { onDeleteConverted(rec) }
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ConverterActionTile(
    title: String,
    subtitle: String,
    badge: String,
    modifier: Modifier = Modifier,
    onClick: () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(11.dp),
        color = StudioPalette.Elevated,
        border = BorderStroke(1.dp, StudioPalette.BorderStrong),
        modifier = modifier
            .clip(RoundedCornerShape(11.dp))
            .clickable(onClick = onClick)
    ) {
        Column(
            modifier = Modifier.padding(11.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = title,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Bold,
                    color = StudioPalette.TextPrimary,
                    modifier = Modifier.weight(1f),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Surface(shape = RoundedCornerShape(5.dp), color = StudioPalette.BrandSoft) {
                    Text(
                        badge,
                        fontSize = 9.5.sp,
                        fontWeight = FontWeight.Bold,
                        color = StudioPalette.BrandText,
                        modifier = Modifier.padding(horizontal = 5.dp, vertical = 2.dp)
                    )
                }
            }
            Text(
                text = subtitle,
                fontSize = 11.sp,
                color = StudioPalette.TextMuted,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis
            )
        }
    }
}

@Composable
private fun ConvertedFileRowCard(
    rec: ConvertedFileRecord,
    onShare: () -> Unit,
    onUpload: () -> Unit,
    onDelete: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(StudioPalette.Elevated)
            .border(1.dp, StudioPalette.BorderSubtle, RoundedCornerShape(10.dp))
            .padding(10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Surface(
            shape = RoundedCornerShape(7.dp),
            color = StudioPalette.BrandSoft
        ) {
            Text(
                text = rec.format.uppercase(Locale.ROOT).take(5),
                fontSize = 10.sp,
                fontWeight = FontWeight.Bold,
                color = StudioPalette.BrandText,
                modifier = Modifier.padding(horizontal = 6.dp, vertical = 4.dp)
            )
        }
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = rec.title,
                fontSize = 12.5.sp,
                fontWeight = FontWeight.SemiBold,
                color = StudioPalette.TextPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                text = "${rec.sourceTag} · ${formatDocBytes(rec.sizeBytes)} · ${formatShortDate(rec.createdAtMs)}",
                fontSize = 10.5.sp,
                color = StudioPalette.TextMuted,
                maxLines = 1
            )
        }
        IconButton(onClick = onShare, modifier = Modifier.size(30.dp)) {
            Icon(Icons.Default.Share, contentDescription = "分享", tint = StudioPalette.BrandText, modifier = Modifier.size(17.dp))
        }
        IconButton(onClick = onUpload, modifier = Modifier.size(30.dp)) {
            Icon(Icons.Default.CloudUpload, contentDescription = "上传网盘", tint = StudioPalette.Success, modifier = Modifier.size(17.dp))
        }
        IconButton(onClick = onDelete, modifier = Modifier.size(30.dp)) {
            Icon(Icons.Default.Delete, contentDescription = "删除", tint = StudioPalette.Danger, modifier = Modifier.size(17.dp))
        }
    }
}

// =============================================================================
// Tab 3 · Cloud Drive Documents & Local Document Vault Sub-Screen
// =============================================================================
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun CloudDriveAndVaultSubTabContent(
    mediaSources: List<MediaSourceConfig>,
    removableDocCloudIds: Set<String>,
    selectedSource: MediaSourceConfig?,
    currentRemoteDir: String,
    remoteDocs: List<CloudDriveDocItem>,
    cloudFilter: CloudDocFilter,
    cloudSearchQuery: String,
    cloudLoading: Boolean,
    cloudError: String,
    vaultSyncStatusText: String,
    scannedDocs: List<ScannedDocumentRecord>,
    convertedFiles: List<ConvertedFileRecord>,
    onSelectSource: (MediaSourceConfig) -> Unit,
    onOpenQuickCloudSetup: () -> Unit,
    onOpenOAuthPkceAuth: () -> Unit,
    onOpenCollectionShare: () -> Unit = {},
    onSyncDocVaultBidirectional: () -> Unit,
    onConvertCloudOfficeToPdf: (CloudDriveDocItem) -> Unit,
    onDeleteDocCloudSource: (MediaSourceConfig) -> Unit,
    onOpenCloudConfigTab: () -> Unit,
    onNavigateUp: () -> Unit,
    onRefreshDir: () -> Unit,
    onOpenDirectory: (CloudDriveDocItem) -> Unit,
    onFilterChange: (CloudDocFilter) -> Unit,
    onSearchChange: (String) -> Unit,
    onUploadLocalDocHere: () -> Unit,
    onDownloadAndShareCloudItem: (CloudDriveDocItem) -> Unit,
    onConvertCloudPdf: (CloudDriveDocItem, String) -> Unit,
    onImportCloudImageToScanner: (CloudDriveDocItem, Boolean) -> Unit,
    onOpenSavedScannedDoc: (ScannedDocumentRecord) -> Unit,
    onExportSavedScannedDocPdf: (ScannedDocumentRecord) -> Unit,
    onDeleteSavedScannedDoc: (ScannedDocumentRecord) -> Unit,
    onShareConvertedFile: (ConvertedFileRecord) -> Unit,
    onUploadConvertedFileToCurrentDir: (ConvertedFileRecord) -> Unit,
    onDeleteConvertedFile: (ConvertedFileRecord) -> Unit,
    onSaveVaultDownloadedFile: suspend (ByteArray, String, String, String, String) -> Result<ConvertedFileRecord>,
    onShareRawFile: (File, String) -> Unit,
    onSetBusy: (String) -> Unit,
    onNotify: (String) -> Unit
) {
    val filteredRemote = remember(remoteDocs, cloudFilter, cloudSearchQuery) {
        DocScannerAlgorithms.filterCloudDocs(remoteDocs, cloudFilter, cloudSearchQuery)
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        // Zero-Config Official OneID Personal Cloud Document Vault Card
        OneIdPersonalCloudVaultCard(
            localConvertedFiles = convertedFiles,
            onSaveDownloadedFile = onSaveVaultDownloadedFile,
            onShareFile = onShareRawFile,
            onSetBusy = onSetBusy,
            onNotify = onNotify
        )
        OutlinedButton(
            onClick = onOpenCollectionShare,
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(10.dp)
        ) {
            Text("文件夹合集分享 · 提取码解锁 · 打包下载 ZIP", fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
        }
        // Cloud / NAS Source Picker Card
        StudioSectionCard {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    "网盘与 NAS 文档直连",
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Bold,
                    color = StudioPalette.TextPrimary,
                    modifier = Modifier.weight(1f)
                )
                Button(
                    onClick = onOpenOAuthPkceAuth,
                    contentPadding = STUDIO_BTN_PAD,
                    shape = RoundedCornerShape(9.dp)
                ) {
                    Text("安全授权登录", fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold)
                }
                OutlinedButton(
                    onClick = onOpenQuickCloudSetup,
                    contentPadding = STUDIO_BTN_PAD,
                    shape = RoundedCornerShape(9.dp)
                ) {
                    Text("手动添加", fontSize = 11.5.sp)
                }
                OutlinedButton(
                    onClick = onOpenCloudConfigTab,
                    contentPadding = STUDIO_BTN_PAD,
                    shape = RoundedCornerShape(9.dp)
                ) {
                    Text("全部源", fontSize = 11.5.sp)
                }
            }

            Text(
                "支持阿里云盘、百度网盘、OneDrive 安全授权登录（PKCE + 后台静默续期），以及主流个人网盘、群晖 / 飞牛 / 极空间与 SMB 共享；一键双向同步 /PinShot-DocVault/",
                fontSize = 11.sp,
                color = StudioPalette.TextMuted
            )

            if (selectedSource != null) {
                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = StudioPalette.BrandSoft,
                    border = BorderStroke(1.dp, StudioPalette.BrandRing),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text("云端专属文档库 /PinShot-DocVault/", fontSize = 12.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText)
                                Text(
                                    vaultSyncStatusText.ifBlank { "将本地转换成品与网盘 /PinShot-DocVault/ 目录双向增量同步，冲突自动保留副本" },
                                    fontSize = 11.sp,
                                    color = StudioPalette.TextSecondary
                                )
                            }
                            Button(
                                onClick = onSyncDocVaultBidirectional,
                                contentPadding = STUDIO_BTN_PAD,
                                shape = RoundedCornerShape(9.dp)
                            ) {
                                Text("一键双向同步", fontSize = 11.5.sp, fontWeight = FontWeight.Bold)
                            }
                        }
                    }
                }
            }

            if (mediaSources.isEmpty()) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    Button(
                        onClick = onOpenQuickCloudSetup,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Text("快捷添加阿里云盘 / 百度 / WebDAV", fontSize = 12.sp)
                    }
                    OutlinedButton(
                        onClick = onOpenCloudConfigTab,
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Text("去片库配置", fontSize = 12.sp)
                    }
                }
            } else {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    mediaSources.forEach { src ->
                        StudioChipButton(
                            label = src.name,
                            selected = selectedSource?.id == src.id
                        ) {
                            onSelectSource(src)
                        }
                    }
                }
                if (selectedSource != null) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Text(
                            text = "当前来源：${selectedSource.kind.label}",
                            fontSize = 11.sp,
                            color = StudioPalette.TextMuted,
                            modifier = Modifier.weight(1f),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                        if (selectedSource.id in removableDocCloudIds) {
                            TextButton(
                                onClick = { onDeleteDocCloudSource(selectedSource) },
                                contentPadding = PaddingValues(horizontal = 6.dp, vertical = 0.dp)
                            ) {
                                Text("移除此源", fontSize = 11.sp, color = StudioPalette.Danger)
                            }
                        }
                    }
                }

                // Breadcrumb & Directory Toolbar
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(9.dp))
                        .background(StudioPalette.Elevated)
                        .padding(horizontal = 8.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    IconButton(
                        onClick = onNavigateUp,
                        enabled = currentRemoteDir != "/",
                        modifier = Modifier.size(28.dp)
                    ) {
                        Icon(Icons.Default.ArrowUpward, contentDescription = "返回上级", modifier = Modifier.size(16.dp))
                    }
                    Text(
                        text = currentRemoteDir,
                        fontSize = 12.sp,
                        color = StudioPalette.BrandText,
                        modifier = Modifier.weight(1f),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    IconButton(onClick = onRefreshDir, modifier = Modifier.size(28.dp)) {
                        Icon(Icons.Default.Refresh, contentDescription = "刷新", modifier = Modifier.size(16.dp))
                    }
                    OutlinedButton(
                        onClick = onUploadLocalDocHere,
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                        shape = RoundedCornerShape(8.dp)
                    ) {
                        Icon(Icons.Default.CloudUpload, contentDescription = null, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(3.dp))
                        Text("上传", fontSize = 11.sp)
                    }
                }

                // Filter Chips & Search
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    CloudDocFilter.entries.forEach { filter ->
                        StudioChipButton(filter.label, selected = cloudFilter == filter) {
                            onFilterChange(filter)
                        }
                    }
                }

                OutlinedTextField(
                    value = cloudSearchQuery,
                    onValueChange = onSearchChange,
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("搜索当前目录文档") }
                )

                if (cloudLoading) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 12.dp),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
                        Spacer(Modifier.width(8.dp))
                        Text("正在读取远程文档目录...", fontSize = 12.sp, color = StudioPalette.TextMuted)
                    }
                } else if (cloudError.isNotBlank()) {
                    Text(cloudError, fontSize = 12.sp, color = StudioPalette.Danger)
                } else if (filteredRemote.isEmpty()) {
                    Text("当前目录下没有匹配的文档或文件夹", fontSize = 12.sp, color = StudioPalette.TextMuted)
                } else {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        filteredRemote.forEach { item ->
                            CloudDriveItemCard(
                                item = item,
                                onOpenDir = { onOpenDirectory(item) },
                                onDownloadShare = { onDownloadAndShareCloudItem(item) },
                                onConvertPdf = { fmt -> onConvertCloudPdf(item, fmt) },
                                onConvertOfficeToPdf = { onConvertCloudOfficeToPdf(item) },
                                onImportImage = { runOcr -> onImportCloudImageToScanner(item, runOcr) }
                            )
                        }
                    }
                }
            }
        }

        // Local Document Vault · Saved Scanned Documents
        StudioSectionCard {
            Text("本地扫描文档库 (${scannedDocs.size})", fontSize = 14.sp, fontWeight = FontWeight.Bold, color = StudioPalette.BrandText)
            if (scannedDocs.isEmpty()) {
                Text("在「文档扫描」中保存的多页扫描文档将集中存放在此，随时继续切边、签字或重新导出。", fontSize = 12.sp, color = StudioPalette.TextMuted)
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    scannedDocs.forEach { doc ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .background(StudioPalette.Elevated)
                                .border(1.dp, StudioPalette.BorderSubtle, RoundedCornerShape(10.dp))
                                .padding(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp)
                        ) {
                            AsyncFileThumbnail(
                                filePath = doc.pages.firstOrNull()?.processedPath.orEmpty(),
                                maxDim = 220,
                                modifier = Modifier.size(width = 52.dp, height = 68.dp)
                            )
                            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text(
                                    doc.title,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    color = StudioPalette.TextPrimary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                                Text(
                                    "${doc.pages.size} 页 · ${formatShortDate(doc.updatedAtMs)}",
                                    fontSize = 11.sp,
                                    color = StudioPalette.TextMuted
                                )
                                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                    StudioChipButton("编辑") { onOpenSavedScannedDoc(doc) }
                                    StudioChipButton("导出 PDF") { onExportSavedScannedDocPdf(doc) }
                                    StudioChipButton("删除") { onDeleteSavedScannedDoc(doc) }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Local Document Vault · Saved Converted Files
        if (convertedFiles.isNotEmpty()) {
            StudioSectionCard {
                Text("本地转换成品 (${convertedFiles.size})", fontSize = 14.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary)
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    convertedFiles.take(20).forEach { rec ->
                        ConvertedFileRowCard(
                            rec = rec,
                            onShare = { onShareConvertedFile(rec) },
                            onUpload = { onUploadConvertedFileToCurrentDir(rec) },
                            onDelete = { onDeleteConvertedFile(rec) }
                        )
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun CloudDriveItemCard(
    item: CloudDriveDocItem,
    onOpenDir: () -> Unit,
    onDownloadShare: () -> Unit,
    onConvertPdf: (String) -> Unit,
    onConvertOfficeToPdf: () -> Unit,
    onImportImage: (Boolean) -> Unit
) {
    val ext = item.extension.lowercase(Locale.ROOT)
    val isPdf = !item.isDirectory && ext == "pdf"
    val isOffice = !item.isDirectory && ext in setOf("docx", "xlsx", "pptx")
    val isImage = !item.isDirectory && ext in setOf("jpg", "jpeg", "png", "webp", "bmp")

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(StudioPalette.Elevated)
            .border(1.dp, StudioPalette.BorderSubtle, RoundedCornerShape(10.dp))
            .clickable(enabled = item.isDirectory, onClick = onOpenDir)
            .padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(
                imageVector = if (item.isDirectory) Icons.Default.Folder else Icons.Default.InsertDriveFile,
                contentDescription = null,
                tint = if (item.isDirectory) StudioPalette.ProText else StudioPalette.BrandText,
                modifier = Modifier.size(20.dp)
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    item.name,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = StudioPalette.TextPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                if (!item.isDirectory) {
                    Text(
                        "${ext.uppercase(Locale.ROOT).ifBlank { "文件" }} · ${formatDocBytes(item.sizeBytes)}",
                        fontSize = 10.5.sp,
                        color = StudioPalette.TextMuted
                    )
                }
            }
            if (!item.isDirectory) {
                OutlinedButton(
                    onClick = onDownloadShare,
                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                    shape = RoundedCornerShape(8.dp)
                ) {
                    Text("下载/分享", fontSize = 11.sp)
                }
            }
        }

        if (isPdf) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                StudioChipButton("下载转 Word") { onConvertPdf("docx") }
                StudioChipButton("下载转 PPT") { onConvertPdf("pptx") }
                StudioChipButton("下载转 Excel") { onConvertPdf("xlsx") }
                StudioChipButton("下载转图片") { onConvertPdf("jpg") }
            }
        } else if (isOffice) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                StudioChipButton("下载离线转 PDF") { onConvertOfficeToPdf() }
            }
        } else if (isImage) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                StudioChipButton("导入文档扫描") { onImportImage(false) }
                StudioChipButton("识字与表格") { onImportImage(true) }
            }
        }
    }
}

// =============================================================================
// ID Card Double-Sided A4 Composer Dialog
// =============================================================================
@Composable
private fun IdCardA4ComposerDialog(
    onDismiss: () -> Unit,
    onAddToScanner: (Bitmap, String) -> Unit,
    onExportPdf: (Bitmap, String) -> Unit,
    onSaveGallery: (Bitmap, String) -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var template by remember { mutableStateOf(IdCardTemplate.ID_CARD_A4) }
    var frontBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var backBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var watermark by remember { mutableStateOf("仅供办理业务使用，他用无效") }
    var previewBitmap by remember { mutableStateOf<Bitmap?>(null) }

    val frontPicker = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) {
            scope.launch {
                val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromUri(appContext, uri, 1600) }
                if (bmp != null) frontBitmap = bmp
            }
        }
    }

    val backPicker = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) {
            scope.launch {
                val bmp = withContext(Dispatchers.IO) { StudioBitmapEngine.loadBitmapFromUri(appContext, uri, 1600) }
                if (bmp != null) backBitmap = bmp
            }
        }
    }

    LaunchedEffect(frontBitmap, backBitmap, template, watermark) {
        val f = frontBitmap
        if (f == null) {
            previewBitmap = null
        } else {
            previewBitmap = withContext(Dispatchers.Default) {
                AndroidDocHubBridge.composeIdCardA4(f, backBitmap, template, watermark)
            }
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(
            modifier = Modifier
                .fillMaxSize()
                .padding(12.dp),
            shape = RoundedCornerShape(16.dp),
            color = StudioPalette.Card,
            border = BorderStroke(1.dp, StudioPalette.BorderStrong)
        ) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "证件正反面 1:1 A4 排版",
                        fontSize = 15.5.sp,
                        fontWeight = FontWeight.Bold,
                        color = StudioPalette.TextPrimary,
                        modifier = Modifier.weight(1f)
                    )
                    IconButton(onClick = onDismiss) {
                        Icon(Icons.Default.Close, contentDescription = "关闭")
                    }
                }

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    IdCardTemplate.entries.forEach { t ->
                        StudioChipButton(t.label, selected = template == t) { template = t }
                    }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    OutlinedButton(
                        onClick = { frontPicker.launch("image/*") },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Text(if (frontBitmap == null) "选择正面照片" else "重选正面 ✓", fontSize = 12.sp)
                    }
                    OutlinedButton(
                        onClick = { backPicker.launch("image/*") },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Text(if (backBitmap == null) "选择反面（选填）" else "重选反面 ✓", fontSize = 12.sp)
                    }
                }

                OutlinedTextField(
                    value = watermark,
                    onValueChange = { watermark = it },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("防盗用水印（可清空）") }
                )

                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(300.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(StudioPalette.Stage)
                        .border(1.dp, StudioPalette.BorderSubtle, RoundedCornerShape(10.dp)),
                    contentAlignment = Alignment.Center
                ) {
                    val pv = previewBitmap
                    if (pv != null) {
                        Image(
                            bitmap = pv.asImageBitmap(),
                            contentDescription = "证件 A4 预览",
                            modifier = Modifier.fillMaxSize(),
                            contentScale = ContentScale.Fit
                        )
                    } else {
                        Text("请选择证件正面照片以实时生成 A4 打印排版", fontSize = 12.sp, color = StudioPalette.TextMuted)
                    }
                }

                val readyBmp = previewBitmap
                val title = "${template.label}_${SimpleDateFormat("MMdd_HHmm", Locale.getDefault()).format(Date())}"
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    Button(
                        enabled = readyBmp != null,
                        onClick = {
                            val copy = readyBmp?.copy(Bitmap.Config.ARGB_8888, false) ?: return@Button
                            onAddToScanner(copy, title)
                        },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) { Text("加入扫描页", fontSize = 12.sp) }
                    OutlinedButton(
                        enabled = readyBmp != null,
                        onClick = {
                            val copy = readyBmp?.copy(Bitmap.Config.ARGB_8888, false) ?: return@OutlinedButton
                            onExportPdf(copy, title)
                        },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) { Text("导出 PDF", fontSize = 12.sp) }
                    OutlinedButton(
                        enabled = readyBmp != null,
                        onClick = {
                            val copy = readyBmp?.copy(Bitmap.Config.ARGB_8888, false) ?: return@OutlinedButton
                            onSaveGallery(copy, title)
                        },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) { Text("存相册", fontSize = 12.sp) }
                }
            }
        }
    }
}

// =============================================================================
// Electronic Hand-Drawn Signature Pad Dialog
// =============================================================================
@Composable
private fun SignaturePadDialog(
    initialStrokes: List<List<NormPoint>>,
    onDismiss: () -> Unit,
    onConfirmStrokes: (List<List<NormPoint>>, List<List<NormPoint>>) -> Unit
) {
    var strokes by remember { mutableStateOf(initialStrokes) }
    var currentStroke by remember { mutableStateOf<List<NormPoint>>(emptyList()) }
    var padSize by remember { mutableStateOf(IntSize.Zero) }
    var placement by remember { mutableIntStateOf(0) } // 0=右下角, 1=底居中, 2=左下角

    val latestPadSize by rememberUpdatedState(padSize)
    val latestCurrentStroke by rememberUpdatedState(currentStroke)
    val latestStrokes by rememberUpdatedState(strokes)

    fun mapStrokesToPageBox(raw: List<List<NormPoint>>, pos: Int): List<List<NormPoint>> {
        val xStart = when (pos) {
            1 -> 0.30f
            2 -> 0.06f
            else -> 0.54f
        }
        val boxW = 0.40f
        val yStart = 0.76f
        val boxH = 0.18f
        return raw.map { st ->
            st.map { pt ->
                NormPoint(
                    x = (xStart + pt.x * boxW).coerceIn(0f, 1f),
                    y = (yStart + pt.y * boxH).coerceIn(0f, 1f)
                )
            }
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            shape = RoundedCornerShape(16.dp),
            color = StudioPalette.Card,
            border = BorderStroke(1.dp, StudioPalette.BorderStrong)
        ) {
            Column(
                modifier = Modifier.padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "手写电子签名板",
                        fontSize = 15.sp,
                        fontWeight = FontWeight.Bold,
                        color = StudioPalette.TextPrimary,
                        modifier = Modifier.weight(1f)
                    )
                    IconButton(onClick = onDismiss) {
                        Icon(Icons.Default.Close, contentDescription = "关闭")
                    }
                }
                Text("在下方白色签字区域手写签名，并选择盖章位置：", fontSize = 11.5.sp, color = StudioPalette.TextMuted)
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    StudioChipButton("右下角", selected = placement == 0) { placement = 0 }
                    StudioChipButton("底居中", selected = placement == 1) { placement = 1 }
                    StudioChipButton("左下角", selected = placement == 2) { placement = 2 }
                }

                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(220.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0xFFF8FAFC))
                        .border(1.dp, StudioPalette.BrandRing, RoundedCornerShape(10.dp))
                        .onSizeChanged { padSize = it }
                ) {
                    Canvas(
                        modifier = Modifier
                            .fillMaxSize()
                            .pointerInput(Unit) {
                                detectDragGestures(
                                    onDragStart = { pos ->
                                        val sz = latestPadSize
                                        if (sz.width > 0 && sz.height > 0) {
                                            currentStroke = listOf(
                                                NormPoint(
                                                    (pos.x / sz.width).coerceIn(0f, 1f),
                                                    (pos.y / sz.height).coerceIn(0f, 1f)
                                                )
                                            )
                                        }
                                    },
                                    onDrag = { change, _ ->
                                        change.consume()
                                        val sz = latestPadSize
                                        if (sz.width > 0 && sz.height > 0) {
                                            val pt = NormPoint(
                                                (change.position.x / sz.width).coerceIn(0f, 1f),
                                                (change.position.y / sz.height).coerceIn(0f, 1f)
                                            )
                                            currentStroke = latestCurrentStroke + pt
                                        }
                                    },
                                    onDragEnd = {
                                        if (latestCurrentStroke.size >= 2) {
                                            strokes = latestStrokes + listOf(latestCurrentStroke)
                                        }
                                        currentStroke = emptyList()
                                    },
                                    onDragCancel = {
                                        currentStroke = emptyList()
                                    }
                                )
                            }
                    ) {
                        val allStrokes = if (currentStroke.size >= 2) strokes + listOf(currentStroke) else strokes
                        allStrokes.forEach { st ->
                            if (st.size >= 2) {
                                val path = Path().apply {
                                    moveTo(st[0].x * size.width, st[0].y * size.height)
                                    for (i in 1 until st.size) {
                                        lineTo(st[i].x * size.width, st[i].y * size.height)
                                    }
                                }
                                drawPath(
                                    path = path,
                                    color = Color(0xFF0F172A),
                                    style = Stroke(
                                        width = 4.dp.toPx(),
                                        cap = StrokeCap.Round,
                                        join = StrokeJoin.Round
                                    )
                                )
                            }
                        }
                    }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    OutlinedButton(
                        onClick = { if (strokes.isNotEmpty()) strokes = strokes.dropLast(1) },
                        enabled = strokes.isNotEmpty(),
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) { Text("撤销一笔", fontSize = 12.sp) }
                    OutlinedButton(
                        onClick = { strokes = emptyList(); currentStroke = emptyList() },
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) { Text("清空", fontSize = 12.sp) }
                    Spacer(Modifier.weight(1f))
                    Button(
                        onClick = { onConfirmStrokes(strokes, mapStrokesToPageBox(strokes, placement)) },
                        shape = RoundedCornerShape(9.dp),
                        contentPadding = STUDIO_BTN_PAD
                    ) {
                        Text(if (strokes.isEmpty()) "清除页面签名" else "盖章到当前页", fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                    }
                }
            }
        }
    }
}

// =============================================================================
// Quick Cloud Drive Direct Setup Dialog (Aliyun Drive / Baidu Netdisk / WebDAV)
// =============================================================================
@Composable
private fun QuickCloudDriveSetupDialog(
    onDismiss: () -> Unit,
    onSaveSource: (MediaSourceConfig) -> Unit
) {
    val presets = DEFAULT_CLOUD_DRIVE_QUICK_PRESETS
    var selectedPreset by remember { mutableStateOf(presets.first()) }
    var name by remember { mutableStateOf(selectedPreset.title.substringBefore("（")) }
    var endpoint by remember { mutableStateOf(selectedPreset.defaultEndpoint) }
    var rootPath by remember { mutableStateOf(selectedPreset.defaultRootPath) }
    var account by remember { mutableStateOf("") }
    var secret by remember { mutableStateOf("") }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(
            modifier = Modifier
                .fillMaxWidth()
                .padding(14.dp),
            shape = RoundedCornerShape(16.dp),
            color = StudioPalette.Card,
            border = BorderStroke(1.dp, StudioPalette.BorderStrong)
        ) {
            Column(
                modifier = Modifier
                    .verticalScroll(rememberScrollState())
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "快捷直连网盘文档库",
                        fontSize = 15.5.sp,
                        fontWeight = FontWeight.Bold,
                        color = StudioPalette.TextPrimary,
                        modifier = Modifier.weight(1f)
                    )
                    IconButton(onClick = onDismiss) {
                        Icon(Icons.Default.Close, contentDescription = "关闭")
                    }
                }

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    presets.forEach { preset ->
                        StudioChipButton(
                            label = preset.title.substringBefore("（"),
                            selected = selectedPreset.id == preset.id
                        ) {
                            selectedPreset = preset
                            name = preset.title.substringBefore("（")
                            endpoint = preset.defaultEndpoint
                            rootPath = preset.defaultRootPath
                            account = ""
                            secret = ""
                        }
                    }
                }

                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = StudioPalette.BrandSoft,
                    border = BorderStroke(1.dp, StudioPalette.BrandRing),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = selectedPreset.setupGuide,
                        fontSize = 11.5.sp,
                        color = StudioPalette.BrandText,
                        modifier = Modifier.padding(10.dp)
                    )
                }

                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("网盘显示名称") }
                )
                OutlinedTextField(
                    value = endpoint,
                    onValueChange = { endpoint = it },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("服务地址") }
                )
                OutlinedTextField(
                    value = rootPath,
                    onValueChange = { rootPath = it },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("文档根目录") }
                )
                OutlinedTextField(
                    value = account,
                    onValueChange = { account = it },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text(selectedPreset.accountLabel) }
                )
                OutlinedTextField(
                    value = secret,
                    onValueChange = { secret = it },
                    singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text(selectedPreset.secretLabel) }
                )

                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    OutlinedButton(
                        onClick = onDismiss,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp)
                    ) { Text("取消") }
                    Button(
                        enabled = endpoint.trim().isNotEmpty() && (!selectedPreset.usesBearerToken || secret.trim().isNotEmpty()),
                        onClick = {
                            val cfg = MediaSourceConfig(
                                id = "doc_cloud_${System.currentTimeMillis()}",
                                name = name.trim().ifEmpty { selectedPreset.title.substringBefore("（") },
                                kind = MediaSourceKind.fromWireOrName(selectedPreset.kindWireName),
                                endpoint = endpoint.trim(),
                                rootPath = rootPath.trim().ifEmpty { "/" },
                                username = account.trim(),
                                secret = secret.trim()
                            )
                            onSaveSource(cfg)
                        },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp)
                    ) { Text("保存并连接", fontWeight = FontWeight.SemiBold) }
                }
            }
        }
    }
}

// =============================================================================
// Private Formatting & Utility Helpers
// =============================================================================
private const val MIME_PDF = "application/pdf"
private const val MIME_DOCX = "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
private const val MIME_XLSX = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
private const val MIME_PPTX = "application/vnd.openxmlformats-officedocument.presentationml.presentation"

private fun defaultTimestampTitle(prefix: String): String =
    "${prefix}_${SimpleDateFormat("yyyyMMdd_HHmm", Locale.getDefault()).format(Date())}"

private fun sanitizeDocFileName(raw: String, fallback: String): String {
    val clean = raw.trim().replace(Regex("""[\\/:*?"<>|]"""), "_").take(48)
    return clean.ifBlank { defaultTimestampTitle(fallback) }
}

private fun formatDocBytes(bytes: Long): String {
    if (bytes < 1024L) return "${bytes} B"
    val kb = bytes / 1024.0
    if (kb < 1024.0) return String.format(Locale.US, "%.1f KB", kb)
    return String.format(Locale.US, "%.2f MB", kb / 1024.0)
}

private fun formatShortDate(ms: Long): String {
    if (ms <= 0L) return ""
    return SimpleDateFormat("MM-dd HH:mm", Locale.getDefault()).format(Date(ms))
}

private fun guessMimeFromExtension(extRaw: String): String = when (extRaw.lowercase(Locale.ROOT).trimStart('.')) {
    "pdf" -> MIME_PDF
    "docx" -> MIME_DOCX
    "doc" -> "application/msword"
    "xlsx" -> MIME_XLSX
    "xls" -> "application/vnd.ms-excel"
    "pptx" -> MIME_PPTX
    "csv" -> "text/csv"
    "md" -> "text/markdown"
    "txt" -> "text/plain"
    "jpg", "jpeg" -> "image/jpeg"
    "png" -> "image/png"
    "webp" -> "image/webp"
    else -> "application/octet-stream"
}

private fun queryDocUriDisplayName(context: Context, uri: Uri): String? {
    return runCatching {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0)?.takeIf { it.isNotBlank() } else null
        }
    }.getOrNull()
}

private fun computeParentRemoteDir(dir: String): String {
    val norm = DocScannerAlgorithms.normalizeRemoteDir(dir).trimEnd('/')
    if (norm.isEmpty() || norm == "/") return "/"
    val idx = norm.lastIndexOf('/')
    return if (idx <= 0) "/" else norm.substring(0, idx)
}

private fun buildInitialTableFromText(text: String): List<List<String>> {
    val lines = text.split('\n').map { it.trim() }.filter { it.isNotEmpty() }
    if (lines.isEmpty()) {
        return listOf(
            listOf("项目", "规格/说明", "数值/金额"),
            listOf("", "", ""),
            listOf("", "", "")
        )
    }
    val parsed = lines.take(40).map { line ->
        val cols = line.split(Regex("""\t+|\s{2,}|\|""")).map { it.trim() }.filter { it.isNotEmpty() }
        if (cols.isEmpty()) listOf(line) else cols
    }
    val maxCols = max(2, parsed.maxOfOrNull { it.size } ?: 2)
    return normalizeTableRows(parsed, maxCols)
}

private fun normalizeTableRows(rows: List<List<String>>, colCount: Int): List<List<String>> {
    return rows.map { r ->
        if (r.size >= colCount) r.take(colCount)
        else r + List(colCount - r.size) { "" }
    }
}
