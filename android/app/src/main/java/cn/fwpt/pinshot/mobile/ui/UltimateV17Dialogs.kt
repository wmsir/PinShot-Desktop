package cn.fwpt.pinshot.mobile.ui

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
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import cn.fwpt.pinshot.mobile.core.AndroidDocHubBridge
import cn.fwpt.pinshot.mobile.core.AndroidPhotoViewerBridge
import cn.fwpt.pinshot.mobile.core.AudioMetadataTags
import cn.fwpt.pinshot.mobile.core.CloudVaultV17Client
import cn.fwpt.pinshot.mobile.core.ConvertedFileRecord
import cn.fwpt.pinshot.mobile.core.DocUltimateV18Engine
import cn.fwpt.pinshot.mobile.core.HdrTransferMode
import cn.fwpt.pinshot.mobile.core.KaraokeWordSweepEngine
import cn.fwpt.pinshot.mobile.core.LongImageAspectPreset
import cn.fwpt.pinshot.mobile.core.ProofreadSyncLine
import cn.fwpt.pinshot.mobile.core.PsdBlendModeV17
import cn.fwpt.pinshot.mobile.core.SealSignatureAlgorithm
import cn.fwpt.pinshot.mobile.core.SealVerifyV18Result
import cn.fwpt.pinshot.mobile.core.ToneMapCurvePreset
import cn.fwpt.pinshot.mobile.core.VaultCollectionPublicView
import cn.fwpt.pinshot.mobile.core.VaultCollectionShareInfo
import cn.fwpt.pinshot.mobile.core.VocalIsolationMode
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

enum class SharedQuickRouteAction(val title: String, val subtitle: String) {
    OCR_EXTRACT("识字提取", "端侧离线文字识别、表格提取与脱敏"),
    CONVERT_OFFICE("转 Word·Excel·PDF", "还原排版、三线表与页眉页脚"),
    VIEW_OR_UNPACK("看图 / 压缩包解压", "极速看图、7Z / RAR / 加密 ZIP 免解压浏览"),
    SAVE_CLOUD_VAULT("存入个人云空间", "4 MB 分片断点续传 + SHA-256 秒传"),
    FLOATING_PIN("跨应用悬浮贴图", "置顶贴图、边缘磁吸隐藏与动图播放")
}

@Composable
fun IncomingSharedQuickRouteDialog(
    uris: List<Uri>,
    mimeType: String,
    onSelectAction: (SharedQuickRouteAction) -> Unit,
    onDismiss: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(
                text = "收到 ${uris.size} 份系统分享内容",
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp
            )
        },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Text(
                    text = "类型：${mimeType.ifBlank { "文件 / 图片" }}，请选择快捷处理流向：",
                    fontSize = 12.sp,
                    color = Color(0xFF94A3B8)
                )
                SharedQuickRouteAction.entries.forEach { action ->
                    Surface(
                        onClick = { onSelectAction(action) },
                        shape = RoundedCornerShape(10.dp),
                        color = Color(0xFF1B2436),
                        border = BorderStroke(1.dp, Color(0xFF33435E)),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Column(modifier = Modifier.padding(horizontal = 12.dp, vertical = 9.dp)) {
                            Text(action.title, color = Color(0xFFF1F5F9), fontWeight = FontWeight.SemiBold, fontSize = 13.5.sp)
                            Text(action.subtitle, color = Color(0xFF94A3B8), fontSize = 11.5.sp)
                        }
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("稍后处理") }
        }
    )
}

