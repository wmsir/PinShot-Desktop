package cn.fwpt.pinshot.mobile.ui

import android.content.Context
import android.content.ContextWrapper
import android.graphics.ImageFormat
import android.os.SystemClock
import android.util.Size
import android.view.ViewGroup
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageCapture
import androidx.camera.core.ImageCaptureException
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CameraAlt
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.FlashOff
import androidx.compose.material.icons.filled.FlashOn
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import androidx.lifecycle.LifecycleOwner
import cn.fwpt.pinshot.mobile.core.DocScannerAlgorithms
import cn.fwpt.pinshot.mobile.core.DocScannerUltimateEngine
import cn.fwpt.pinshot.mobile.core.LiveEdgeStabilityState
import cn.fwpt.pinshot.mobile.core.LiveEdgeStabilityTracker
import cn.fwpt.pinshot.mobile.core.NormPoint
import cn.fwpt.pinshot.mobile.core.PageTurnEvaluation
import cn.fwpt.pinshot.mobile.core.PageTurnPhase
import cn.fwpt.pinshot.mobile.core.ScanQuad
import kotlinx.coroutines.delay
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.max
import kotlin.math.roundToInt

private tailrec fun Context.findLifecycleOwner(): LifecycleOwner? = when (this) {
    is LifecycleOwner -> this
    is ContextWrapper -> baseContext.findLifecycleOwner()
    else -> null
}

private fun isMeaningfulDetectedQuad(quad: ScanQuad): Boolean {
    if (quad == ScanQuad.FULL) return false
    val pts = listOf(quad.tl, quad.tr, quad.br, quad.bl)
    val area = LiveEdgeStabilityTracker.polygonArea(pts)
    if (area < 0.075f || area > 0.945f) return false
    val eps = 0.014f
    val hugsAllEdges = quad.tl.x < eps && quad.tl.y < eps &&
        quad.tr.x > 1f - eps && quad.tr.y < eps &&
        quad.br.x > 1f - eps && quad.br.y > 1f - eps &&
        quad.bl.x < eps && quad.bl.y > 1f - eps
    return !hugsAllEdges
}

private fun mapUprightNormToFillCenter(
    pt: NormPoint,
    frameW: Int,
    frameH: Int,
    viewW: Float,
    viewH: Float
): Offset {
    if (frameW <= 0 || frameH <= 0 || viewW <= 1f || viewH <= 1f) {
        return Offset(pt.x.coerceIn(0f, 1f) * viewW, pt.y.coerceIn(0f, 1f) * viewH)
    }
    val fw = frameW.toFloat()
    val fh = frameH.toFloat()
    val scale = max(viewW / fw, viewH / fh)
    val scaledW = fw * scale
    val scaledH = fh * scale
    val offsetX = (viewW - scaledW) * 0.5f
    val offsetY = (viewH - scaledH) * 0.5f
    return Offset(
        x = (offsetX + pt.x.coerceIn(0f, 1f) * scaledW).coerceIn(0f, viewW),
        y = (offsetY + pt.y.coerceIn(0f, 1f) * scaledH).coerceIn(0f, viewH)
    )
}

/**
 * Downsamples an incoming YUV_420_888 camera frame directly into an upright compact RGBA buffer
 * (max edge 160 px) so edge detection runs smoothly at <1 ms per frame with minimal allocation.
 */
