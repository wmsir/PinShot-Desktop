package cn.fwpt.pinshot.mobile.ui

import android.graphics.Bitmap
import android.graphics.RectF
import android.net.Uri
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ChevronLeft
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.RotateRight
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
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
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import cn.fwpt.pinshot.mobile.core.AndroidDocHubBridge
import cn.fwpt.pinshot.mobile.core.BusinessCardProfile
import cn.fwpt.pinshot.mobile.core.CloudOAuthPkceSession
import cn.fwpt.pinshot.mobile.core.CloudOAuthProvider
import cn.fwpt.pinshot.mobile.core.CloudOAuthTokenBundle
import cn.fwpt.pinshot.mobile.core.ContractDiffKind
import cn.fwpt.pinshot.mobile.core.ContractDiffReport
import cn.fwpt.pinshot.mobile.core.ConvertedFileRecord
import cn.fwpt.pinshot.mobile.core.DetectedObjectMarker
import cn.fwpt.pinshot.mobile.core.DocScannerAlgorithms
import cn.fwpt.pinshot.mobile.core.ExportImageFormat
import cn.fwpt.pinshot.mobile.core.InvoiceAuditSummary
import cn.fwpt.pinshot.mobile.core.MediaSourceConfig
import cn.fwpt.pinshot.mobile.core.MediaSourceKind
import cn.fwpt.pinshot.mobile.core.ObjectCountPreset
import cn.fwpt.pinshot.mobile.core.OfficeOpenXmlExporter
import cn.fwpt.pinshot.mobile.core.OfficialSealConfig
import cn.fwpt.pinshot.mobile.core.OfficialSealShape
import cn.fwpt.pinshot.mobile.core.PdfMarkupKind
import cn.fwpt.pinshot.mobile.core.PdfPageMarkupAnnotation
import cn.fwpt.pinshot.mobile.core.PdfVisualEditorEngine
import cn.fwpt.pinshot.mobile.core.PdfVisualPageState
import cn.fwpt.pinshot.mobile.core.RecognizedFormula
import cn.fwpt.pinshot.mobile.core.StudioBitmapEngine
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.net.ServerSocket
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// =============================================================================
// 1. Math & Chemical Formula Recognition & 1-Tap Copy LaTeX / MathML Card
// =============================================================================
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun FormulaRecognitionSectionCard(
    formulas: List<RecognizedFormula>,
    onAddOrUpdateFormula: (RecognizedFormula) -> Unit,
    onCopyText: (String, String) -> Unit,
    onExportFormulaDocx: (List<RecognizedFormula>) -> Unit
) {
    var manualFormulaInput by remember { mutableStateOf("") }

    StudioSectionCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                "数理化公式与化学方程式识别 (${formulas.size})",
                fontSize = 13.5.sp,
                fontWeight = FontWeight.Bold,
                color = StudioPalette.BrandText,
                modifier = Modifier.weight(1f)
            )
            if (formulas.isNotEmpty()) {
                OutlinedButton(
                    onClick = { onExportFormulaDocx(formulas) },
                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 3.dp),
                    shape = RoundedCornerShape(8.dp)
                ) {
                    Text("导出含公式 Word", fontSize = 11.sp)
                }
            }
        }

        Text(
            "自动识别分式、上下标、根号、积分、矩阵与化学方程式，支持一键复制 LaTeX / MathML 或嵌入 Word 原生公式。",
            fontSize = 11.5.sp,
            color = StudioPalette.TextMuted
        )

        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.fillMaxWidth()
        ) {
            OutlinedTextField(
                value = manualFormulaInput,
                onValueChange = { manualFormulaInput = it },
                singleLine = true,
                modifier = Modifier.weight(1f),
                label = { Text("输入或校对公式（如 (a+b)/(c+d) 或 2H2 + O2 -> 2H2O）", fontSize = 11.sp) }
            )
            Button(
                enabled = manualFormulaInput.isNotBlank(),
                onClick = {
                    val parsed = DocScannerAlgorithms.parseFormulaExpression(manualFormulaInput)
                    if (parsed.latex.isNotBlank()) {
                        onAddOrUpdateFormula(parsed)
                        manualFormulaInput = ""
                    }
                },
                contentPadding = STUDIO_BTN_PAD,
                shape = RoundedCornerShape(9.dp)
            ) {
                Text("解析", fontSize = 12.sp)
            }
        }

        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            StudioChipButton("示例：求根公式") {
                onAddOrUpdateFormula(DocScannerAlgorithms.parseFormulaExpression("x = \\frac{-b ± \\sqrt{b^2 - 4ac}}{2a}"))
            }
            StudioChipButton("示例：定积分") {
                onAddOrUpdateFormula(DocScannerAlgorithms.parseFormulaExpression("\\int_{0}^{1} x^2 dx = \\frac{1}{3}"))
            }
            StudioChipButton("示例：化学反应") {
                onAddOrUpdateFormula(DocScannerAlgorithms.parseFormulaExpression("2H2 + O2 -> 2H2O"))
            }
        }

        if (formulas.isNotEmpty()) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                formulas.forEach { fm ->
                    Surface(
                        shape = RoundedCornerShape(10.dp),
                        color = StudioPalette.Elevated,
                        border = BorderStroke(1.dp, StudioPalette.BorderSubtle),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Column(
                            modifier = Modifier.padding(10.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp)
                            ) {
                                Surface(shape = RoundedCornerShape(5.dp), color = StudioPalette.BrandSoft) {
                                    Text(
                                        fm.kind.label,
                                        fontSize = 10.sp,
                                        fontWeight = FontWeight.Bold,
                                        color = StudioPalette.BrandText,
                                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)
                                    )
                                }
                                Text(
                                    text = fm.rawText,
                                    fontSize = 12.sp,
                                    color = StudioPalette.TextSecondary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f)
                                )
                            }
                            Text(
                                text = "LaTeX: ${fm.latex}",
                                fontSize = 12.sp,
                                fontFamily = FontFamily.Monospace,
                                color = StudioPalette.TextPrimary
                            )
                            Row(
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                OutlinedButton(
                                    onClick = { onCopyText("LaTeX 公式", fm.latex) },
                                    modifier = Modifier.weight(1f),
                                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                                    shape = RoundedCornerShape(8.dp)
                                ) {
                                    Icon(Icons.Default.ContentCopy, contentDescription = null, modifier = Modifier.size(13.dp))
                                    Spacer(Modifier.width(4.dp))
                                    Text("复制 LaTeX", fontSize = 11.sp)
                                }
                                OutlinedButton(
                                    onClick = { onCopyText("MathML 公式", fm.mathMl) },
                                    modifier = Modifier.weight(1f),
                                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                                    shape = RoundedCornerShape(8.dp)
                                ) {
                                    Icon(Icons.Default.ContentCopy, contentDescription = null, modifier = Modifier.size(13.dp))
                                    Spacer(Modifier.width(4.dp))
                                    Text("复制 MathML", fontSize = 11.sp)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// =============================================================================
// 2. Interactive Visual PDF Page Editor Dialog
//    (Thumbnail Reorder / 90° Rotate / Delete / Whiteout+Text / Highlight / Underline / Red Seal)
// =============================================================================
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun VisualPdfPageEditorDialog(
    pdfUri: Uri,
    initialTitle: String,
    onDismiss: () -> Unit,
    onSaveEditedPdf: (ByteArray, String) -> Unit,
    onNotify: (String) -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var rawPages by remember { mutableStateOf<List<Bitmap>>(emptyList()) }
    var pageStates by remember { mutableStateOf<List<PdfVisualPageState>>(emptyList()) }
    var selectedIdx by remember { mutableIntStateOf(0) }
    var activeTool by remember { mutableStateOf(PdfMarkupKind.WHITEOUT_REPLACE) }
    var loading by remember { mutableStateOf(true) }
    var saving by remember { mutableStateOf(false) }

    // Tool options
    var replacementText by remember { mutableStateOf("") }
    var replacementFontSp by remember { mutableFloatStateOf(14f) }
    var sealShape by remember { mutableStateOf(OfficialSealShape.CIRCULAR) }
    var sealUnitText by remember { mutableStateOf("瞬贴文档核验专用章") }
    var sealBottomText by remember { mutableStateOf("合同审阅章") }
    var sealCenterStar by remember { mutableStateOf(true) }
    var sealScalePct by remember { mutableFloatStateOf(22f) }

    // Drag gesture state on active page canvas
    var stageSize by remember { mutableStateOf(IntSize(1, 1)) }
    var dragStart by remember { mutableStateOf<Offset?>(null) }
    var dragCurrent by remember { mutableStateOf<Offset?>(null) }

    LaunchedEffect(pdfUri) {
        loading = true
        val res = withContext(Dispatchers.IO) {
            AndroidDocHubBridge.renderPdfPagesToBitmaps(appContext, pdfUri, maxPages = 40, maxEdge = 1400)
        }
        res.onSuccess { bmps ->
            rawPages = bmps
            pageStates = bmps.indices.map { idx -> PdfVisualPageState(originalPageIndex = idx) }
            selectedIdx = 0
        }.onFailure { err ->
            onNotify("打开 PDF 页面失败：${err.message}")
            onDismiss()
        }
        loading = false
    }

    DisposableEffect(Unit) {
        onDispose {
            rawPages.forEach { runCatching { it.recycle() } }
        }
    }

    val curState = pageStates.getOrNull(selectedIdx)
    val baseBmp = curState?.let { rawPages.getOrNull(it.originalPageIndex) }
    val previewBmp = remember(baseBmp, curState) {
        if (baseBmp == null || curState == null) null
        else AndroidDocHubBridge.applyVisualAnnotationsToPageBitmap(baseBmp, curState.rotationDeg, curState.annotations)
    }

    fun appendAnnotation(ann: PdfPageMarkupAnnotation) {
        if (selectedIdx !in pageStates.indices) return
        pageStates = pageStates.mapIndexed { idx, st ->
            if (idx == selectedIdx) st.copy(annotations = st.annotations + ann) else st
        }
    }

    Dialog(
        onDismissRequest = { if (!saving) onDismiss() },
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(modifier = Modifier.fillMaxSize(), color = StudioPalette.Canvas) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            "PDF 页面精编与电子盖章",
                            fontSize = 15.5.sp,
                            fontWeight = FontWeight.Bold,
                            color = StudioPalette.TextPrimary
                        )
                        Text(
                            "$initialTitle · 保留 ${pageStates.count { !it.deleted }}/${pageStates.size} 页",
                            fontSize = 11.sp,
                            color = StudioPalette.TextMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                    OutlinedButton(
                        enabled = !saving,
                        onClick = onDismiss,
                        contentPadding = STUDIO_BTN_PAD,
                        shape = RoundedCornerShape(9.dp)
                    ) { Text("取消", fontSize = 12.sp) }
                    Button(
                        enabled = !loading && !saving && pageStates.any { !it.deleted },
                        onClick = {
                            saving = true
                            scope.launch {
                                val res = AndroidDocHubBridge.exportVisuallyEditedPdf(appContext, pdfUri, pageStates, 90)
                                saving = false
                                res.onSuccess { bytes ->
                                    onSaveEditedPdf(bytes, "${initialTitle}_精编.pdf")
                                }.onFailure { err ->
                                    onNotify("导出 PDF 失败：${err.message}")
                                }
                            }
                        },
                        contentPadding = STUDIO_BTN_PAD,
                        shape = RoundedCornerShape(9.dp)
                    ) {
                        Text(if (saving) "保存中..." else "保存标准 PDF", fontSize = 12.sp, fontWeight = FontWeight.Bold)
                    }
                }

                if (loading) {
                    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Text("正在载入 PDF 页面缩略图与画布...", color = StudioPalette.TextSecondary, fontSize = 13.sp)
                    }
                } else if (curState != null && previewBmp != null) {
                    // Page Thumbnail Reorder / Rotate / Delete Strip
                    Surface(
                        shape = RoundedCornerShape(10.dp),
                        color = StudioPalette.Card,
                        border = BorderStroke(1.dp, StudioPalette.BorderSubtle),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Column(modifier = Modifier.padding(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                                Text(
                                    "第 ${selectedIdx + 1}/${pageStates.size} 页${if (curState.deleted) "（已标记删除）" else ""}",
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    color = if (curState.deleted) StudioPalette.Danger else StudioPalette.TextPrimary,
                                    modifier = Modifier.weight(1f)
                                )
                                IconButton(
                                    enabled = selectedIdx > 0,
                                    onClick = {
                                        pageStates = PdfVisualEditorEngine.reorderPage(pageStates, selectedIdx, selectedIdx - 1)
                                        selectedIdx -= 1
                                    },
                                    modifier = Modifier.size(28.dp)
                                ) { Icon(Icons.Default.ChevronLeft, contentDescription = "前移一页", modifier = Modifier.size(18.dp)) }
                                IconButton(
                                    enabled = selectedIdx < pageStates.lastIndex,
                                    onClick = {
                                        pageStates = PdfVisualEditorEngine.reorderPage(pageStates, selectedIdx, selectedIdx + 1)
                                        selectedIdx += 1
                                    },
                                    modifier = Modifier.size(28.dp)
                                ) { Icon(Icons.Default.ChevronRight, contentDescription = "后移一页", modifier = Modifier.size(18.dp)) }
                                IconButton(
                                    onClick = { pageStates = PdfVisualEditorEngine.rotatePage90(pageStates, selectedIdx) },
                                    modifier = Modifier.size(28.dp)
                                ) { Icon(Icons.Default.RotateRight, contentDescription = "旋转90度", modifier = Modifier.size(17.dp)) }
                                IconButton(
                                    onClick = { pageStates = PdfVisualEditorEngine.toggleDeletePage(pageStates, selectedIdx) },
                                    modifier = Modifier.size(28.dp)
                                ) {
                                    Icon(
                                        Icons.Default.Delete,
                                        contentDescription = "删除或恢复本页",
                                        tint = if (curState.deleted) StudioPalette.Success else StudioPalette.Danger,
                                        modifier = Modifier.size(17.dp)
                                    )
                                }
                            }
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .horizontalScroll(rememberScrollState()),
                                horizontalArrangement = Arrangement.spacedBy(6.dp)
                            ) {
                                pageStates.forEachIndexed { idx, st ->
                                    val thumbBmp = rawPages.getOrNull(st.originalPageIndex)
                                    val isSel = idx == selectedIdx
                                    Column(
                                        modifier = Modifier
                                            .width(56.dp)
                                            .clip(RoundedCornerShape(8.dp))
                                            .background(if (st.deleted) Color(0x33EF4444) else if (isSel) StudioPalette.BrandSoft else StudioPalette.Elevated)
                                            .border(
                                                if (isSel) 2.dp else 1.dp,
                                                if (st.deleted) StudioPalette.Danger else if (isSel) StudioPalette.BrandText else StudioPalette.BorderSubtle,
                                                RoundedCornerShape(8.dp)
                                            )
                                            .clickable { selectedIdx = idx }
                                            .padding(3.dp),
                                        horizontalAlignment = Alignment.CenterHorizontally
                                    ) {
                                        if (thumbBmp != null) {
                                            Image(
                                                bitmap = thumbBmp.asImageBitmap(),
                                                contentDescription = "P${idx + 1}",
                                                contentScale = ContentScale.Crop,
                                                modifier = Modifier
                                                    .fillMaxWidth()
                                                    .height(60.dp)
                                                    .clip(RoundedCornerShape(5.dp))
                                            )
                                        }
                                        Text(
                                            if (st.deleted) "删" else "P${idx + 1}",
                                            fontSize = 10.sp,
                                            color = if (st.deleted) StudioPalette.Danger else StudioPalette.TextPrimary
                                        )
                                    }
                                }
                            }
                        }
                    }

                    // Interactive Page Canvas Stage
                    val latestTool by rememberUpdatedState(activeTool)
                    val latestRepText by rememberUpdatedState(replacementText)
                    val latestRepFont by rememberUpdatedState(replacementFontSp)
                    val latestSealCfg by rememberUpdatedState(
                        OfficialSealConfig(
                            shape = sealShape,
                            topUnitText = sealUnitText,
                            bottomLabelText = sealBottomText,
                            showCenterStar = sealCenterStar
                        )
                    )
                    val latestSealScale by rememberUpdatedState(sealScalePct)

                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(StudioPalette.Stage)
                            .border(1.dp, StudioPalette.BorderStrong, RoundedCornerShape(10.dp))
                            .onSizeChanged { stageSize = it },
                        contentAlignment = Alignment.Center
                    ) {
                        val cw = stageSize.width.toFloat().coerceAtLeast(1f)
                        val ch = stageSize.height.toFloat().coerceAtLeast(1f)
                        val fitScale = min(cw / previewBmp.width.toFloat(), ch / previewBmp.height.toFloat())
                        val drawW = (previewBmp.width * fitScale).coerceAtLeast(1f)
                        val drawH = (previewBmp.height * fitScale).coerceAtLeast(1f)
                        val drawL = (cw - drawW) * 0.5f
                        val drawT = (ch - drawH) * 0.5f
                        val latestBox by rememberUpdatedState(floatArrayOf(drawL, drawT, drawW, drawH))

                        Image(
                            bitmap = previewBmp.asImageBitmap(),
                            contentDescription = "PDF 页面画布",
                            contentScale = ContentScale.Fit,
                            modifier = Modifier.fillMaxSize()
                        )

                        Canvas(
                            modifier = Modifier
                                .fillMaxSize()
                                .pointerInput(selectedIdx, activeTool) {
                                    if (latestTool == PdfMarkupKind.OFFICIAL_SEAL) {
                                        detectTapGestures { tap ->
                                            val b = latestBox
                                            val nx = ((tap.x - b[0]) / b[2]).coerceIn(0.05f, 0.95f)
                                            val ny = ((tap.y - b[1]) / b[3]).coerceIn(0.05f, 0.95f)
                                            val halfW = (latestSealScale / 100f) * 0.5f
                                            val aspect = previewBmp.width.toFloat() / max(1, previewBmp.height).toFloat()
                                            val halfH = halfW * aspect * if (latestSealCfg.shape == OfficialSealShape.OVAL) 0.72f else 1f
                                            appendAnnotation(
                                                PdfPageMarkupAnnotation(
                                                    id = "ann_${UUID.randomUUID().toString().take(8)}",
                                                    kind = PdfMarkupKind.OFFICIAL_SEAL,
                                                    leftNorm = (nx - halfW).coerceIn(0f, 0.96f),
                                                    topNorm = (ny - halfH).coerceIn(0f, 0.96f),
                                                    rightNorm = (nx + halfW).coerceIn(0.04f, 1f),
                                                    bottomNorm = (ny + halfH).coerceIn(0.04f, 1f),
                                                    sealConfig = latestSealCfg
                                                )
                                            )
                                        }
                                    } else {
                                        detectDragGestures(
                                            onDragStart = { pos -> dragStart = pos; dragCurrent = pos },
                                            onDrag = { change, _ -> change.consume(); dragCurrent = change.position },
                                            onDragEnd = {
                                                val s = dragStart; val e = dragCurrent
                                                dragStart = null; dragCurrent = null
                                                if (s != null && e != null) {
                                                    val b = latestBox
                                                    val l = ((min(s.x, e.x) - b[0]) / b[2]).coerceIn(0f, 0.98f)
                                                    val t = ((min(s.y, e.y) - b[1]) / b[3]).coerceIn(0f, 0.98f)
                                                    val r = ((max(s.x, e.x) - b[0]) / b[2]).coerceIn(l + 0.02f, 1f)
                                                    val bt = ((max(s.y, e.y) - b[1]) / b[3]).coerceIn(t + 0.015f, 1f)
                                                    appendAnnotation(
                                                        PdfPageMarkupAnnotation(
                                                            id = "ann_${UUID.randomUUID().toString().take(8)}",
                                                            kind = latestTool,
                                                            leftNorm = l,
                                                            topNorm = t,
                                                            rightNorm = r,
                                                            bottomNorm = bt,
                                                            replacementText = if (latestTool == PdfMarkupKind.WHITEOUT_REPLACE) latestRepText else "",
                                                            textSizeSp = latestRepFont,
                                                            colorHex = if (latestTool == PdfMarkupKind.UNDERLINE) "#DC2626" else "#0F172A"
                                                        )
                                                    )
                                                }
                                            },
                                            onDragCancel = { dragStart = null; dragCurrent = null }
                                        )
                                    }
                                }
                        ) {
                            val s = dragStart
                            val e = dragCurrent
                            if (s != null && e != null) {
                                val l = min(s.x, e.x)
                                val t = min(s.y, e.y)
                                val w = abs(e.x - s.x).coerceAtLeast(4f)
                                val h = abs(e.y - s.y).coerceAtLeast(4f)
                                val previewColor = when (activeTool) {
                                    PdfMarkupKind.HIGHLIGHT -> Color(0x66FACC15)
                                    PdfMarkupKind.UNDERLINE -> Color(0x55DC2626)
                                    else -> Color(0xCCFFFFFF)
                                }
                                drawRect(previewColor, topLeft = Offset(l, t), size = Size(w, h))
                                drawRect(StudioPalette.BrandText, topLeft = Offset(l, t), size = Size(w, h), style = Stroke(2f))
                            }
                        }
                    }

                    // Bottom Tool Selector & Parameters Panel
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = StudioPalette.Card,
                        border = BorderStroke(1.dp, StudioPalette.BorderSubtle),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Column(
                            modifier = Modifier
                                .heightIn(max = 190.dp)
                                .verticalScroll(rememberScrollState())
                                .padding(10.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .horizontalScroll(rememberScrollState()),
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                PdfMarkupKind.entries.forEach { k ->
                                    StudioChipButton(k.label, selected = activeTool == k) { activeTool = k }
                                }
                                if (curState.annotations.isNotEmpty()) {
                                    StudioChipButton("撤销上一步") {
                                        pageStates = pageStates.mapIndexed { idx, st ->
                                            if (idx == selectedIdx) st.copy(annotations = st.annotations.dropLast(1)) else st
                                        }
                                    }
                                    StudioChipButton("清空本页") {
                                        pageStates = pageStates.mapIndexed { idx, st ->
                                            if (idx == selectedIdx) st.copy(annotations = emptyList()) else st
                                        }
                                    }
                                }
                            }

                            when (activeTool) {
                                PdfMarkupKind.WHITEOUT_REPLACE -> {
                                    Text("在页面上拖动框选需遮盖的原文字，松手即覆盖涂改液并填入下方新文字：", fontSize = 11.sp, color = StudioPalette.TextMuted)
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                                        OutlinedTextField(
                                            value = replacementText,
                                            onValueChange = { replacementText = it },
                                            singleLine = true,
                                            modifier = Modifier.weight(1f),
                                            label = { Text("替换新文字（留空仅做纯白涂改遮盖）", fontSize = 11.sp) }
                                        )
                                        Text("${replacementFontSp.roundToInt()}号", fontSize = 11.sp, color = StudioPalette.BrandText)
                                    }
                                    Slider(value = replacementFontSp, onValueChange = { replacementFontSp = it }, valueRange = 9f..28f)
                                }

                                PdfMarkupKind.OFFICIAL_SEAL -> {
                                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                            Text("点击上方 PDF 页面任意位置即可加盖电子红章：", fontSize = 11.sp, color = StudioPalette.TextMuted)
                                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                                OfficialSealShape.entries.forEach { sh ->
                                                    StudioChipButton(sh.label, selected = sealShape == sh) { sealShape = sh }
                                                }
                                                StudioChipButton("五星", selected = sealCenterStar) { sealCenterStar = !sealCenterStar }
                                            }
                                        }
                                        // Live Vector Red Seal Mini Preview
                                        Canvas(modifier = Modifier.size(64.dp)) {
                                            drawIntoCanvas { c ->
                                                AndroidDocHubBridge.drawOfficialSealOnCanvas(
                                                    c.nativeCanvas,
                                                    RectF(2f, 2f, size.width - 2f, size.height - 2f),
                                                    OfficialSealConfig(
                                                        shape = sealShape,
                                                        topUnitText = sealUnitText,
                                                        bottomLabelText = sealBottomText,
                                                        showCenterStar = sealCenterStar
                                                    )
                                                )
                                            }
                                        }
                                    }
                                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                        OutlinedTextField(
                                            value = sealUnitText,
                                            onValueChange = { sealUnitText = it.take(20) },
                                            singleLine = true,
                                            modifier = Modifier.weight(1.3f),
                                            label = { Text("环形单位名称", fontSize = 11.sp) }
                                        )
                                        OutlinedTextField(
                                            value = sealBottomText,
                                            onValueChange = { sealBottomText = it.take(10) },
                                            singleLine = true,
                                            modifier = Modifier.weight(0.9f),
                                            label = { Text("印章横排名称", fontSize = 11.sp) }
                                        )
                                    }
                                    Slider(value = sealScalePct, onValueChange = { sealScalePct = it }, valueRange = 12f..38f)
                                }

                                PdfMarkupKind.HIGHLIGHT -> {
                                    Text("在页面文字上按住拖动即可添加半透明黄色荧光高亮批注。", fontSize = 11.5.sp, color = StudioPalette.TextMuted)
                                }

                                PdfMarkupKind.UNDERLINE -> {
                                    Text("在重点语句上按住横向拖动即可添加醒目红色下划线批注。", fontSize = 11.5.sp, color = StudioPalette.TextMuted)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// =============================================================================
// 3. Cloud OAuth 2.0 PKCE Authorization & Silent Auto-Refresh Dialog
// =============================================================================
@Composable
internal fun OAuthPkceCloudAuthDialog(
    initialSource: MediaSourceConfig?,
    onDismiss: () -> Unit,
    onAuthorizedAndSaved: (MediaSourceConfig, CloudOAuthTokenBundle) -> Unit,
    onNotify: (String) -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var provider by remember(initialSource) {
        mutableStateOf(
            initialSource?.kind?.let { CloudOAuthProvider.fromKind(it) } ?: CloudOAuthProvider.ALIYUN_DRIVE
        )
    }
    var displayName by remember(provider, initialSource) {
        mutableStateOf(initialSource?.name ?: "${provider.label}（安全直连）")
    }
    var clientId by remember { mutableStateOf("") }
    var clientSecret by remember { mutableStateOf("") }
    var customRedirectUri by remember { mutableStateOf("") }
    var activeSession by remember { mutableStateOf<CloudOAuthPkceSession?>(null) }
    var activeServerSocket by remember { mutableStateOf<ServerSocket?>(null) }
    var manualCodeOrUrl by remember { mutableStateOf("") }
    var exchanging by remember { mutableStateOf(false) }
    var waitingLoopback by remember { mutableStateOf(false) }

    val existingBundle = remember(initialSource?.id) {
        initialSource?.id?.let { AndroidDocHubBridge.loadOAuthTokenBundle(appContext, it) }
    }

    DisposableEffect(Unit) {
        onDispose {
            runCatching { activeServerSocket?.close() }
        }
    }

    fun finalizeTokenSave(bundle: CloudOAuthTokenBundle) {
        val kind = when (provider) {
            CloudOAuthProvider.ALIYUN_DRIVE -> MediaSourceKind.ALIYUN_DRIVE
            CloudOAuthProvider.BAIDU_NETDISK -> MediaSourceKind.BAIDU_NETDISK
            CloudOAuthProvider.ONE_DRIVE -> MediaSourceKind.ONE_DRIVE
            CloudOAuthProvider.QUARK_DRIVE -> MediaSourceKind.QUARK_DRIVE
            CloudOAuthProvider.TIANYI_CLOUD -> MediaSourceKind.TIANYI_CLOUD
            CloudOAuthProvider.DRIVE_115 -> MediaSourceKind.DRIVE_115
            CloudOAuthProvider.GOOGLE_DRIVE -> MediaSourceKind.GOOGLE_DRIVE
            CloudOAuthProvider.DROPBOX -> MediaSourceKind.DROPBOX
        }
        val defaultEndpoint = when (provider) {
            CloudOAuthProvider.ALIYUN_DRIVE -> "https://openapi.alipan.com"
            CloudOAuthProvider.BAIDU_NETDISK -> "https://pan.baidu.com"
            CloudOAuthProvider.ONE_DRIVE -> "https://graph.microsoft.com/v1.0"
            CloudOAuthProvider.QUARK_DRIVE -> "https://drive-pc.quark.cn"
            CloudOAuthProvider.TIANYI_CLOUD -> "https://cloud.189.cn"
            CloudOAuthProvider.DRIVE_115 -> "https://proapi.115.com"
            CloudOAuthProvider.GOOGLE_DRIVE -> "https://www.googleapis.com/drive/v3"
            CloudOAuthProvider.DROPBOX -> "https://api.dropboxapi.com/2"
        }
        val defaultRoot = if (provider == CloudOAuthProvider.BAIDU_NETDISK) "/apps/PinShot" else "/"
        val src = MediaSourceConfig(
            id = initialSource?.id ?: "doc_oauth_${System.currentTimeMillis()}",
            name = displayName.trim().ifBlank { "${provider.label}（安全直连）" },
            kind = kind,
            endpoint = initialSource?.endpoint?.takeIf { it.isNotBlank() } ?: defaultEndpoint,
            rootPath = initialSource?.rootPath?.takeIf { it.isNotBlank() } ?: defaultRoot,
            username = initialSource?.username.orEmpty(),
            secret = bundle.accessToken
        )
        scope.launch {
            withContext(Dispatchers.IO) {
                AndroidDocHubBridge.saveDocCloudSource(appContext, src)
                AndroidDocHubBridge.saveOAuthTokenBundle(appContext, src.id, bundle)
            }
            onAuthorizedAndSaved(src, bundle)
        }
    }

    Dialog(
        onDismissRequest = { if (!exchanging) onDismiss() },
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
                        "网盘 OAuth 2.0 安全授权登录",
                        fontSize = 15.5.sp,
                        fontWeight = FontWeight.Bold,
                        color = StudioPalette.TextPrimary,
                        modifier = Modifier.weight(1f)
                    )
                    IconButton(onClick = onDismiss, enabled = !exchanging) {
                        Icon(Icons.Default.Close, contentDescription = "关闭")
                    }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    CloudOAuthProvider.entries.forEach { p ->
                        StudioChipButton(p.label, selected = provider == p) {
                            provider = p
                            displayName = "${p.label}（安全直连）"
                            activeSession = null
                        }
                    }
                }

                Text(
                    "采用标准 PKCE S256 动态密钥校验与本机硬件加密存储，支持浏览器回环自动接收授权码与后台静默自动续期。",
                    fontSize = 11.5.sp,
                    color = StudioPalette.TextMuted
                )

                if (existingBundle != null) {
                    Surface(
                        shape = RoundedCornerShape(10.dp),
                        color = StudioPalette.Elevated,
                        border = BorderStroke(1.dp, StudioPalette.Success),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Row(
                            modifier = Modifier.padding(10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text("已启用自动续期令牌 (${existingBundle.provider.label})", fontSize = 12.sp, fontWeight = FontWeight.Bold, color = StudioPalette.Success)
                                val expStr = SimpleDateFormat("MM-dd HH:mm", Locale.getDefault()).format(Date(existingBundle.expiresAtMs))
                                Text("下次自动静默刷新时间：$expStr", fontSize = 11.sp, color = StudioPalette.TextMuted)
                            }
                            if (existingBundle.refreshToken.isNotBlank() && initialSource != null) {
                                OutlinedButton(
                                    onClick = {
                                        exchanging = true
                                        scope.launch {
                                            val res = AndroidDocHubBridge.refreshOAuthTokenNow(appContext, initialSource.id)
                                            exchanging = false
                                            res.onSuccess { fresh ->
                                                onNotify("已静默续期访问令牌")
                                                onAuthorizedAndSaved(initialSource.copy(secret = fresh.accessToken), fresh)
                                            }.onFailure { err ->
                                                onNotify("令牌续期失败：${err.message}")
                                            }
                                        }
                                    },
                                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                                    shape = RoundedCornerShape(8.dp)
                                ) { Text("立即续期", fontSize = 11.sp) }
                            }
                        }
                    }
                }

                OutlinedTextField(
                    value = displayName,
                    onValueChange = { displayName = it },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("网盘名称") }
                )
                OutlinedTextField(
                    value = clientId,
                    onValueChange = { clientId = it },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("${provider.label} 应用 Client ID / AppKey") }
                )
                OutlinedTextField(
                    value = clientSecret,
                    onValueChange = { clientSecret = it },
                    singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("Client Secret（公开客户端可留空，百度网盘必填）") }
                )
                OutlinedTextField(
                    value = customRedirectUri,
                    onValueChange = { customRedirectUri = it },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("回调地址 Redirect URI（留空自动启用本机回环监听）") }
                )

                Button(
                    enabled = clientId.isNotBlank() && !exchanging,
                    onClick = {
                        runCatching { activeServerSocket?.close() }
                        val (session, srv) = AndroidDocHubBridge.createOAuthPkceLoopbackSession(
                            provider = provider,
                            clientId = clientId,
                            customRedirectUri = customRedirectUri
                        )
                        activeSession = session
                        activeServerSocket = srv
                        AndroidDocHubBridge.launchOAuthAuthorizeInBrowser(context, session.authorizeUrl)
                            .onFailure { onNotify("无法拉起系统浏览器，请手动复制授权链接：${it.message}") }
                        if (srv != null) {
                            waitingLoopback = true
                            val targetId = initialSource?.id ?: "doc_oauth_${System.currentTimeMillis()}"
                            scope.launch {
                                val codeRes = AndroidDocHubBridge.awaitLoopbackOAuthCode(srv, session)
                                waitingLoopback = false
                                codeRes.onSuccess { code ->
                                    manualCodeOrUrl = code
                                    exchanging = true
                                    val tokRes = AndroidDocHubBridge.exchangeOAuthCodeForTokens(
                                        appContext, targetId, session, code, clientSecret
                                    )
                                    exchanging = false
                                    tokRes.onSuccess { bundle -> finalizeTokenSave(bundle) }
                                        .onFailure { err -> onNotify("换取令牌失败：${err.message}") }
                                }
                            }
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text(
                        if (waitingLoopback) "正在等待浏览器授权回环回调..." else "1. 浏览器打开 ${provider.label} 授权页 (PKCE)",
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.SemiBold
                    )
                }

                val session = activeSession
                if (session != null) {
                    OutlinedTextField(
                        value = manualCodeOrUrl,
                        onValueChange = { manualCodeOrUrl = it },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("或粘贴授权回调链接 / 授权码 (code)") }
                    )
                    Button(
                        enabled = manualCodeOrUrl.isNotBlank() && !exchanging,
                        onClick = {
                            exchanging = true
                            val targetId = initialSource?.id ?: "doc_oauth_${System.currentTimeMillis()}"
                            scope.launch {
                                val res = AndroidDocHubBridge.exchangeOAuthCodeForTokens(
                                    appContext, targetId, session, manualCodeOrUrl, clientSecret
                                )
                                exchanging = false
                                res.onSuccess { bundle -> finalizeTokenSave(bundle) }
                                    .onFailure { err -> onNotify("授权码换取令牌失败：${err.message}") }
                            }
                        },
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(10.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = StudioPalette.Success)
                    ) {
                        Text(if (exchanging) "正在安全换取令牌..." else "2. 换取令牌并启用后台自动续期", color = Color(0xFF052E16), fontWeight = FontWeight.Bold)
                    }
                }
            }
        }
    }
}