@Composable
fun QuickCaptureTileHubDialog(
    onCaptureScreen: () -> Unit,
    onLaunchDocScan: () -> Unit,
    onClipboardOcr: () -> Unit,
    onDismiss: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("瞬贴快捕 · 快捷面板", fontWeight = FontWeight.Bold, fontSize = 16.sp) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("一键直达截屏标注、文档扫描或剪贴板图文识字：", fontSize = 12.sp, color = Color(0xFF94A3B8))
                Button(onClick = onCaptureScreen, modifier = Modifier.fillMaxWidth()) {
                    Text("立即截屏并标注")
                }
                OutlinedButton(onClick = onLaunchDocScan, modifier = Modifier.fillMaxWidth()) {
                    Text("打开文档扫描与转换中心")
                }
                OutlinedButton(onClick = onClipboardOcr, modifier = Modifier.fillMaxWidth()) {
                    Text("读取剪贴板并快速识字 / 贴图")
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("关闭") }
        }
    )
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PhotoUltimateV17ToolkitDialog(
    onOpenArchiveUnlock: (password: String) -> Unit,
    onExportApng: () -> Unit,
    onInspectCr3OrPsd: () -> Unit,
    onInspectDwgCad: () -> Unit,
    onOpenMultiFrameUnpack: () -> Unit = {},
    onExportMultiSizeIco: (sizes: List<Int>) -> Unit = {},
    onSliceCustomGrid: (rows: Int, cols: Int, cornerRadiusPx: Int) -> Unit = { _, _, _ -> },
    onSliceSmartLongImage: (LongImageAspectPreset) -> Unit = {},
    onLosslessRotate90: () -> Unit = {},
    onEditCaptureTimestamp: (String) -> Unit = {},
    onDismiss: () -> Unit
) {
    var password by remember { mutableStateOf("") }
    var selectedBlend by remember { mutableStateOf(PsdBlendModeV17.MULTIPLY) }
    var gridRows by remember { mutableIntStateOf(3) }
    var gridCols by remember { mutableIntStateOf(3) }
    var gridCornerRadius by remember { mutableIntStateOf(16) }
    var longAspect by remember { mutableStateOf(LongImageAspectPreset.PORTRAIT_3_4) }
    var captureTimeInput by remember { mutableStateOf("2026:01:01 12:00:00") }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("专业影像 · 归档 · 切图 · 元数据工具箱", fontWeight = FontWeight.Bold, fontSize = 15.5.sp) },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 460.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Text("支持 7Z(BZip2/PPMd/BCJ) · RAR · 加密 ZIP(Deflate64/BZip2/LZMA/Zstd) · EPUB · TAR/TAR.GZ 免解压看图：", fontSize = 11.5.sp, color = Color(0xFF94A3B8))
                OutlinedTextField(
                    value = password,
                    onValueChange = { password = it },
                    label = { Text("压缩包解锁密码（无密码可留空）", fontSize = 12.sp) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                Button(onClick = { onOpenArchiveUnlock(password) }, modifier = Modifier.fillMaxWidth()) {
                    Text("打开 / 解锁扩展压缩包归档")
                }

                Text("多帧 / 图标拆解打包与无损方向·拍摄时间编辑（TIFF / ICO·CUR / HEIC / AVIF / JPEG / WebP / PNG）", fontSize = 11.5.sp, color = Color(0xFFCBD5E1))
                OutlinedButton(onClick = onOpenMultiFrameUnpack, modifier = Modifier.fillMaxWidth()) {
                    Text("多页 TIFF · 多尺寸 ICO/CUR · 动态 HEIC/AVIF 拆帧导出", fontSize = 11.5.sp)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                    OutlinedButton(onClick = onExportApng, modifier = Modifier.weight(1f)) {
                        Text("合成透明 APNG", fontSize = 11.5.sp)
                    }
                    OutlinedButton(
                        onClick = { onExportMultiSizeIco(listOf(16, 32, 48, 64, 128, 256)) },
                        modifier = Modifier.weight(1f)
                    ) {
                        Text("生成多尺寸 ICO", fontSize = 11.5.sp)
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                    OutlinedButton(onClick = onLosslessRotate90, modifier = Modifier.weight(1f)) {
                        Text("无损顺时针 90°", fontSize = 11.5.sp)
                    }
                    OutlinedButton(onClick = { onEditCaptureTimestamp(captureTimeInput) }, modifier = Modifier.weight(1f)) {
                        Text("写入拍摄时间", fontSize = 11.5.sp)
                    }
                }
                OutlinedTextField(
                    value = captureTimeInput,
                    onValueChange = { captureTimeInput = it },
                    label = { Text("EXIF 拍摄时间 (YYYY:MM:DD HH:MM:SS)", fontSize = 11.5.sp) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )

                Text("自定义 N×M 切图（${gridRows}×${gridCols} · 圆角 ${gridCornerRadius}px）与长图防文字截断分页", fontSize = 11.5.sp, color = Color(0xFFCBD5E1))
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    OutlinedButton(onClick = { gridRows = (gridRows % 12) + 1 }) { Text("行:$gridRows", fontSize = 11.sp) }
                    OutlinedButton(onClick = { gridCols = (gridCols % 12) + 1 }) { Text("列:$gridCols", fontSize = 11.sp) }
                    OutlinedButton(onClick = { gridCornerRadius = if (gridCornerRadius == 0) 20 else 0 }) { Text("圆角:${gridCornerRadius}", fontSize = 11.sp) }
                    Button(onClick = { onSliceCustomGrid(gridRows, gridCols, gridCornerRadius) }) { Text("切图", fontSize = 11.sp) }
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    LongImageAspectPreset.entries.forEach { preset ->
                        FilterChip(
                            selected = longAspect == preset,
                            onClick = { longAspect = preset },
                            label = { Text(preset.label, fontSize = 10.5.sp) }
                        )
                    }
                }
                OutlinedButton(onClick = { onSliceSmartLongImage(longAspect) }, modifier = Modifier.fillMaxWidth()) {
                    Text("智能避文字防截断长图分页切图（${longAspect.label}）", fontSize = 11.5.sp)
                }

                OutlinedButton(onClick = onInspectCr3OrPsd, modifier = Modifier.fillMaxWidth()) {
                    Text("解析 32 位高动态 PSD/PSB · EXR · CR3 原片", fontSize = 11.5.sp)
                }
                OutlinedButton(onClick = onInspectDwgCad, modifier = Modifier.fillMaxWidth()) {
                    Text("CAD 图层管理 · 多布局切换 · 矢量 SVG / PDF 导出", fontSize = 11.5.sp)
                }
                Text("PSD 混合模式预览：${selectedBlend.label}", fontSize = 11.5.sp, color = Color(0xFFCBD5E1))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    listOf(
                        PsdBlendModeV17.NORMAL,
                        PsdBlendModeV17.MULTIPLY,
                        PsdBlendModeV17.SCREEN,
                        PsdBlendModeV17.OVERLAY,
                        PsdBlendModeV17.SOFT_LIGHT,
                        PsdBlendModeV17.COLOR_DODGE,
                        PsdBlendModeV17.DIFFERENCE,
                        PsdBlendModeV17.LUMINOSITY
                    ).forEach { m ->
                        FilterChip(
                            selected = selectedBlend == m,
                            onClick = { selectedBlend = m },
                            label = { Text(m.label, fontSize = 11.sp) }
                        )
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text("关闭") } }
    )
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MediaKaraokeAndHdrV17Dialog(
    initialVocalMode: VocalIsolationMode,
    initialLyricsOffsetMs: Long,
    initialHdrMode: HdrTransferMode,
    initialToneCurve: ToneMapCurvePreset,
    activeAudioUri: Uri? = null,
    activeAudioName: String = "",
    onNotify: (String) -> Unit = {},
    onApply: (VocalIsolationMode, Long, HdrTransferMode, ToneMapCurvePreset, String, String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var vocalMode by remember { mutableStateOf(initialVocalMode) }
    var vocalStrength by remember { mutableFloatStateOf(0.92f) }
    var lyricsOffsetMs by remember { mutableLongStateOf(initialLyricsOffsetMs) }
    var hdrMode by remember { mutableStateOf(initialHdrMode) }
    var toneCurve by remember { mutableStateOf(initialToneCurve) }

    var targetAudioUri by remember(activeAudioUri) { mutableStateOf(activeAudioUri) }
    var targetAudioName by remember(activeAudioName) { mutableStateOf(activeAudioName) }
    var detectedFormat by remember { mutableStateOf("") }
    var tagTitle by remember { mutableStateOf("") }
    var tagArtist by remember { mutableStateOf("") }
    var tagAlbum by remember { mutableStateOf("") }
    var tagYear by remember { mutableStateOf("") }
    var tagLyrics by remember { mutableStateOf("") }
    var audioStatusMsg by remember { mutableStateOf("") }
    var processingAudio by remember { mutableStateOf(false) }

    val audioFilePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { picked ->
        if (picked != null) {
            val resolvedName = runCatching {
                appContext.contentResolver.query(picked, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst()) c.getString(0) else null
                }
            }.getOrNull()?.takeIf { it.isNotBlank() } ?: (picked.lastPathSegment?.substringAfterLast('/') ?: "track.wav")
            targetAudioUri = picked
            targetAudioName = resolvedName
        }
    }

    LaunchedEffect(targetAudioUri) {
        val u = targetAudioUri ?: return@LaunchedEffect
        if (u.scheme != "content" && u.scheme != "file") return@LaunchedEffect
        val loaded = withContext(Dispatchers.IO) {
            AndroidPhotoViewerBridge.readAudioTagsFromUriV18(appContext, u, targetAudioName)
        }
        loaded.onSuccess { tags ->
            detectedFormat = tags.format
            tagTitle = tags.title
            tagArtist = tags.artist
            tagAlbum = tags.album
            tagYear = tags.year
            tagLyrics = tags.lyrics
            audioStatusMsg = "已读取 ${tags.format} 标签：${targetAudioName.ifBlank { "当前曲目" }}"
        }
    }

    AlertDialog(
        onDismissRequest = { if (!processingAudio) onDismiss() },
        title = { Text("人声分离 · 逐字卡拉OK · 音频标签 · HDR 影院", fontWeight = FontWeight.Bold, fontSize = 15.5.sp) },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 460.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(9.dp)
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    OutlinedButton(
                        enabled = !processingAudio,
                        onClick = { audioFilePicker.launch(arrayOf("audio/*", "*/*")) },
                        modifier = Modifier.weight(1f)
                    ) {
                        Text(
                            text = if (targetAudioUri == null) "选择音频 (.wav/.mp3/.flac/.m4a/.ogg/.opus/.ape/.wv)" else "已选：${targetAudioName.ifBlank { "当前音频" }}",
                            fontSize = 11.sp,
                            maxLines = 1
                        )
                    }
                }
                if (audioStatusMsg.isNotBlank()) {
                    Text(audioStatusMsg, fontSize = 11.sp, color = Color(0xFF34D399))
                }

                Text("实时与离线人声分离 / 伴奏模式（支持 8/16/24/32位浮点 WAV 与全格式压缩音频）", fontSize = 11.5.sp, color = Color(0xFF94A3B8))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    VocalIsolationMode.entries.forEach { m ->
                        FilterChip(selected = vocalMode == m, onClick = { vocalMode = m }, label = { Text(m.label, fontSize = 11.sp) })
                    }
                }
                Text("分离强度：${(vocalStrength * 100).toInt()}%", fontSize = 11.sp, color = Color(0xFFCBD5E1))
                Slider(value = vocalStrength, onValueChange = { vocalStrength = it }, valueRange = 0.35f..1.0f)

                OutlinedButton(
                    enabled = !processingAudio && targetAudioUri != null,
                    onClick = {
                        val u = targetAudioUri ?: return@OutlinedButton
                        val effectiveMode = if (vocalMode == VocalIsolationMode.ORIGINAL) {
                            VocalIsolationMode.KARAOKE_ACCOMPANIMENT
                        } else vocalMode
                        processingAudio = true
                        scope.launch {
                            val res = withContext(Dispatchers.IO) {
                                AndroidPhotoViewerBridge.isolateAudioUriToWavDownloadsV18(
                                    context = appContext,
                                    uri = u,
                                    fileNameHint = targetAudioName.ifBlank { "track.wav" },
                                    mode = effectiveMode,
                                    strength = vocalStrength
                                )
                            }
                            processingAudio = false
                            res.onSuccess { (fname, detail) ->
                                val msg = "已导出${effectiveMode.label}音频：$fname · $detail"
                                audioStatusMsg = msg
                                onNotify(msg)
                            }.onFailure { err ->
                                val msg = "人声分离失败：${err.message}"
                                audioStatusMsg = msg
                                onNotify(msg)
                            }
                        }
                    },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(if (processingAudio) "正在离线分离音轨并编码 WAV…" else "离线提取伴奏 / 人声并导出 WAV 至下载目录", fontSize = 11.5.sp)
                }

                Text(
                    "逐字卡拉OK歌词微调：${KaraokeWordSweepEngine.formatOffsetBadge(lyricsOffsetMs)}",
                    fontSize = 12.sp,
                    color = Color(0xFFCBD5E1)
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    OutlinedButton(onClick = { lyricsOffsetMs = KaraokeWordSweepEngine.adjustLyricsOffsetMs(lyricsOffsetMs, -1) }) {
                        Text("-0.1s")
                    }
                    OutlinedButton(onClick = { lyricsOffsetMs = 0L }) { Text("归零") }
                    OutlinedButton(onClick = { lyricsOffsetMs = KaraokeWordSweepEngine.adjustLyricsOffsetMs(lyricsOffsetMs, 1) }) {
                        Text("+0.1s")
                    }
                }

                Text("HDR10 / HLG → SDR 影院色调映射", fontSize = 12.sp, color = Color(0xFF94A3B8))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    HdrTransferMode.entries.forEach { hm ->
                        FilterChip(selected = hdrMode == hm, onClick = { hdrMode = hm }, label = { Text(hm.label, fontSize = 11.sp) })
                    }
                    ToneMapCurvePreset.entries.forEach { tc ->
                        FilterChip(selected = toneCurve == tc, onClick = { toneCurve = tc }, label = { Text(tc.label, fontSize = 11.sp) })
                    }
                }

                Text("全格式音频标签与内嵌 LRC 歌词读写（MP3 / FLAC / M4A / OGG / OPUS / WAV / APE / WV）", fontSize = 11.5.sp, color = Color(0xFF94A3B8))
                OutlinedTextField(
                    value = tagTitle,
                    onValueChange = { tagTitle = it },
                    label = { Text("曲目标题", fontSize = 12.sp) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                    OutlinedTextField(
                        value = tagArtist,
                        onValueChange = { tagArtist = it },
                        label = { Text("歌手/艺术家", fontSize = 11.5.sp) },
                        singleLine = true,
                        modifier = Modifier.weight(1f)
                    )
                    OutlinedTextField(
                        value = tagAlbum,
                        onValueChange = { tagAlbum = it },
                        label = { Text("专辑", fontSize = 11.5.sp) },
                        singleLine = true,
                        modifier = Modifier.weight(1f)
                    )
                }
                OutlinedTextField(
                    value = tagYear,
                    onValueChange = { tagYear = it },
                    label = { Text("发行年份", fontSize = 11.5.sp) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedTextField(
                    value = tagLyrics,
                    onValueChange = { tagLyrics = it },
                    label = { Text("内嵌同步 LRC 歌词", fontSize = 12.sp) },
                    maxLines = 3,
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedButton(
                    enabled = !processingAudio && targetAudioUri != null,
                    onClick = {
                        val u = targetAudioUri ?: return@OutlinedButton
                        processingAudio = true
                        scope.launch {
                            val fmt = detectedFormat.ifBlank {
                                targetAudioName.substringAfterLast('.', "MP3").uppercase()
                            }
                            val res = withContext(Dispatchers.IO) {
                                AndroidPhotoViewerBridge.writeAudioTagsToDownloadsV18(
                                    context = appContext,
                                    uri = u,
                                    fileNameHint = targetAudioName.ifBlank { "track.${fmt.lowercase()}" },
                                    tags = AudioMetadataTags(
                                        format = fmt,
                                        title = tagTitle.trim(),
                                        artist = tagArtist.trim(),
                                        album = tagAlbum.trim(),
                                        year = tagYear.trim(),
                                        lyrics = tagLyrics.trim()
                                    )
                                )
                            }
                            processingAudio = false
                            res.onSuccess { savedName ->
                                val msg = "已写入音频标签与内嵌 LRC 歌词：$savedName"
                                audioStatusMsg = msg
                                onNotify(msg)
                            }.onFailure { err ->
                                val msg = "写入音频标签失败：${err.message}"
                                audioStatusMsg = msg
                                onNotify(msg)
                            }
                        }
                    },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("写入标签与内嵌 LRC 歌词并保存至下载目录", fontSize = 11.5.sp)
                }
            }
        },
        confirmButton = {
            Button(
                enabled = !processingAudio,
                onClick = {
                    onApply(vocalMode, lyricsOffsetMs, hdrMode, toneCurve, tagTitle, tagLyrics)
                }
            ) { Text("应用设置") }
        },
        dismissButton = { TextButton(onClick = onDismiss, enabled = !processingAudio) { Text("取消") } }
    )
}