private fun downsampleImageProxyToUprightRgba(
    imageProxy: ImageProxy,
    maxSide: Int = 160
): Triple<ByteArray, Int, Int>? {
    if (imageProxy.format != ImageFormat.YUV_420_888 || imageProxy.planes.size < 3) return null
    val srcW = imageProxy.width
    val srcH = imageProxy.height
    if (srcW < 8 || srcH < 8) return null

    val rotation = ((imageProxy.imageInfo.rotationDegrees % 360) + 360) % 360
    val uprightW = if (rotation == 90 || rotation == 270) srcH else srcW
    val uprightH = if (rotation == 90 || rotation == 270) srcW else srcH

    val scale = if (max(uprightW, uprightH) > maxSide) {
        maxSide.toFloat() / max(uprightW, uprightH).toFloat()
    } else {
        1f
    }
    val dstW = max(8, (uprightW * scale).roundToInt())
    val dstH = max(8, (uprightH * scale).roundToInt())

    val yPlane = imageProxy.planes[0]
    val uPlane = imageProxy.planes[1]
    val vPlane = imageProxy.planes[2]
    val yBuf = yPlane.buffer
    val uBuf = uPlane.buffer
    val vBuf = vPlane.buffer
    val yRowStride = yPlane.rowStride
    val yPixStride = yPlane.pixelStride
    val uRowStride = uPlane.rowStride
    val uPixStride = uPlane.pixelStride
    val vRowStride = vPlane.rowStride
    val vPixStride = vPlane.pixelStride
    val yLim = yBuf.limit()
    val uLim = uBuf.limit()
    val vLim = vBuf.limit()

    val out = ByteArray(dstW * dstH * 4)
    val denomX = max(1, dstW - 1)
    val denomY = max(1, dstH - 1)
    var outOff = 0

    for (dy in 0 until dstH) {
        val uy = (dy * (uprightH - 1)) / denomY
        for (dx in 0 until dstW) {
            val ux = (dx * (uprightW - 1)) / denomX
            val sx: Int
            val sy: Int
            when (rotation) {
                90 -> {
                    sx = uy
                    sy = srcH - 1 - ux
                }
                180 -> {
                    sx = srcW - 1 - ux
                    sy = srcH - 1 - uy
                }
                270 -> {
                    sx = srcW - 1 - uy
                    sy = ux
                }
                else -> {
                    sx = ux
                    sy = uy
                }
            }
            val csx = sx.coerceIn(0, srcW - 1)
            val csy = sy.coerceIn(0, srcH - 1)
            val yIdx = csy * yRowStride + csx * yPixStride
            val uvX = csx ushr 1
            val uvY = csy ushr 1
            val uIdx = uvY * uRowStride + uvX * uPixStride
            val vIdx = uvY * vRowStride + uvX * vPixStride

            val yVal = if (yIdx in 0 until yLim) yBuf.get(yIdx).toInt() and 0xFF else 128
            val uVal = if (uIdx in 0 until uLim) uBuf.get(uIdx).toInt() and 0xFF else 128
            val vVal = if (vIdx in 0 until vLim) vBuf.get(vIdx).toInt() and 0xFF else 128

            val c = max(0, yVal - 16)
            val d = uVal - 128
            val e = vVal - 128
            val r = ((298 * c + 409 * e + 128) shr 8).coerceIn(0, 255)
            val g = ((298 * c - 100 * d - 208 * e + 128) shr 8).coerceIn(0, 255)
            val b = ((298 * c + 516 * d + 128) shr 8).coerceIn(0, 255)

            out[outOff++] = r.toByte()
            out[outOff++] = g.toByte()
            out[outOff++] = b.toByte()
            out[outOff++] = 255.toByte()
        }
    }
    return Triple(out, dstW, dstH)
}