// =============================================================================
// 4. Four Vertical Pro Tools Sub-Screen (Tab 4 · 专项工具)
//    - Batch Electronic Invoice Tax-Math & Duplicate Verifier -> 财务报销汇总表.xlsx
//    - Contract Anti-Tamper Character Diff -> HTML / PDF / Word (.docx) Report
//    - AI Photo Object Counter (钢管/原木/药片/零件 + Tap Add/Remove + Proof Image)
//    - Business Card Field Extractor -> RFC 2426 .vcf + 1-Tap Contacts Import
// =============================================================================
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun VerticalProToolsSubTabContent(
    onSaveExportedBytes: suspend (ByteArray, String, String, String, String) -> Result<ConvertedFileRecord>,
    onShareFile: (File, String) -> Unit,
    onCopyText: (String, String) -> Unit,
    onSetBusy: (String) -> Unit,
    onNotify: (String) -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var selectedTool by remember { mutableIntStateOf(0) } // 0=发票报销, 1=合同比对, 2=拍照点数, 3=名片通讯录

    // Tool 0: Invoice Batch Audit State
    var invoiceAudit by remember { mutableStateOf<InvoiceAuditSummary?>(null) }

    // Tool 1: Contract Anti-Tamper Diff State
    var leftContractUri by remember { mutableStateOf<Uri?>(null) }
    var leftContractName by remember { mutableStateOf("") }
    var rightContractUri by remember { mutableStateOf<Uri?>(null) }
    var rightContractName by remember { mutableStateOf("") }
    var leftDraftText by remember { mutableStateOf("") }
    var rightDraftText by remember { mutableStateOf("") }
    var showManualContractInput by remember { mutableStateOf(false) }
    var diffReport by remember { mutableStateOf<ContractDiffReport?>(null) }

    // Tool 2: AI Photo Object Counter State
    var countBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var countPreset by remember { mutableStateOf(ObjectCountPreset.STEEL_PIPE) }
    var countSensitivity by remember { mutableFloatStateOf(0.55f) }
    var countMarkers by remember { mutableStateOf<List<DetectedObjectMarker>>(emptyList()) }
    var countStageSize by remember { mutableStateOf(IntSize(1, 1)) }

    // Tool 3: Business Card vCard 3.0 State
    var cardProfile by remember { mutableStateOf<BusinessCardProfile?>(null) }
    var cardName by remember { mutableStateOf("") }
    var cardTitle by remember { mutableStateOf("") }
    var cardOrg by remember { mutableStateOf("") }
    var cardMobile by remember { mutableStateOf("") }
    var cardWorkPhone by remember { mutableStateOf("") }
    var cardEmail by remember { mutableStateOf("") }
    var cardWebsite by remember { mutableStateOf("") }
    var cardAddress by remember { mutableStateOf("") }

    val invoiceBatchPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenMultipleDocuments()
    ) { uris ->
        if (uris.isNotEmpty()) {
            scope.launch {
                onSetBusy("正在批量识别 ${uris.size} 份电子发票并核验税额勾稽...")
                val res = AndroidDocHubBridge.batchAuditInvoicesFromUris(appContext, uris)
                onSetBusy("")
                res.onSuccess { summary ->
                    invoiceAudit = summary
                    onNotify("已完成 ${summary.records.size} 张发票核验：有效 ${summary.validCount} 张，重复 ${summary.duplicateCount} 张，税额异常 ${summary.mathMismatchCount} 张")
                }.onFailure { err ->
                    onNotify("发票批量核验失败：${err.message}")
                }
            }
        }
    }

    val leftContractPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri != null) {
            leftContractUri = uri
            leftContractName = uri.lastPathSegment?.substringAfterLast('/') ?: "原版合同"
        }
    }

    val rightContractPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri != null) {
            rightContractUri = uri
            rightContractName = uri.lastPathSegment?.substringAfterLast('/') ?: "签署版合同"
        }
    }

    val objectCountImagePicker = rememberLauncherForActivityResult(
        ActivityResultContracts.GetContent()
    ) { uri ->
        if (uri != null) {
            scope.launch {
                onSetBusy("正在载入照片并智能识别目标数量...")
                val loaded = withContext(Dispatchers.IO) {
                    val bmp = StudioBitmapEngine.loadBitmapFromUri(appContext, uri, 1800) ?: return@withContext null
                    val markers = AndroidDocHubBridge.detectObjectsInBitmap(bmp, countPreset, countSensitivity)
                    bmp to markers
                }
                onSetBusy("")
                if (loaded != null) {
                    countBitmap = loaded.first
                    countMarkers = loaded.second
                    onNotify("已自动识别 ${loaded.second.size} ${countPreset.unitName}（点击画面可手动增删序号）")
                } else {
                    onNotify("无法读取所选照片")
                }
            }
        }
    }

    val businessCardImagePicker = rememberLauncherForActivityResult(
        ActivityResultContracts.GetContent()
    ) { uri ->
        if (uri != null) {
            scope.launch {
                onSetBusy("正在识别名片信息...")
                val res = withContext(Dispatchers.IO) {
                    val bmp = StudioBitmapEngine.loadBitmapFromUri(appContext, uri, 2000)
                        ?: return@withContext Result.failure<BusinessCardProfile>(IllegalStateException("无法读取名片图片"))
                    try {
                        AndroidDocHubBridge.recognizeBusinessCardBitmap(bmp)
                    } finally {
                        bmp.recycle()
                    }
                }
                onSetBusy("")
                res.onSuccess { prof ->
                    cardProfile = prof
                    cardName = prof.fullName
                    cardTitle = prof.title
                    cardOrg = prof.organization
                    cardMobile = prof.mobilePhones.joinToString(", ")
                    cardWorkPhone = prof.workPhones.joinToString(", ")
                    cardEmail = prof.emails.joinToString(", ")
                    cardWebsite = prof.website
                    cardAddress = prof.address
                    onNotify("已提取联系人：${prof.fullName}")
                }.onFailure { err ->
                    onNotify("名片识别失败：${err.message}")
                }
            }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        // 4 Vertical Tool Selector Chips
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            val tools = listOf("发票报销核验", "合同防篡改比对", "拍照智能点数", "名片导通讯录")
            tools.forEachIndexed { idx, label ->
                StudioChipButton(label, selected = selectedTool == idx) { selectedTool = idx }
            }
        }

        when (selectedTool) {
            // -----------------------------------------------------------------
            // Tool 0: Electronic Invoice Batch Verifier -> 财务报销汇总表.xlsx
            // -----------------------------------------------------------------
            0 -> {
                StudioSectionCard {
                    Text("电子发票批量核验与财务报销汇总", fontSize = 14.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary)
                    Text(
                        "支持同时导入多张发票图片或电子发票 PDF，自动校验「不含税金额 + 税额 == 价税合计」勾稽关系并拦截重复发票号，一键导出标准财务报销汇总表 (.xlsx)。",
                        fontSize = 11.5.sp,
                        color = StudioPalette.TextMuted
                    )
                    Button(
                        onClick = { invoiceBatchPicker.launch(arrayOf("image/*", "application/pdf")) },
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Text("批量导入电子发票（图片 / PDF）", fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
                    }

                    val audit = invoiceAudit
                    if (audit != null) {
                        Surface(
                            shape = RoundedCornerShape(10.dp),
                            color = StudioPalette.Elevated,
                            border = BorderStroke(1.dp, StudioPalette.BrandRing),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                Text(
                                    "共 ${audit.records.size} 张 · 有效去重合计：¥${String.format(Locale.ROOT, "%.2f", audit.totalAmountWithTax)}",
                                    fontSize = 13.5.sp,
                                    fontWeight = FontWeight.Bold,
                                    color = StudioPalette.Success
                                )
                                Text(
                                    "不含税：¥${String.format(Locale.ROOT, "%.2f", audit.totalAmountExclTax)} · 税额：¥${String.format(Locale.ROOT, "%.2f", audit.totalTaxAmount)} · 重复预警：${audit.duplicateCount} 张 · 税额异常：${audit.mathMismatchCount} 张",
                                    fontSize = 11.5.sp,
                                    color = StudioPalette.TextSecondary
                                )
                            }
                        }

                        Button(
                            onClick = {
                                scope.launch {
                                    onSetBusy("正在生成财务报销汇总表 (.xlsx)...")
                                    val xlsxBytes = withContext(Dispatchers.Default) {
                                        OfficeOpenXmlExporter.buildInvoiceReimbursementXlsx(audit)
                                    }
                                    val fname = "财务报销汇总表_${SimpleDateFormat("yyyyMMdd_HHmm", Locale.getDefault()).format(Date())}.xlsx"
                                    val saved = onSaveExportedBytes(
                                        xlsxBytes,
                                        fname,
                                        "xlsx",
                                        "发票报销核验",
                                        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                                    )
                                    onSetBusy("")
                                    saved.onSuccess { rec ->
                                        onNotify("已生成财务报销汇总表：${rec.title}")
                                        onShareFile(File(rec.filePath), "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
                                    }.onFailure { err ->
                                        onNotify("导出报销表失败：${err.message}")
                                    }
                                }
                            },
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(10.dp)
                        ) {
                            Text("导出财务报销汇总表 (.xlsx)", fontWeight = FontWeight.Bold)
                        }

                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            audit.records.forEachIndexed { idx, inv ->
                                val borderColor = when {
                                    inv.isDuplicate -> StudioPalette.Danger
                                    !inv.taxMathValid -> StudioPalette.ProText
                                    else -> StudioPalette.BorderSubtle
                                }
                                Surface(
                                    shape = RoundedCornerShape(10.dp),
                                    color = StudioPalette.Elevated,
                                    border = BorderStroke(1.dp, borderColor),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                        Row(verticalAlignment = Alignment.CenterVertically) {
                                            Text(
                                                "#${idx + 1} 号码：${inv.invoiceNumber.ifBlank { "未识别" }}",
                                                fontSize = 12.5.sp,
                                                fontWeight = FontWeight.Bold,
                                                color = StudioPalette.TextPrimary,
                                                modifier = Modifier.weight(1f)
                                            )
                                            Text(
                                                "¥${String.format(Locale.ROOT, "%.2f", inv.totalWithTax)}",
                                                fontSize = 13.sp,
                                                fontWeight = FontWeight.Bold,
                                                color = if (inv.isDuplicate) StudioPalette.Danger else StudioPalette.BrandText
                                            )
                                        }
                                        Text(
                                            "销售方：${inv.sellerName.ifBlank { "—" }} · 日期：${inv.issueDate.ifBlank { "—" }}",
                                            fontSize = 11.sp,
                                            color = StudioPalette.TextMuted
                                        )
                                        Text(
                                            "金额 ${String.format(Locale.ROOT, "%.2f", inv.amountExclTax)} + 税额 ${String.format(Locale.ROOT, "%.2f", inv.taxAmount)} · ${inv.auditNote}",
                                            fontSize = 11.sp,
                                            color = when {
                                                inv.isDuplicate -> StudioPalette.Danger
                                                !inv.taxMathValid -> StudioPalette.ProText
                                                else -> StudioPalette.Success
                                            }
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // -----------------------------------------------------------------
            // Tool 1: Contract Anti-Tamper Character Diff -> HTML / PDF / DOCX
            // -----------------------------------------------------------------
            1 -> {
                StudioSectionCard {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            "合同防篡改逐字比对",
                            fontSize = 14.5.sp,
                            fontWeight = FontWeight.Bold,
                            color = StudioPalette.TextPrimary,
                            modifier = Modifier.weight(1f)
                        )
                        StudioChipButton(
                            if (showManualContractInput) "文件比对" else "文本比对",
                            selected = showManualContractInput
                        ) { showManualContractInput = !showManualContractInput }
                    }
                    Text(
                        "对比原版定稿与对方回传签署件（图片或 PDF），逐字标出删除（红）、新增（绿）、变更（黄），并对金额、日期、违约权责等关键变动发出预警。",
                        fontSize = 11.5.sp,
                        color = StudioPalette.TextMuted
                    )

                    if (!showManualContractInput) {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                            OutlinedButton(
                                onClick = { leftContractPicker.launch(arrayOf("image/*", "application/pdf")) },
                                modifier = Modifier.weight(1f),
                                shape = RoundedCornerShape(10.dp)
                            ) {
                                Text(
                                    if (leftContractUri == null) "选择基准合同" else "基准：${leftContractName.take(8)}",
                                    fontSize = 12.sp,
                                    maxLines = 1
                                )
                            }
                            OutlinedButton(
                                onClick = { rightContractPicker.launch(arrayOf("image/*", "application/pdf")) },
                                modifier = Modifier.weight(1f),
                                shape = RoundedCornerShape(10.dp)
                            ) {
                                Text(
                                    if (rightContractUri == null) "选择签署版合同" else "比对：${rightContractName.take(8)}",
                                    fontSize = 12.sp,
                                    maxLines = 1
                                )
                            }
                        }
                        Button(
                            enabled = leftContractUri != null && rightContractUri != null,
                            onClick = {
                                val u1 = leftContractUri ?: return@Button
                                val u2 = rightContractUri ?: return@Button
                                scope.launch {
                                    onSetBusy("正在离线提取两份合同全文并执行逐字防篡改比对...")
                                    val res = AndroidDocHubBridge.compareContractsFromUris(appContext, u1, u2)
                                    onSetBusy("")
                                    res.onSuccess { rep ->
                                        diffReport = rep
                                        onNotify("比对完成：一致性 ${rep.similarityPct}%，发现 ${rep.highRiskAlerts.size} 项关键预警")
                                    }.onFailure { err ->
                                        onNotify("合同比对失败：${err.message}")
                                    }
                                }
                            },
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(10.dp)
                        ) { Text("开始防篡改逐字比对", fontWeight = FontWeight.SemiBold) }
                    } else {
                        OutlinedTextField(
                            value = leftDraftText,
                            onValueChange = { leftDraftText = it },
                            modifier = Modifier.fillMaxWidth().heightIn(min = 90.dp, max = 150.dp),
                            label = { Text("原版合同文本") }
                        )
                        OutlinedTextField(
                            value = rightDraftText,
                            onValueChange = { rightDraftText = it },
                            modifier = Modifier.fillMaxWidth().heightIn(min = 90.dp, max = 150.dp),
                            label = { Text("签署版合同文本") }
                        )
                        Button(
                            enabled = leftDraftText.isNotBlank() && rightDraftText.isNotBlank(),
                            onClick = {
                                diffReport = DocScannerAlgorithms.computeContractAntiTamperDiff(
                                    leftDraftText, rightDraftText, "原版合同", "签署版合同"
                                )
                            },
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(10.dp)
                        ) { Text("立即逐字比对") }
                    }

                    val rep = diffReport
                    if (rep != null) {
                        Surface(
                            shape = RoundedCornerShape(10.dp),
                            color = StudioPalette.Elevated,
                            border = BorderStroke(1.dp, if (rep.highRiskAlerts.isNotEmpty()) StudioPalette.ProText else StudioPalette.Success),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                Text(
                                    "一致性 ${rep.similarityPct}% · 变更 ${rep.modifiedClauseCount} 段 · 删 -${rep.removedCharCount} 字 · 增 +${rep.addedCharCount} 字",
                                    fontSize = 12.5.sp,
                                    fontWeight = FontWeight.Bold,
                                    color = StudioPalette.TextPrimary
                                )
                                rep.highRiskAlerts.forEach { alert ->
                                    Text("⚠ $alert", fontSize = 11.5.sp, color = StudioPalette.ProText)
                                }
                            }
                        }

                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                            OutlinedButton(
                                onClick = {
                                    scope.launch {
                                        val html = DocScannerAlgorithms.renderContractDiffHtml(rep).toByteArray(Charsets.UTF_8)
                                        val fname = "合同比对报告_${System.currentTimeMillis() / 1000}.html"
                                        onSaveExportedBytes(html, fname, "html", "合同防篡改", "text/html")
                                            .onSuccess { onShareFile(File(it.filePath), "text/html") }
                                    }
                                },
                                modifier = Modifier.weight(1f),
                                contentPadding = STUDIO_BTN_PAD,
                                shape = RoundedCornerShape(9.dp)
                            ) { Text("导 HTML", fontSize = 11.5.sp) }
                            Button(
                                onClick = {
                                    scope.launch {
                                        onSetBusy("正在生成合同比对 PDF 报告...")
                                        val pdfRes = withContext(Dispatchers.Default) { AndroidDocHubBridge.exportContractDiffPdf(rep) }
                                        onSetBusy("")
                                        pdfRes.onSuccess { bytes ->
                                            val fname = "合同比对报告_${System.currentTimeMillis() / 1000}.pdf"
                                            onSaveExportedBytes(bytes, fname, "pdf", "合同防篡改", "application/pdf")
                                                .onSuccess { onShareFile(File(it.filePath), "application/pdf") }
                                        }.onFailure { onNotify("生成 PDF 失败：${it.message}") }
                                    }
                                },
                                modifier = Modifier.weight(1f),
                                contentPadding = STUDIO_BTN_PAD,
                                shape = RoundedCornerShape(9.dp)
                            ) { Text("导 PDF", fontSize = 11.5.sp) }
                            OutlinedButton(
                                onClick = {
                                    scope.launch {
                                        val docx = withContext(Dispatchers.Default) { OfficeOpenXmlExporter.buildContractDiffDocx(rep) }
                                        val fname = "合同比对报告_${System.currentTimeMillis() / 1000}.docx"
                                        val mime = "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                                        onSaveExportedBytes(docx, fname, "docx", "合同防篡改", mime)
                                            .onSuccess { onShareFile(File(it.filePath), mime) }
                                    }
                                },
                                modifier = Modifier.weight(1f),
                                contentPadding = STUDIO_BTN_PAD,
                                shape = RoundedCornerShape(9.dp)
                            ) { Text("导 Word", fontSize = 11.5.sp) }
                        }

                        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            rep.rows.filter { it.kind != ContractDiffKind.UNCHANGED || rep.rows.size <= 12 }.take(40).forEach { row ->
                                val cardBg = when (row.kind) {
                                    ContractDiffKind.REMOVED -> Color(0x28EF4444)
                                    ContractDiffKind.ADDED -> Color(0x2810B981)
                                    ContractDiffKind.MODIFIED -> Color(0x28F59E0B)
                                    ContractDiffKind.UNCHANGED -> StudioPalette.Elevated
                                }
                                val tagColor = when (row.kind) {
                                    ContractDiffKind.REMOVED -> StudioPalette.Danger
                                    ContractDiffKind.ADDED -> StudioPalette.Success
                                    ContractDiffKind.MODIFIED -> StudioPalette.ProText
                                    ContractDiffKind.UNCHANGED -> StudioPalette.TextMuted
                                }
                                Surface(
                                    shape = RoundedCornerShape(9.dp),
                                    color = cardBg,
                                    border = BorderStroke(1.dp, tagColor.copy(alpha = 0.55f)),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Column(modifier = Modifier.padding(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text(
                                            "第 ${row.clauseIndex} 段 · ${when (row.kind) {
                                                ContractDiffKind.REMOVED -> "原文被删（红）"
                                                ContractDiffKind.ADDED -> "新增条款（绿）"
                                                ContractDiffKind.MODIFIED -> "字词修改（黄）"
                                                ContractDiffKind.UNCHANGED -> "无变化"
                                            }}",
                                            fontSize = 11.sp,
                                            fontWeight = FontWeight.Bold,
                                            color = tagColor
                                        )
                                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                            Text(
                                                "基准：${row.originalText.ifBlank { "（无）" }}",
                                                fontSize = 11.5.sp,
                                                color = if (row.kind == ContractDiffKind.REMOVED) StudioPalette.Danger else StudioPalette.TextSecondary,
                                                modifier = Modifier.weight(1f)
                                            )
                                            Text(
                                                "签署：${row.revisedText.ifBlank { "（无）" }}",
                                                fontSize = 11.5.sp,
                                                color = when (row.kind) {
                                                    ContractDiffKind.ADDED -> StudioPalette.Success
                                                    ContractDiffKind.MODIFIED -> StudioPalette.ProText
                                                    else -> StudioPalette.TextPrimary
                                                },
                                                modifier = Modifier.weight(1f)
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // -----------------------------------------------------------------
            // Tool 2: AI Photo Object Counter (钢管/原木/药片/零件)
            // -----------------------------------------------------------------
            2 -> {
                StudioSectionCard {
                    Text("拍照智能点数（钢管 / 原木 / 药片 / 零件）", fontSize = 14.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary)
                    Text(
                        "离线自动检测圆形截面与独立颗粒目标并逐一打标编号；轻触画面上已有编号即可移除误标，轻触空白目标即可补标并自动重排 1..N。",
                        fontSize = 11.5.sp,
                        color = StudioPalette.TextMuted
                    )

                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        ObjectCountPreset.entries.forEach { p ->
                            StudioChipButton(p.label, selected = countPreset == p) {
                                countPreset = p
                                val bmp = countBitmap
                                if (bmp != null) {
                                    scope.launch {
                                        countMarkers = withContext(Dispatchers.Default) {
                                            AndroidDocHubBridge.detectObjectsInBitmap(bmp, p, countSensitivity)
                                        }
                                    }
                                }
                            }
                        }
                    }

                    Button(
                        onClick = { objectCountImagePicker.launch("image/*") },
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(10.dp)
                    ) { Text("选择照片开始智能清点", fontWeight = FontWeight.SemiBold) }

                    val bmp = countBitmap
                    if (bmp != null) {
                        Text(
                            "当前清点结果：共 ${countMarkers.size} ${countPreset.unitName} · 检测灵敏度 ${(countSensitivity * 100).roundToInt()}%",
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Bold,
                            color = StudioPalette.Success
                        )
                        Slider(
                            value = countSensitivity,
                            onValueChange = { s ->
                                countSensitivity = s
                            },
                            onValueChangeFinished = {
                                scope.launch {
                                    countMarkers = withContext(Dispatchers.Default) {
                                        AndroidDocHubBridge.detectObjectsInBitmap(bmp, countPreset, countSensitivity)
                                    }
                                }
                            },
                            valueRange = 0.2f..0.9f
                        )

                        val latestMarkers by rememberUpdatedState(countMarkers)
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(320.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(StudioPalette.Stage)
                                .border(1.dp, StudioPalette.BorderStrong, RoundedCornerShape(10.dp))
                                .onSizeChanged { countStageSize = it },
                            contentAlignment = Alignment.Center
                        ) {
                            val cw = countStageSize.width.toFloat().coerceAtLeast(1f)
                            val ch = countStageSize.height.toFloat().coerceAtLeast(1f)
                            val sc = min(cw / bmp.width.toFloat(), ch / bmp.height.toFloat())
                            val dw = (bmp.width * sc).coerceAtLeast(1f)
                            val dh = (bmp.height * sc).coerceAtLeast(1f)
                            val dl = (cw - dw) * 0.5f
                            val dt = (ch - dh) * 0.5f
                            val latestRect by rememberUpdatedState(floatArrayOf(dl, dt, dw, dh))

                            Image(
                                bitmap = bmp.asImageBitmap(),
                                contentDescription = "清点照片",
                                contentScale = ContentScale.Fit,
                                modifier = Modifier.fillMaxSize()
                            )

                            Canvas(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .pointerInput(bmp) {
                                        detectTapGestures { tap ->
                                            val r = latestRect
                                            val nx = (tap.x - r[0]) / r[2]
                                            val ny = (tap.y - r[1]) / r[3]
                                            if (nx in 0f..1f && ny in 0f..1f) {
                                                countMarkers = DocScannerAlgorithms.toggleOrAddObjectMarker(
                                                    latestMarkers, nx, ny
                                                )
                                            }
                                        }
                                    }
                            ) {
                                val minSide = min(dw, dh)
                                for (m in countMarkers) {
                                    val cx = dl + m.xNorm * dw
                                    val cy = dt + m.yNorm * dh
                                    val rad = (m.radiusNorm * minSide).coerceIn(9.dp.toPx(), 24.dp.toPx())
                                    drawCircle(
                                        color = if (m.manual) Color(0xDD2563EB) else Color(0xDD16A34A),
                                        radius = rad,
                                        center = Offset(cx, cy)
                                    )
                                    drawCircle(
                                        color = Color.White,
                                        radius = rad,
                                        center = Offset(cx, cy),
                                        style = Stroke(2.dp.toPx())
                                    )
                                    drawIntoCanvas { c ->
                                        val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply {
                                            color = android.graphics.Color.WHITE
                                            textSize = rad * 0.95f
                                            typeface = android.graphics.Typeface.DEFAULT_BOLD
                                            textAlign = android.graphics.Paint.Align.CENTER
                                        }
                                        c.nativeCanvas.drawText(m.index.toString(), cx, cy + paint.textSize * 0.34f, paint)
                                    }
                                }
                            }
                        }

                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                            OutlinedButton(
                                onClick = { countMarkers = emptyList() },
                                modifier = Modifier.weight(1f),
                                shape = RoundedCornerShape(10.dp)
                            ) { Text("清空标记") }
                            Button(
                                onClick = {
                                    scope.launch {
                                        onSetBusy("正在生成带序号计数核验凭证图...")
                                        val res = withContext(Dispatchers.IO) {
                                            val proofBmp = AndroidDocHubBridge.renderObjectCountProofBitmap(bmp, countMarkers, countPreset)
                                            val jpg = StudioBitmapEngine.encodeBitmapBytes(proofBmp, ExportImageFormat.JPEG, 93)
                                            proofBmp.recycle()
                                            val fname = "${countPreset.label}_${countMarkers.size}${countPreset.unitName}_${System.currentTimeMillis() / 1000}.jpg"
                                            StudioBitmapEngine.saveImageToGallery(appContext, jpg, fname, "image/jpeg")
                                            onSaveExportedBytes(jpg, fname, "jpg", "拍照点数凭证", "image/jpeg")
                                        }
                                        onSetBusy("")
                                        res.onSuccess { rec ->
                                            onNotify("已保存计数凭证图至相册（共 ${countMarkers.size} ${countPreset.unitName}）")
                                            onShareFile(File(rec.filePath), "image/jpeg")
                                        }
                                    }
                                },
                                modifier = Modifier.weight(1.4f),
                                shape = RoundedCornerShape(10.dp)
                            ) { Text("导出计数凭证图", fontWeight = FontWeight.Bold) }
                        }
                    }
                }
            }

            // -----------------------------------------------------------------
            // Tool 3: Business Card Extractor -> RFC 2426 .vcf + Contacts Import
            // -----------------------------------------------------------------
            else -> {
                StudioSectionCard {
                    Text("名片智能识别与一键导入通讯录", fontSize = 14.5.sp, fontWeight = FontWeight.Bold, color = StudioPalette.TextPrimary)
                    Text(
                        "离线识别纸质名片上的姓名、职务、公司、手机、固话、邮箱与地址，生成标准电子名片 (.vcf) 并一键唤起系统通讯录保存。",
                        fontSize = 11.5.sp,
                        color = StudioPalette.TextMuted
                    )
                    Button(
                        onClick = { businessCardImagePicker.launch("image/*") },
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(10.dp)
                    ) { Text("拍摄 / 选择名片照片识别", fontWeight = FontWeight.SemiBold) }

                    OutlinedTextField(value = cardName, onValueChange = { cardName = it }, singleLine = true, modifier = Modifier.fillMaxWidth(), label = { Text("姓名") })
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                        OutlinedTextField(value = cardTitle, onValueChange = { cardTitle = it }, singleLine = true, modifier = Modifier.weight(1f), label = { Text("职务 / 头衔") })
                        OutlinedTextField(value = cardMobile, onValueChange = { cardMobile = it }, singleLine = true, modifier = Modifier.weight(1f), label = { Text("手机号码") })
                    }
                    OutlinedTextField(value = cardOrg, onValueChange = { cardOrg = it }, singleLine = true, modifier = Modifier.fillMaxWidth(), label = { Text("公司 / 机构名称") })
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                        OutlinedTextField(value = cardWorkPhone, onValueChange = { cardWorkPhone = it }, singleLine = true, modifier = Modifier.weight(1f), label = { Text("办公固话") })
                        OutlinedTextField(value = cardEmail, onValueChange = { cardEmail = it }, singleLine = true, modifier = Modifier.weight(1f), label = { Text("电子邮箱") })
                    }
                    OutlinedTextField(value = cardWebsite, onValueChange = { cardWebsite = it }, singleLine = true, modifier = Modifier.fillMaxWidth(), label = { Text("网址") })
                    OutlinedTextField(value = cardAddress, onValueChange = { cardAddress = it }, singleLine = true, modifier = Modifier.fillMaxWidth(), label = { Text("办公地址") })

                    fun currentProfile(): BusinessCardProfile = BusinessCardProfile(
                        fullName = cardName.trim().ifBlank { "联系人" },
                        title = cardTitle.trim(),
                        organization = cardOrg.trim(),
                        mobilePhones = cardMobile.split(',', '，', ';').map { it.trim() }.filter { it.isNotEmpty() },
                        workPhones = cardWorkPhone.split(',', '，', ';').map { it.trim() }.filter { it.isNotEmpty() },
                        emails = cardEmail.split(',', '，', ';').map { it.trim() }.filter { it.isNotEmpty() },
                        website = cardWebsite.trim(),
                        address = cardAddress.trim()
                    )

                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                        Button(
                            enabled = cardName.isNotBlank() || cardMobile.isNotBlank(),
                            onClick = {
                                val prof = currentProfile()
                                scope.launch {
                                    val vcfBytes = DocScannerAlgorithms.buildVCard30(prof).toByteArray(Charsets.UTF_8)
                                    val fname = "${prof.fullName}_名片.vcf"
                                    val saved = onSaveExportedBytes(vcfBytes, fname, "vcf", "电子名片", "text/x-vcard")
                                    saved.onSuccess { rec ->
                                        AndroidDocHubBridge.importVCardToSystemContacts(context, File(rec.filePath), prof)
                                            .onSuccess { onNotify("已拉起手机通讯录导入「${prof.fullName}」") }
                                            .onFailure { err -> onNotify("已保存名片文件，请手动点击打开：${err.message}") }
                                    }
                                }
                            },
                            modifier = Modifier.weight(1.3f),
                            shape = RoundedCornerShape(10.dp)
                        ) { Text("一键导入手机通讯录", fontWeight = FontWeight.Bold) }

                        OutlinedButton(
                            enabled = cardName.isNotBlank() || cardMobile.isNotBlank(),
                            onClick = {
                                val prof = currentProfile()
                                scope.launch {
                                    val vcfText = DocScannerAlgorithms.buildVCard30(prof)
                                    onCopyText("vCard 电子名片", vcfText)
                                    val fname = "${prof.fullName}_名片.vcf"
                                    onSaveExportedBytes(vcfText.toByteArray(Charsets.UTF_8), fname, "vcf", "电子名片", "text/x-vcard")
                                        .onSuccess { onShareFile(File(it.filePath), "text/x-vcard") }
                                }
                            },
                            modifier = Modifier.weight(1f),
                            shape = RoundedCornerShape(10.dp)
                        ) { Text("导出 .vcf 名片") }
                    }
                }
            }
        }
    }
}