/**
 * PDF Digital Seal Sign / Verify & Legacy .p12 PBES1 Unlock Dialog (#14):
 * Supports `RSA-SHA256`, `ECDSA P-256`, `ECDSA P-384`, `国密 SM2+SM3`, plus `.p12` / `.pfx` password unlock.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PdfDigitalSealV18Dialog(
    onSaveSignedPdf: suspend (ByteArray, String, String) -> Result<ConvertedFileRecord>,
    onShareFile: (File, String) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val appContext = remember(context) { context.applicationContext }
    val scope = rememberCoroutineScope()

    var pdfUri by remember { mutableStateOf<Uri?>(null) }
    var pdfTitle by remember { mutableStateOf("") }
    var pdfBytes by remember { mutableStateOf<ByteArray?>(null) }
    var verifyResult by remember { mutableStateOf<SealVerifyV18Result?>(null) }

    var algorithm by remember { mutableStateOf(SealSignatureAlgorithm.SM2_SM3) }
    var signerName by remember { mutableStateOf("瞬贴数字签章核验") }

    var p12Name by remember { mutableStateOf("") }
    var p12Bytes by remember { mutableStateOf<ByteArray?>(null) }
    var p12Password by remember { mutableStateOf("") }
    var p12UnlockInfo by remember { mutableStateOf("") }
    var running by remember { mutableStateOf(false) }

    val pdfPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { u ->
        if (u != null) {
            pdfUri = u
            val display = runCatching {
                appContext.contentResolver.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst()) c.getString(0) else null
                }
            }.getOrNull()?.substringBeforeLast('.') ?: "签署文档"
            pdfTitle = display
            scope.launch {
                val loaded = withContext(Dispatchers.IO) {
                    appContext.contentResolver.openInputStream(u)?.use { it.readBytes() }
                }
                pdfBytes = loaded
                verifyResult = loaded?.let { AndroidDocHubBridge.verifyPdfSealV18(it) }
            }
        }
    }

    val p12Picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { u ->
        if (u != null) {
            val display = runCatching {
                appContext.contentResolver.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst()) c.getString(0) else null
                }
            }.getOrNull() ?: "certificate.p12"
            p12Name = display
            p12UnlockInfo = ""
            scope.launch {
                p12Bytes = withContext(Dispatchers.IO) {
                    appContext.contentResolver.openInputStream(u)?.use { it.readBytes() }
                }
            }
        }
    }

    AlertDialog(
        onDismissRequest = { if (!running) onDismiss() },
        title = { Text("PDF 数字签章 · 国密 SM2+SM3 · 证书验签", fontWeight = FontWeight.Bold, fontSize = 15.5.sp) },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 460.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(9.dp)
            ) {
                OutlinedButton(
                    enabled = !running,
                    onClick = { pdfPicker.launch(arrayOf("application/pdf")) },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(if (pdfUri == null) "选择待签章或待验签的 PDF 文档" else "已选：$pdfTitle.pdf")
                }

                verifyResult?.let { vr ->
                    Surface(
                        shape = RoundedCornerShape(8.dp),
                        color = if (vr.valid) Color(0x2210B981) else Color(0xFF1B2436),
                        border = BorderStroke(1.dp, if (vr.valid) Color(0xFF34D399) else Color(0xFF33435E)),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                            Text(vr.summary, fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold, color = if (vr.valid) Color(0xFF34D399) else Color(0xFFCBD5E1))
                            if (vr.digestHex.isNotEmpty()) {
                                Text("算法：${vr.algorithm.label} · 摘要：${vr.digestHex.take(24)}…", fontSize = 10.5.sp, color = Color(0xFF94A3B8))
                            }
                        }
                    }
                }

                Text("选择数字签章密码学算法", fontSize = 12.sp, color = Color(0xFFCBD5E1))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    SealSignatureAlgorithm.entries.forEach { alg ->
                        FilterChip(
                            selected = algorithm == alg,
                            onClick = { algorithm = alg },
                            label = { Text(alg.label, fontSize = 11.sp) }
                        )
                    }
                }

                OutlinedTextField(
                    value = signerName,
                    onValueChange = { signerName = it },
                    singleLine = true,
                    label = { Text("签署人 / 签章主体名称", fontSize = 12.sp) },
                    modifier = Modifier.fillMaxWidth()
                )

                Text("可选导入 .p12 / .pfx 数字证书（兼容传统 PBES1 3DES / RC2 加密证书）", fontSize = 11.5.sp, color = Color(0xFF94A3B8))
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                    OutlinedButton(
                        enabled = !running,
                        onClick = { p12Picker.launch(arrayOf("application/x-pkcs12", "*/*")) },
                        modifier = Modifier.weight(1f)
                    ) {
                        Text(if (p12Bytes == null) "导入 .p12 证书（可选）" else "证书：$p12Name", fontSize = 11.sp, maxLines = 1)
                    }
                    if (p12Bytes != null) {
                        TextButton(onClick = { p12Bytes = null; p12Name = ""; p12UnlockInfo = "" }) {
                            Text("清除", fontSize = 11.sp)
                        }
                    }
                }

                if (p12Bytes != null) {
                    OutlinedTextField(
                        value = p12Password,
                        onValueChange = { p12Password = it },
                        singleLine = true,
                        visualTransformation = PasswordVisualTransformation(),
                        label = { Text(".p12 证书解锁密码", fontSize = 12.sp) },
                        modifier = Modifier.fillMaxWidth()
                    )
                    OutlinedButton(
                        enabled = !running,
                        onClick = {
                            val rawP12 = p12Bytes ?: return@OutlinedButton
                            scope.launch {
                                val res = withContext(Dispatchers.Default) {
                                    AndroidDocHubBridge.unlockLegacyOrStandardPkcs12(rawP12, p12Password)
                                }
                                res.onSuccess { unlocked ->
                                    if (signerName.isBlank() || signerName == "瞬贴数字签章核验") {
                                        signerName = unlocked.aliasOrCommonName
                                    }
                                    val modeTag = if (unlocked.usedLegacyPbes1) "传统 PBES1 解锁成功" else "标准 PKCS#12 解锁成功"
                                    p12UnlockInfo = "$modeTag · 主体：${unlocked.aliasOrCommonName} (${unlocked.keyAlgorithm})"
                                    onNotify(p12UnlockInfo)
                                }.onFailure { err ->
                                    p12UnlockInfo = "证书解锁失败：${err.message}"
                                    onNotify(p12UnlockInfo)
                                }
                            }
                        },
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text("校验并解锁 .p12 证书", fontSize = 11.5.sp)
                    }
                    if (p12UnlockInfo.isNotBlank()) {
                        Text(p12UnlockInfo, fontSize = 11.sp, color = Color(0xFF60A5FA))
                    }
                }
            }
        },
        confirmButton = {
            Button(
                enabled = !running && pdfBytes != null,
                onClick = {
                    val raw = pdfBytes ?: return@Button
                    running = true
                    scope.launch {
                        val res = withContext(Dispatchers.Default) {
                            AndroidDocHubBridge.signPdfWithSealV18(
                                originalPdf = raw,
                                signerName = signerName,
                                algorithm = algorithm,
                                p12Bytes = p12Bytes,
                                p12Password = p12Password
                            )
                        }.mapCatching { (signedBytes, verify) ->
                            val saved = onSaveSignedPdf(
                                signedBytes,
                                "${pdfTitle}_已签章_${algorithm.name}.pdf",
                                "数字签章(${algorithm.label})"
                            ).getOrThrow()
                            saved to verify
                        }
                        running = false
                        res.onSuccess { (rec, verify) ->
                            verifyResult = verify
                            onNotify(verify.summary)
                            onShareFile(File(rec.filePath), "application/pdf")
                            onDismiss()
                        }.onFailure { err ->
                            onNotify("PDF 数字签章失败：${err.message}")
                        }
                    }
                }
            ) {
                Text(if (running) "正在签章并自检…" else "立即签章并导出")
            }
        },
        dismissButton = {
            Row {
                if (pdfBytes != null) {
                    TextButton(
                        enabled = !running,
                        onClick = {
                            val raw = pdfBytes ?: return@TextButton
                            val vr = AndroidDocHubBridge.verifyPdfSealV18(raw)
                            verifyResult = vr
                            onNotify(vr.summary)
                        }
                    ) { Text("仅验签") }
                }
                TextButton(onClick = onDismiss, enabled = !running) { Text("关闭") }
            }
        }
    )
}

