package cn.fwpt.pinshot.mobile.ui

import android.graphics.Bitmap
import android.net.Uri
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
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import cn.fwpt.pinshot.mobile.core.CloudVaultV17Client
import cn.fwpt.pinshot.mobile.core.DocUltimateV18Engine
import cn.fwpt.pinshot.mobile.core.HdrTransferMode
import cn.fwpt.pinshot.mobile.core.KaraokeWordSweepEngine
import cn.fwpt.pinshot.mobile.core.LongImageAspectPreset
import cn.fwpt.pinshot.mobile.core.ProofreadSyncLine
import cn.fwpt.pinshot.mobile.core.PsdBlendModeV17
import cn.fwpt.pinshot.mobile.core.ToneMapCurvePreset
import cn.fwpt.pinshot.mobile.core.VaultCollectionPublicView
import cn.fwpt.pinshot.mobile.core.VaultCollectionShareInfo
import cn.fwpt.pinshot.mobile.core.VocalIsolationMode
import kotlinx.coroutines.launch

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

                Text("多帧 / 图标与无损方向·拍摄时间编辑（JPEG / WebP / PNG / TIFF / HEIC / AVIF）", fontSize = 11.5.sp, color = Color(0xFFCBD5E1))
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
                    Text("解析 32 位 HDR PSD/PSB · OpenEXR(PXR24/B44/DWAA) · CR3", fontSize = 11.5.sp)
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
    onApply: (VocalIsolationMode, Long, HdrTransferMode, ToneMapCurvePreset, String, String) -> Unit,
    onDismiss: () -> Unit
) {
    var vocalMode by remember { mutableStateOf(initialVocalMode) }
    var lyricsOffsetMs by remember { mutableLongStateOf(initialLyricsOffsetMs) }
    var hdrMode by remember { mutableStateOf(initialHdrMode) }
    var toneCurve by remember { mutableStateOf(initialToneCurve) }
    var tagTitle by remember { mutableStateOf("") }
    var tagLyrics by remember { mutableStateOf("") }
    var pgCountHint by remember { mutableIntStateOf(0) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("人声分离 · 逐字卡拉OK · 音频标签 · HDR 影院", fontWeight = FontWeight.Bold, fontSize = 15.5.sp) },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 440.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Text("实时人声分离 / 伴奏模式", fontSize = 12.sp, color = Color(0xFF94A3B8))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    VocalIsolationMode.entries.forEach { m ->
                        FilterChip(selected = vocalMode == m, onClick = { vocalMode = m }, label = { Text(m.label, fontSize = 11.sp) })
                    }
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

                Text("全格式音频标签与内嵌 LRC 歌词（MP3 / FLAC / M4A / OGG / OPUS / WAV / APE / WV · 支持 8/16/24/32位浮点 WAV 与压缩音频人声分离）", fontSize = 11.5.sp, color = Color(0xFF94A3B8))
                OutlinedTextField(
                    value = tagTitle,
                    onValueChange = { tagTitle = it },
                    label = { Text("曲目标题（留空保持原标签）", fontSize = 12.sp) },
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
                if (pgCountHint > 0) {
                    Text("已就绪 $pgCountHint 帧图形字幕", fontSize = 11.sp, color = Color(0xFF34D399))
                }
            }
        },
        confirmButton = {
            Button(onClick = {
                pgCountHint++
                onApply(vocalMode, lyricsOffsetMs, hdrMode, toneCurve, tagTitle, tagLyrics)
            }) { Text("应用设置") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("取消") } }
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