@Composable
fun LiveDocumentCameraDialog(
    initialAutoShutter: Boolean = true,
    existingPageCount: Int = 0,
    onAutoShutterChanged: (Boolean) -> Unit = {},
    onPhotoCaptured: (File, ScanQuad?) -> Unit,
    onFallbackToSystemCamera: () -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val lifecycleOwner = remember(context) { context.findLifecycleOwner() }
    val mainExecutor = remember(appContext) { ContextCompat.getMainExecutor(appContext) }

    val latestOnPhotoCaptured by rememberUpdatedState(onPhotoCaptured)
    val latestOnFallback by rememberUpdatedState(onFallbackToSystemCamera)

    var autoShutterEnabled by remember { mutableStateOf(initialAutoShutter) }
    var pageTurnModeEnabled by remember { mutableStateOf(false) }
    var pageTurnEval by remember { mutableStateOf<PageTurnEvaluation?>(null) }
    var torchEnabled by remember { mutableStateOf(false) }
    var hasFlashUnit by remember { mutableStateOf(false) }
    var cameraReady by remember { mutableStateOf(false) }
    var bindError by remember { mutableStateOf("") }
    var isCapturing by remember { mutableStateOf(false) }
    var sessionCapturedCount by remember { mutableIntStateOf(0) }
    var showShutterFlash by remember { mutableStateOf(false) }
    var cooldownNotice by remember { mutableStateOf(false) }

    var liveState by remember { mutableStateOf<LiveEdgeStabilityState?>(null) }
    var analyzedFrameW by remember { mutableIntStateOf(0) }
    var analyzedFrameH by remember { mutableIntStateOf(0) }

    var boundCamera by remember { mutableStateOf<Camera?>(null) }
    var boundImageCapture by remember { mutableStateOf<ImageCapture?>(null) }

    val tracker = remember {
        LiveEdgeStabilityTracker(
            requiredSteadyFrames = 3,
            minIouThreshold = 0.88f,
            maxCornerDrift = 0.042f,
            autoCaptureCooldownMs = 2400L
        )
    }
    val autoShutterRef = remember { AtomicBoolean(initialAutoShutter) }
    val pageTurnModeRef = remember { AtomicBoolean(false) }
    val pageTurnMachine = remember { DocScannerUltimateEngine.PageTurnAutoShutterMachine() }
    val captureInFlight = remember { AtomicBoolean(false) }
    val lastAnalyzeMs = remember { AtomicLong(0L) }
    val fallbackTriggered = remember { AtomicBoolean(false) }

    SideEffect {
        autoShutterRef.set(autoShutterEnabled)
        pageTurnModeRef.set(pageTurnModeEnabled)
    }

    LaunchedEffect(showShutterFlash) {
        if (showShutterFlash) {
            delay(140L)
            showShutterFlash = false
        }
    }

    fun triggerSystemFallbackOnce(reason: String) {
        if (fallbackTriggered.compareAndSet(false, true)) {
            bindError = reason
            latestOnFallback()
        }
    }

    fun performCapture(detectedQuad: ScanQuad?) {
        val capture = boundImageCapture ?: return
        if (!captureInFlight.compareAndSet(false, true)) return
        val nowMs = SystemClock.elapsedRealtime()
        tracker.markAutoCaptured(nowMs)
        pageTurnMachine.markManualOrAutoCaptured(nowMs)
        isCapturing = true
        cooldownNotice = true

        val outFile = File(appContext.cacheDir, "live_scan_${System.currentTimeMillis()}.jpg")
        val outputOptions = ImageCapture.OutputFileOptions.Builder(outFile).build()
        capture.takePicture(
            outputOptions,
            mainExecutor,
            object : ImageCapture.OnImageSavedCallback {
                override fun onImageSaved(outputFileResults: ImageCapture.OutputFileResults) {
                    isCapturing = false
                    showShutterFlash = true
                    sessionCapturedCount += 1
                    captureInFlight.set(false)
                    latestOnPhotoCaptured(outFile, detectedQuad)
                }

                override fun onError(exception: ImageCaptureException) {
                    runCatching { outFile.delete() }
                    isCapturing = false
                    captureInFlight.set(false)
                    bindError = "拍摄未成功，请重试或切换系统相机"
                }
            }
        )
    }

    val previewView = remember(context) {
        PreviewView(context).apply {
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
            scaleType = PreviewView.ScaleType.FILL_CENTER
        }
    }

    DisposableEffect(lifecycleOwner, previewView) {
        val owner = lifecycleOwner
        if (owner == null) {
            triggerSystemFallbackOnce("未能绑定相机界面，已自动切换至系统相机")
            return@DisposableEffect onDispose { }
        }

        val analysisExecutor = Executors.newSingleThreadExecutor()
        var cameraProvider: ProcessCameraProvider? = null
        var disposed = false

        val providerFuture = ProcessCameraProvider.getInstance(appContext)
        providerFuture.addListener(
            {
                if (disposed) return@addListener
                runCatching {
                    val provider = providerFuture.get()
                    cameraProvider = provider

                    val selector = when {
                        provider.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA) -> CameraSelector.DEFAULT_BACK_CAMERA
                        provider.hasCamera(CameraSelector.DEFAULT_FRONT_CAMERA) -> CameraSelector.DEFAULT_FRONT_CAMERA
                        else -> error("设备未检测到可用摄像头")
                    }

                    val preview = Preview.Builder().build().also {
                        it.setSurfaceProvider(previewView.surfaceProvider)
                    }

                    val imageCapture = ImageCapture.Builder()
                        .setCaptureMode(ImageCapture.CAPTURE_MODE_MINIMIZE_LATENCY)
                        .build()

                    val resolutionSelector = ResolutionSelector.Builder()
                        .setResolutionStrategy(
                            ResolutionStrategy(
                                Size(640, 480),
                                ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER
                            )
                        )
                        .build()

                    val imageAnalysis = ImageAnalysis.Builder()
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .setResolutionSelector(resolutionSelector)
                        .build()

                    imageAnalysis.setAnalyzer(analysisExecutor) { proxy ->
                        try {
                            val nowMs = SystemClock.elapsedRealtime()
                            val prevMs = lastAnalyzeMs.get()
                            if (nowMs - prevMs < 130L) return@setAnalyzer
                            lastAnalyzeMs.set(nowMs)

                            val downsampled = downsampleImageProxyToUprightRgba(proxy, maxSide = 160)
                                ?: return@setAnalyzer
                            val (rgba, fw, fh) = downsampled
                            val detected = DocScannerAlgorithms.detectDocumentQuadRgba(rgba, fw, fh)
                            val validDoc = isMeaningfulDetectedQuad(detected)
                            val state = tracker.update(detected, isValidDocument = validDoc, nowMs = nowMs)
                            val inCooldown = tracker.isInCooldown(nowMs)
                            val turnState = pageTurnMachine.evaluate(rgba, fw, fh, nowMs)

                            val shouldFirePageTurn = pageTurnModeRef.get() &&
                                turnState.shouldFireShutter &&
                                !captureInFlight.get()
                            val shouldFireAuto = !pageTurnModeRef.get() &&
                                autoShutterRef.get() &&
                                state.shouldAutoCapture &&
                                !inCooldown &&
                                !captureInFlight.get()

                            mainExecutor.execute {
                                if (disposed) return@execute
                                analyzedFrameW = fw
                                analyzedFrameH = fh
                                liveState = state
                                pageTurnEval = turnState
                                cooldownNotice = inCooldown
                                if (shouldFirePageTurn) {
                                    performCapture(if (validDoc) state.lockedQuad else null)
                                } else if (shouldFireAuto) {
                                    performCapture(state.lockedQuad)
                                }
                            }
                        } catch (_: Throwable) {
                            // Keep live viewfinder running smoothly if a single frame fails
                        } finally {
                            proxy.close()
                        }
                    }

                    provider.unbindAll()
                    val camera = provider.bindToLifecycle(
                        owner,
                        selector,
                        preview,
                        imageAnalysis,
                        imageCapture
                    )
                    boundCamera = camera
                    boundImageCapture = imageCapture
                    hasFlashUnit = camera.cameraInfo.hasFlashUnit()
                    cameraReady = true
                    bindError = ""
                }.onFailure { err ->
                    if (!disposed) {
                        triggerSystemFallbackOnce(err.message ?: "实时相机启动失败，已切换系统相机")
                    }
                }
            },
            mainExecutor
        )

        onDispose {
            disposed = true
            runCatching { boundCamera?.cameraControl?.enableTorch(false) }
            runCatching { cameraProvider?.unbindAll() }
            runCatching { analysisExecutor.shutdown() }
            boundCamera = null
            boundImageCapture = null
        }
    }

    // Smooth animated quad corners for fluid live tracking
    val activeQuad = liveState?.takeIf { it.isDocumentDetected }?.lockedQuad ?: ScanQuad.FULL
    val tlX by animateFloatAsState(activeQuad.tl.x, tween(110), label = "tlX")
    val tlY by animateFloatAsState(activeQuad.tl.y, tween(110), label = "tlY")
    val trX by animateFloatAsState(activeQuad.tr.x, tween(110), label = "trX")
    val trY by animateFloatAsState(activeQuad.tr.y, tween(110), label = "trY")
    val brX by animateFloatAsState(activeQuad.br.x, tween(110), label = "brX")
    val brY by animateFloatAsState(activeQuad.br.y, tween(110), label = "brY")
    val blX by animateFloatAsState(activeQuad.bl.x, tween(110), label = "blX")
    val blY by animateFloatAsState(activeQuad.bl.y, tween(110), label = "blY")

    val isDetected = liveState?.isDocumentDetected == true
    val steadyCount = liveState?.steadyFrameCount ?: 0
    val requiredFrames = (liveState?.requiredSteadyFrames ?: 3).coerceAtLeast(1)
    val isLocked = isDetected && (liveState?.shouldAutoCapture == true || steadyCount >= requiredFrames)
    val steadyProgress by animateFloatAsState(
        targetValue = if (isDetected && !cooldownNotice) {
            (steadyCount.toFloat() / requiredFrames.toFloat()).coerceIn(0f, 1f)
        } else {
            0f
        },
        animationSpec = tween(140),
        label = "steadyProgress"
    )
    val overlayAccent by animateColorAsState(
        targetValue = when {
            isCapturing || isLocked -> Color(0xFF10B981) // Emerald green lock
            isDetected -> Color(0xFF06B6D4) // Cyan live edge tracking
            else -> Color(0x99E2E8F0)
        },
        animationSpec = tween(180),
        label = "overlayAccent"
    )

    val totalCount = existingPageCount + sessionCapturedCount

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(
            usePlatformDefaultWidth = false,
            dismissOnBackPress = true,
            dismissOnClickOutside = false
        )
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black)
        ) {
            // Live Camera Viewfinder
            AndroidView(
                factory = { previewView },
                modifier = Modifier.fillMaxSize()
            )

            // Live Animated Quad Overlay Canvas
            Canvas(modifier = Modifier.fillMaxSize()) {
                if (isDetected) {
                    val pTl = mapUprightNormToFillCenter(NormPoint(tlX, tlY), analyzedFrameW, analyzedFrameH, size.width, size.height)
                    val pTr = mapUprightNormToFillCenter(NormPoint(trX, trY), analyzedFrameW, analyzedFrameH, size.width, size.height)
                    val pBr = mapUprightNormToFillCenter(NormPoint(brX, brY), analyzedFrameW, analyzedFrameH, size.width, size.height)
                    val pBl = mapUprightNormToFillCenter(NormPoint(blX, blY), analyzedFrameW, analyzedFrameH, size.width, size.height)

                    val poly = Path().apply {
                        moveTo(pTl.x, pTl.y)
                        lineTo(pTr.x, pTr.y)
                        lineTo(pBr.x, pBr.y)
                        lineTo(pBl.x, pBl.y)
                        close()
                    }
                    drawPath(poly, color = overlayAccent.copy(alpha = if (isLocked) 0.22f else 0.13f))
                    drawPath(
                        path = poly,
                        color = overlayAccent,
                        style = Stroke(width = 3.2.dp.toPx(), cap = StrokeCap.Round)
                    )
                    listOf(pTl, pTr, pBr, pBl).forEach { corner ->
                        drawCircle(color = Color.White, radius = 7.dp.toPx(), center = corner)
                        drawCircle(color = overlayAccent, radius = 4.8.dp.toPx(), center = corner)
                    }
                } else if (cameraReady) {
                    // Subtle framing guide when searching for document edges
                    val insetX = size.width * 0.10f
                    val insetY = size.height * 0.18f
                    val guidePath = Path().apply {
                        moveTo(insetX, insetY)
                        lineTo(size.width - insetX, insetY)
                        lineTo(size.width - insetX, size.height - insetY)
                        lineTo(insetX, size.height - insetY)
                        close()
                    }
                    drawPath(
                        path = guidePath,
                        color = Color.White.copy(alpha = 0.35f),
                        style = Stroke(
                            width = 1.6.dp.toPx(),
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(18f, 14f), 0f)
                        )
                    )
                }
            }

            // Brief Shutter Flash Feedback
            if (showShutterFlash) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.White.copy(alpha = 0.42f))
                )
            }

            // Top Control Overlay Bar
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .align(Alignment.TopCenter)
                    .background(Color.Black.copy(alpha = 0.56f))
                    .padding(horizontal = 12.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                IconButton(
                    onClick = onDismiss,
                    modifier = Modifier
                        .size(36.dp)
                        .clip(CircleShape)
                        .background(Color.White.copy(alpha = 0.14f))
                ) {
                    Icon(Icons.Default.Close, contentDescription = "关闭扫描", tint = Color.White)
                }

                // Auto-Shutter Toggle Pill
                Surface(
                    shape = RoundedCornerShape(20.dp),
                    color = if (autoShutterEnabled && !pageTurnModeEnabled) Color(0xCC059669) else Color(0x99334155),
                    border = BorderStroke(1.dp, Color.White.copy(alpha = 0.25f)),
                    modifier = Modifier
                        .clip(RoundedCornerShape(20.dp))
                        .clickable {
                            autoShutterEnabled = !autoShutterEnabled
                            if (autoShutterEnabled) pageTurnModeEnabled = false
                            tracker.reset()
                            onAutoShutterChanged(autoShutterEnabled)
                        }
                ) {
                    Text(
                        text = if (autoShutterEnabled && !pageTurnModeEnabled) "自动稳拍 开" else "自动稳拍 关",
                        color = Color.White,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp)
                    )
                }

                // Hands-free Page-Turn Stillness Auto-Shutter Pill
                Surface(
                    shape = RoundedCornerShape(20.dp),
                    color = if (pageTurnModeEnabled) Color(0xCC2563EB) else Color(0x99334155),
                    border = BorderStroke(1.dp, Color.White.copy(alpha = 0.25f)),
                    modifier = Modifier
                        .clip(RoundedCornerShape(20.dp))
                        .clickable {
                            pageTurnModeEnabled = !pageTurnModeEnabled
                            pageTurnMachine.reset(requirePageTurnFirst = sessionCapturedCount > 0)
                        }
                ) {
                    Text(
                        text = if (pageTurnModeEnabled) "翻页连拍 开" else "翻页连拍",
                        color = Color.White,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp)
                    )
                }

                Spacer(Modifier.weight(1f))

                // Torch Toggle
                if (hasFlashUnit) {
                    IconButton(
                        onClick = {
                            val next = !torchEnabled
                            torchEnabled = next
                            runCatching { boundCamera?.cameraControl?.enableTorch(next) }
                        },
                        modifier = Modifier
                            .size(36.dp)
                            .clip(CircleShape)
                            .background(if (torchEnabled) Color(0xCCF59E0B) else Color.White.copy(alpha = 0.14f))
                    ) {
                        Icon(
                            imageVector = if (torchEnabled) Icons.Default.FlashOn else Icons.Default.FlashOff,
                            contentDescription = "补光灯",
                            tint = Color.White,
                            modifier = Modifier.size(19.dp)
                        )
                    }
                }

                // Seamless Fallback to System Camera
                Surface(
                    shape = RoundedCornerShape(18.dp),
                    color = Color.White.copy(alpha = 0.16f),
                    border = BorderStroke(1.dp, Color.White.copy(alpha = 0.25f)),
                    modifier = Modifier
                        .clip(RoundedCornerShape(18.dp))
                        .clickable { onFallbackToSystemCamera() }
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Icon(
                            Icons.Default.CameraAlt,
                            contentDescription = null,
                            tint = Color.White,
                            modifier = Modifier.size(14.dp)
                        )
                        Text("系统相机", color = Color.White, fontSize = 11.5.sp)
                    }
                }
            }

            // Bottom Status Indicator & Capture Controls
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .align(Alignment.BottomCenter)
                    .background(Color.Black.copy(alpha = 0.68f))
                    .padding(horizontal = 16.dp, vertical = 14.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                // Live Edge Status Pill + Steady-Frame Progress Bar
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    color = Color(0xCC0F172A),
                    border = BorderStroke(1.dp, overlayAccent.copy(alpha = 0.65f)),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        val statusText = when {
                            bindError.isNotBlank() -> bindError
                            !cameraReady -> "正在初始化高清实时取景..."
                            isCapturing -> "正在高清拍摄并自动切边..."
                            pageTurnModeEnabled -> {
                                val pt = pageTurnEval
                                when (pt?.phase) {
                                    PageTurnPhase.TURNING_PAGE -> "检测到翻页动作，铺平书页静止后将自动连拍..."
                                    PageTurnPhase.COOLDOWN_WAIT_TURN -> "已拍 $sessionCapturedCount 页 · 请翻至下一页（免手触自动连拍）"
                                    PageTurnPhase.SETTLING_STILLNESS -> "翻页完成 · 静止对焦中 (清晰度 ${pt.laplacianSharpness.roundToInt()})"
                                    PageTurnPhase.TRIGGER_SHUTTER -> "清晰度达标 · 正在自动快门..."
                                    else -> "免手触翻页连拍已开启 · 每次翻页静止即自动拍摄"
                                }
                            }
                            cooldownNotice && sessionCapturedCount > 0 ->
                                "已连续拍摄 $sessionCapturedCount 页，请翻至下一页或点击完成"
                            isLocked && autoShutterEnabled ->
                                "文档四角已锁定，即将自动拍摄 ($steadyCount/$requiredFrames)"
                            isDetected && autoShutterEnabled ->
                                "已识别文档边缘 · 请保持稳定 ($steadyCount/$requiredFrames)"
                            isDetected ->
                                "已锁定文档边界 · 点击下方快门即可拍摄"
                            else -> "请将纸质文档、合同或发票完整置于取景框内"
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(8.dp)
                                    .clip(CircleShape)
                                    .background(overlayAccent)
                            )
                            Text(
                                text = statusText,
                                color = Color.White,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                                modifier = Modifier.weight(1f)
                            )
                            if (totalCount > 0) {
                                Surface(
                                    shape = RoundedCornerShape(10.dp),
                                    color = Color(0xFF2563EB)
                                ) {
                                    Text(
                                        text = "共 $totalCount 页",
                                        color = Color.White,
                                        fontSize = 11.sp,
                                        fontWeight = FontWeight.Bold,
                                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp)
                                    )
                                }
                            }
                        }

                        if (pageTurnModeEnabled && cameraReady) {
                            val ptProg = ((pageTurnEval?.stillnessElapsedMs ?: 0L).toFloat() / 600f).coerceIn(0f, 1f)
                            LinearProgressIndicator(
                                progress = { ptProg },
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(4.dp)
                                    .clip(RoundedCornerShape(2.dp)),
                                color = Color(0xFF38BDF8),
                                trackColor = Color.White.copy(alpha = 0.18f)
                            )
                        } else if (autoShutterEnabled && cameraReady && !cooldownNotice) {
                            LinearProgressIndicator(
                                progress = { steadyProgress },
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(4.dp)
                                    .clip(RoundedCornerShape(2.dp)),
                                color = overlayAccent,
                                trackColor = Color.White.copy(alpha = 0.18f)
                            )
                        }
                    }
                }

                // Shutter Control Row
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    // Left: Continuous Multi-Page Badge
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = Color.White.copy(alpha = 0.12f),
                        border = BorderStroke(1.dp, Color.White.copy(alpha = 0.2f)),
                        modifier = Modifier.width(96.dp)
                    ) {
                        Column(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                            horizontalAlignment = Alignment.CenterHorizontally
                        ) {
                            Text(
                                text = "$sessionCapturedCount",
                                color = if (sessionCapturedCount > 0) Color(0xFF34D399) else Color.White,
                                fontSize = 17.sp,
                                fontWeight = FontWeight.Bold
                            )
                            Text(
                                text = "本次连拍页",
                                color = Color.White.copy(alpha = 0.78f),
                                fontSize = 10.5.sp,
                                textAlign = TextAlign.Center
                            )
                        }
                    }

                    // Center: Manual Shutter Button
                    Box(
                        modifier = Modifier
                            .size(72.dp)
                            .clip(CircleShape)
                            .border(3.5.dp, Color.White, CircleShape)
                            .padding(5.dp)
                            .clip(CircleShape)
                            .background(if (isCapturing) Color(0xFF10B981) else Color.White)
                            .clickable(enabled = cameraReady && !isCapturing) {
                                val quadForCapture = liveState?.takeIf { it.isDocumentDetected }?.lockedQuad
                                performCapture(quadForCapture)
                            },
                        contentAlignment = Alignment.Center
                    ) {
                        if (isCapturing) {
                            CircularProgressIndicator(
                                modifier = Modifier.size(26.dp),
                                strokeWidth = 2.6.dp,
                                color = Color.White
                            )
                        }
                    }

                    // Right: Done / Finish Multi-Page Capture Button
                    if (sessionCapturedCount > 0) {
                        Button(
                            onClick = onDismiss,
                            shape = RoundedCornerShape(12.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF10B981)),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 10.dp),
                            modifier = Modifier.width(96.dp)
                        ) {
                            Icon(Icons.Default.Check, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("完成($sessionCapturedCount)", fontSize = 12.sp, fontWeight = FontWeight.Bold)
                        }
                    } else {
                        OutlinedButton(
                            onClick = onDismiss,
                            shape = RoundedCornerShape(12.dp),
                            border = BorderStroke(1.dp, Color.White.copy(alpha = 0.35f)),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 10.dp),
                            modifier = Modifier.width(96.dp)
                        ) {
                            Text("取消", color = Color.White, fontSize = 12.sp)
                        }
                    }
                }
            }
        }
    }
}