@Composable
fun VaultFolderCollectionShareDialog(
    accessToken: String,
    defaultFolderPath: String,
    onCopyLink: (String) -> Unit,
    onDownloadedCollectionZip: (ByteArray, String) -> Unit,
    onNotify: (String) -> Unit,
    onDismiss: () -> Unit
) {
    val scope = rememberCoroutineScope()
    var folderPath by remember { mutableStateOf(defaultFolderPath.ifBlank { "/" }) }
    var shareTitle by remember { mutableStateOf("文档资料合集") }
    var sharePassword by remember { mutableStateOf("") }
    var expireHours by remember { mutableIntStateOf(72) }
    var createdShare by remember { mutableStateOf<VaultCollectionShareInfo?>(null) }

    var lookupShareId by remember { mutableStateOf("") }
    var unlockPwd by remember { mutableStateOf("") }
    var unlockToken by remember { mutableStateOf("") }
    var publicView by remember { mutableStateOf<VaultCollectionPublicView?>(null) }
    var busy by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        title = { Text("云空间文件夹合集分享与免下载预览", fontWeight = FontWeight.Bold, fontSize = 15.5.sp) },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 460.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Text("1. 创建文件夹 / 多文件合集分享链接（支持提取码、有效期与在线打包 ZIP）", fontSize = 11.5.sp, color = Color(0xFF94A3B8))
                OutlinedTextField(
                    value = folderPath,
                    onValueChange = { folderPath = it },
                    label = { Text("分享文件夹路径", fontSize = 12.sp) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedTextField(
                    value = shareTitle,
                    onValueChange = { shareTitle = it },
                    label = { Text("合集标题", fontSize = 12.sp) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedTextField(
                    value = sharePassword,
                    onValueChange = { sharePassword = it },
                    label = { Text("访问提取码（留空为公开分享）", fontSize = 12.sp) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf(24, 72, 168).forEach { h ->
                        FilterChip(
                            selected = expireHours == h,
                            onClick = { expireHours = h },
                            label = { Text("${h / 24}天", fontSize = 11.sp) }
                        )
                    }
                }
                Button(
                    enabled = !busy && accessToken.isNotBlank(),
                    onClick = {
                        scope.launch {
                            busy = true
                            val res = CloudVaultV17Client.createFolderCollectionShare(
                                accessToken = accessToken,
                                folderPath = folderPath,
                                title = shareTitle,
                                password = sharePassword,
                                expiresInHours = expireHours
                            )
                            busy = false
                            res.onSuccess { info ->
                                createdShare = info
                                lookupShareId = info.shareId
                                onCopyLink(info.shareUrl)
                                onNotify("合集分享链接已生成并复制（共 ${info.itemCount} 份文档）")
                            }.onFailure { err ->
                                onNotify("创建合集分享失败：${err.message}")
                            }
                        }
                    },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(if (accessToken.isBlank()) "请先登录通行证以创建合集分享" else "生成文件夹合集分享链接")
                }

                createdShare?.let { info ->
                    Surface(
                        shape = RoundedCornerShape(8.dp),
                        color = Color(0xFF1B2436),
                        border = BorderStroke(1.dp, Color(0xFF33435E)),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text("分享链接：${info.shareUrl}", fontSize = 11.sp, color = Color(0xFF60A5FA))
                            Text("包含 ${info.itemCount} 个文件 · ${if (info.hasPassword) "已设提取码" else "免密直开"}", fontSize = 11.sp, color = Color(0xFFCBD5E1))
                        }
                    }
                }

                Text("2. 打开 / 解锁他人合集分享并打包下载 ZIP", fontSize = 11.5.sp, color = Color(0xFF94A3B8))
                OutlinedTextField(
                    value = lookupShareId,
                    onValueChange = { lookupShareId = it },
                    label = { Text("合集分享 ID", fontSize = 12.sp) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedTextField(
                    value = unlockPwd,
                    onValueChange = { unlockPwd = it },
                    label = { Text("提取码（若有）", fontSize = 12.sp) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                    OutlinedButton(
                        enabled = !busy && lookupShareId.isNotBlank(),
                        onClick = {
                            scope.launch {
                                busy = true
                                var tok = unlockToken
                                if (unlockPwd.isNotBlank()) {
                                    CloudVaultV17Client.unlockFolderCollectionShare(lookupShareId, unlockPwd)
                                        .onSuccess { tok = it; unlockToken = it }
                                        .onFailure { onNotify("解锁失败：${it.message}") }
                                }
                                CloudVaultV17Client.getPublicCollectionShare(lookupShareId, tok)
                                    .onSuccess { view ->
                                        publicView = view
                                        onNotify("已载入合集「${view.title}」（${view.items.size} 个文件）")
                                    }
                                    .onFailure { onNotify("读取合集失败：${it.message}") }
                                busy = false
                            }
                        },
                        modifier = Modifier.weight(1f)
                    ) { Text("查看合集清单", fontSize = 11.5.sp) }
                    OutlinedButton(
                        enabled = !busy && lookupShareId.isNotBlank(),
                        onClick = {
                            scope.launch {
                                busy = true
                                val res = CloudVaultV17Client.downloadCollectionArchiveZip(lookupShareId, unlockToken)
                                busy = false
                                res.onSuccess { zipBytes ->
                                    onDownloadedCollectionZip(zipBytes, "collection_${lookupShareId.take(10)}.zip")
                                }.onFailure { onNotify("打包下载失败：${it.message}") }
                            }
                        },
                        modifier = Modifier.weight(1f)
                    ) { Text("打包下载 ZIP", fontSize = 11.5.sp) }
                }

                publicView?.let { pv ->
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text("合集「${pv.title}」文件列表（${pv.items.size}）：", fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold, color = Color(0xFFF1F5F9))
                        pv.items.take(12).forEach { it ->
                            Text("• ${it.name} (${it.sizeBytes / 1024} KB)", fontSize = 11.sp, color = Color(0xFFCBD5E1))
                        }
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss, enabled = !busy) { Text("关闭") } }
    )
}

/**
 * Side-by-Side Image <-> Text Click-Sync Proofreading Card (#16):
 * Tap any recognized bounding box on the source image to focus & highlight the matching text line;
 * tap any text line on the right to highlight & locate its box on the source image.
 */
@Composable
fun ImageTextSyncProofreadCard(
    sourceBitmap: Bitmap,
    syncLines: List<ProofreadSyncLine>,
    selectedLineIndex: Int,
    onSelectLineIndex: (Int) -> Unit,
    onUpdateLineText: (Int, String) -> Unit
) {
    if (syncLines.isEmpty()) return
    Surface(
        shape = RoundedCornerShape(12.dp),
        color = Color(0xFF141A26),
        border = BorderStroke(1.dp, Color(0xFF33435E)),
        modifier = Modifier.fillMaxWidth()
    ) {
        Column(modifier = Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                "图文双向点击定位校对（点图框定位文本 · 点文本高亮原图）",
                fontSize = 12.5.sp,
                fontWeight = FontWeight.Bold,
                color = Color(0xFF60A5FA)
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                // Left: Source image with interactive clickable bounding boxes
                val aspect = (sourceBitmap.width.toFloat() / sourceBitmap.height.coerceAtLeast(1).toFloat()).coerceIn(0.55f, 1.8f)
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .aspectRatio(aspect)
                        .clip(RoundedCornerShape(8.dp))
                        .background(Color(0xFF080C13))
                        .pointerInput(syncLines) {
                            detectTapGestures { pos ->
                                val xn = (pos.x / size.width.coerceAtLeast(1)).coerceIn(0f, 1f)
                                val yn = (pos.y / size.height.coerceAtLeast(1)).coerceIn(0f, 1f)
                                val hit = DocUltimateV18Engine.hitTestProofreadLine(syncLines, xn, yn)
                                if (hit >= 0) onSelectLineIndex(hit)
                            }
                        }
                ) {
                    Image(
                        bitmap = sourceBitmap.asImageBitmap(),
                        contentDescription = "校对原图",
                        contentScale = ContentScale.FillBounds,
                        modifier = Modifier.fillMaxSize()
                    )
                    Canvas(modifier = Modifier.fillMaxSize()) {
                        syncLines.forEachIndexed { idx, ln ->
                            val active = idx == selectedLineIndex
                            val left = ln.leftNorm * size.width
                            val top = ln.topNorm * size.height
                            val w = ((ln.rightNorm - ln.leftNorm) * size.width).coerceAtLeast(4f)
                            val h = ((ln.bottomNorm - ln.topNorm) * size.height).coerceAtLeast(4f)
                            if (active) {
                                drawRect(
                                    color = Color(0x443B82F6),
                                    topLeft = Offset(left, top),
                                    size = Size(w, h)
                                )
                            }
                            drawRect(
                                color = if (active) Color(0xFFFACC15) else Color(0x8838BDF8),
                                topLeft = Offset(left, top),
                                size = Size(w, h),
                                style = Stroke(width = if (active) 2.5.dp.toPx() else 1.dp.toPx())
                            )
                        }
                    }
                }

                // Right: Click-synced editable line list
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 140.dp, max = 260.dp)
                        .verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(5.dp)
                ) {
                    syncLines.forEachIndexed { idx, ln ->
                        val active = idx == selectedLineIndex
                        Surface(
                            shape = RoundedCornerShape(7.dp),
                            color = if (active) Color(0xFF1E3A5F) else Color(0xFF1B2436),
                            border = BorderStroke(1.dp, if (active) Color(0xFFFACC15) else Color(0xFF2B384F)),
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { onSelectLineIndex(idx) }
                        ) {
                            if (active) {
                                OutlinedTextField(
                                    value = ln.text,
                                    onValueChange = { onUpdateLineText(idx, it) },
                                    singleLine = false,
                                    modifier = Modifier.fillMaxWidth().padding(4.dp)
                                )
                            } else {
                                Text(
                                    text = "${idx + 1}. ${ln.text}",
                                    fontSize = 11.5.sp,
                                    color = Color(0xFFE2E8F0),
                                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 6.dp)
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}
