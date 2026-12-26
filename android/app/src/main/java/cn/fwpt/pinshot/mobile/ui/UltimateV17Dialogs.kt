package cn.fwpt.pinshot.mobile.ui

import android.net.Uri
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import cn.fwpt.pinshot.mobile.core.HdrTransferMode
import cn.fwpt.pinshot.mobile.core.KaraokeWordSweepEngine
import cn.fwpt.pinshot.mobile.core.PsdBlendModeV17
import cn.fwpt.pinshot.mobile.core.ToneMapCurvePreset
import cn.fwpt.pinshot.mobile.core.VocalIsolationMode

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
    onDismiss: () -> Unit
) {
    var password by remember { mutableStateOf("") }
    var selectedBlend by remember { mutableStateOf(PsdBlendModeV17.MULTIPLY) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("专业影像与归档增强工具箱", fontWeight = FontWeight.Bold, fontSize = 16.sp) },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 420.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Text("支持 7Z / RAR / CBR 与加密 ZIP（ZipCrypto / AES-256）免解压看图：", fontSize = 12.sp, color = Color(0xFF94A3B8))
                OutlinedTextField(
                    value = password,
                    onValueChange = { password = it },
                    label = { Text("压缩包解锁密码（无密码可留空）", fontSize = 12.sp) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                Button(onClick = { onOpenArchiveUnlock(password) }, modifier = Modifier.fillMaxWidth()) {
                    Text("打开 / 解锁 7Z · RAR · 加密 ZIP 归档")
                }
                OutlinedButton(onClick = onExportApng, modifier = Modifier.fillMaxWidth()) {
                    Text("合成 24 位 RGBA 透明通道 APNG 动图")
                }
                OutlinedButton(onClick = onInspectCr3OrPsd, modifier = Modifier.fillMaxWidth()) {
                    Text("解析 PSD（24+ 混合模式 / CMYK / 文字层）与 CR3 原片")
                }
                OutlinedButton(onClick = onInspectDwgCad, modifier = Modifier.fillMaxWidth()) {
                    Text("解析 DWG AC1018+ 块参照 / 尺寸标注 / 剖面填充")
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

                Text("MP3 / FLAC / M4A 内嵌标签与歌词写入（同步支持蓝光 PGS .sup 图形字幕）", fontSize = 11.5.sp, color = Color(0xFF94A3B8))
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
