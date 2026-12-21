package cn.fwpt.pinshot.mobile.ui

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import cn.fwpt.pinshot.mobile.capture.FloatingPinOverlayService
import cn.fwpt.pinshot.mobile.core.ClipboardEntryItem
import cn.fwpt.pinshot.mobile.core.ClipboardItemKind
import cn.fwpt.pinshot.mobile.core.ClipboardStudioEngine
import cn.fwpt.pinshot.mobile.core.ClipboardTextTransform
import cn.fwpt.pinshot.mobile.core.CloudUploadAndTranslateClient
import cn.fwpt.pinshot.mobile.core.CloudUploadConfig
import cn.fwpt.pinshot.mobile.core.EntitlementSnapshot
import cn.fwpt.pinshot.mobile.core.FREE_PIN_LIMIT
import cn.fwpt.pinshot.mobile.core.PinCardItem
import cn.fwpt.pinshot.mobile.core.PinGroupItem
import cn.fwpt.pinshot.mobile.core.PinyinSearchEngine
import cn.fwpt.pinshot.mobile.core.ProFeatureKey
import cn.fwpt.pinshot.mobile.core.WhisperAndEntitlementCore
import kotlinx.coroutines.launch
import java.util.UUID
import kotlin.math.roundToInt

@Composable
fun PinsAndClipboardTabScreen(
    entitlement: EntitlementSnapshot,
    pins: List<PinCardItem>,
    pinGroups: List<PinGroupItem>,
    clipboardEntries: List<ClipboardEntryItem>,
    pasteQueue: List<ClipboardEntryItem>,
    pasteQueueLifo: Boolean,
    cloudConfig: CloudUploadConfig,
    onCreatePinFromClipboard: () -> Unit,
    onCreateTextPin: (String, String) -> Unit,
    onUpdatePin: (PinCardItem) -> Unit,
    onDeletePin: (String) -> Unit,
    onCreateGroup: (String) -> Unit,
    onToggleGroupVisible: (String) -> Unit,
    onReAnnotatePin: (PinCardItem) -> Unit,
    onOcrPin: (PinCardItem) -> Unit,
    onQrPin: (PinCardItem) -> Unit,
    onAddManualSnippet: (String) -> Unit,
    onSyncSystemClipboard: () -> Unit,
    onCopyClipboardEntry: (ClipboardEntryItem) -> Unit,
    onTransformAndCopy: (ClipboardEntryItem, ClipboardTextTransform) -> Unit,
    onToggleClipboardPinned: (String) -> Unit,
    onDeleteClipboardEntry: (String) -> Unit,
    onClearClipboard: () -> Unit,
    onEnqueueClipboard: (ClipboardEntryItem) -> Unit,
    onPopPasteQueue: () -> Unit,
    onToggleQueueLifo: () -> Unit,
    onClearPasteQueue: () -> Unit,
    onMergeCopySelected: (List<ClipboardEntryItem>) -> Unit,
    onMergedPulledEntries: (List<ClipboardEntryItem>) -> Unit,
    onOpenTeleprompter: () -> Unit,
    onRequirePro: (String) -> Unit,
    onNotify: (String) -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var subTab by remember { mutableIntStateOf(0) } // 0 = Pins, 1 = Smart Clipboard

    var activeGroupId by remember { mutableStateOf("all") }
    var showNewGroupDialog by remember { mutableStateOf(false) }
    var newGroupName by remember { mutableStateOf("") }
    var showNewTextPinDialog by remember { mutableStateOf(false) }
    var newTextPinBody by remember { mutableStateOf("") }
    var inspectingPin by remember { mutableStateOf<PinCardItem?>(null) }

    var clipSearch by remember { mutableStateOf("") }
    var clipKindFilter by remember { mutableStateOf<ClipboardItemKind?>(null) }
    var showSnippetDialog by remember { mutableStateOf(false) }
    var snippetInput by remember { mutableStateOf("") }
    var transformTarget by remember { mutableStateOf<ClipboardEntryItem?>(null) }
    var selectedClipIds by remember { mutableStateOf<Set<String>>(emptySet()) }

    val filteredPins = remember(pins, pinGroups, activeGroupId) {
        val visibleGroupIds = pinGroups.filter { it.visible }.map { it.id }.toSet()
        pins.filter { p ->
            (activeGroupId == "all" && (p.groupId in visibleGroupIds || p.groupId == "default")) ||
                p.groupId == activeGroupId
        }
    }

    val filteredClipboard = remember(clipboardEntries, clipSearch, clipKindFilter) {
        val q = clipSearch.trim().lowercase()
        ClipboardStudioEngine.purgeExpiredSensitive(clipboardEntries).filter { item ->
            val kindOk = clipKindFilter == null || item.kind == clipKindFilter
            val searchOk = q.isEmpty() ||
                item.textContent.lowercase().contains(q) ||
                item.note.lowercase().contains(q) ||
                PinyinSearchEngine.extractPinyinInitials(item.textContent).contains(q)
            kindOk && searchOk
        }
    }

    Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        // Segmented Sub-Tab Switcher
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
            StudioChipButton("贴图看板 (${pins.size})", selected = subTab == 0) { subTab = 0 }
            StudioChipButton("智能剪贴板 (${clipboardEntries.size})", selected = subTab == 1) { subTab = 1 }
            Spacer(Modifier.weight(1f))
            StudioChipButton("提词器") { onOpenTeleprompter() }
        }

        if (subTab == 0) {
            // Pin Board Toolbar
            Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Button(onClick = onCreatePinFromClipboard, contentPadding = STUDIO_BTN_PAD) {
                    Text("剪贴板贴图", fontSize = 12.sp)
                }
                OutlinedButton(onClick = { showNewTextPinDialog = true }, contentPadding = STUDIO_BTN_PAD) {
                    Text("+ 文字贴图", fontSize = 12.sp)
                }
                OutlinedButton(onClick = { showNewGroupDialog = true }, contentPadding = STUDIO_BTN_PAD) {
                    Text("+ 贴图分组", fontSize = 12.sp)
                }
                OutlinedButton(onClick = {
                    FloatingPinOverlayService.closeAll(context)
                    onNotify("已关闭全部跨应用悬浮贴图")
                }, contentPadding = STUDIO_BTN_PAD) {
                    Text("收起悬浮窗", fontSize = 12.sp)
                }
            }

            // Group Chips
            Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                StudioChipButton("全部可见", selected = activeGroupId == "all") { activeGroupId = "all" }
                pinGroups.forEach { g ->
                    StudioChipButton(
                        label = "${g.name}${if (!g.visible) " (隐)" else ""}",
                        selected = activeGroupId == g.id
                    ) {
                        if (activeGroupId == g.id && g.id != "default") {
                            onToggleGroupVisible(g.id)
                        } else {
                            activeGroupId = g.id
                        }
                    }
                }
            }

            if (!entitlement.isPro) {
                Text(
                    "免费版可创建 $FREE_PIN_LIMIT 个置顶贴图（当前 ${pins.size}/$FREE_PIN_LIMIT），升级 Pro 解锁无限贴图与高级分组",
                    fontSize = 11.sp,
                    color = StudioPalette.TextMuted
                )
            }

            LazyColumn(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                if (filteredPins.isEmpty()) {
                    item {
                        StudioSectionCard {
                            Text("当前暂无贴图，点击「剪贴板贴图」或从工作台标注后置顶即可快速对照参考。", fontSize = 12.5.sp, color = StudioPalette.TextMuted)
                        }
                    }
                } else {
                    items(filteredPins, key = { it.id }) { pin ->
                        StudioSectionCard {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(pin.title, fontWeight = FontWeight.Bold, fontSize = 13.5.sp, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text("透明度 ${(pin.opacity * 100).roundToInt()}%", fontSize = 11.sp, color = StudioPalette.TextMuted)
                            }
                            if (pin.isTextCard || pin.imagePath.isBlank()) {
                                Surface(
                                    shape = RoundedCornerShape(10.dp),
                                    color = StudioPalette.Elevated,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .alpha(pin.opacity)
                                        .clickable { inspectingPin = pin }
                                ) {
                                    Text(pin.cardText.ifBlank { pin.title }, fontSize = 13.sp, modifier = Modifier.padding(12.dp))
                                }
                            } else {
                                AsyncFileThumbnail(
                                    filePath = pin.imagePath,
                                    maxDim = 720,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .height(156.dp)
                                        .alpha(pin.opacity)
                                        .graphicsLayer {
                                            rotationZ = pin.rotationDeg.toFloat()
                                            scaleX = if (pin.flipHorizontal) -1f else 1f
                                            scaleY = if (pin.flipVertical) -1f else 1f
                                        }
                                        .clickable { inspectingPin = pin }
                                )
                            }
                            Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                StudioChipButton("跨应用悬浮窗") {
                                    if (!Settings.canDrawOverlays(context)) {
                                        onNotify("请在系统设置中授予瞬贴 PinShot「悬浮窗显示」权限，即可跨应用置顶参考")
                                        runCatching {
                                            context.startActivity(
                                                Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:${context.packageName}"))
                                                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                                            )
                                        }
                                    } else {
                                        FloatingPinOverlayService.showFloatingPin(
                                            context, pin.title, pin.imagePath, pin.isTextCard, pin.cardText, pin.opacity
                                        )
                                        onNotify("已弹出跨应用悬浮贴图，可自由拖拽缩放")
                                    }
                                }
                                StudioChipButton("旋转") { onUpdatePin(pin.copy(rotationDeg = (pin.rotationDeg + 90) % 360)) }
                                StudioChipButton("透度") {
                                    val next = if (pin.opacity > 0.75f) 0.55f else if (pin.opacity > 0.4f) 0.3f else 1.0f
                                    onUpdatePin(pin.copy(opacity = next))
                                }
                                if (!pin.isTextCard && pin.imagePath.isNotBlank()) {
                                    StudioChipButton("二次标注") { onReAnnotatePin(pin) }
                                    StudioChipButton("识字") { onOcrPin(pin) }
                                    StudioChipButton("扫码") { onQrPin(pin) }
                                }
                                StudioChipButton("关闭") { onDeletePin(pin.id) }
                            }
                        }
                    }
                }
            }
        } else {
            // Smart Clipboard Manager & Paste Queue
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    value = clipSearch,
                    onValueChange = { clipSearch = it },
                    label = { Text("全文或拼音首字母秒搜 (如 jt)", fontSize = 11.5.sp) },
                    modifier = Modifier.weight(1f),
                    singleLine = true
                )
                Button(onClick = onSyncSystemClipboard, contentPadding = STUDIO_BTN_PAD) { Text("抓取", fontSize = 12.sp) }
            }

            Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                StudioChipButton("全部", selected = clipKindFilter == null) { clipKindFilter = null }
                ClipboardItemKind.entries.forEach { k ->
                    StudioChipButton(k.label, selected = clipKindFilter == k) { clipKindFilter = k }
                }
                StudioChipButton("+ 常用片段") { showSnippetDialog = true }
                StudioChipButton("云同步上传", proBadge = !entitlement.isPro) {
                    if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.CLOUD_UPLOAD, entitlement)) {
                        onRequirePro("WebDAV / NAS 云剪贴板同步为 Pro 专业版功能")
                    } else {
                        scope.launch {
                            CloudUploadAndTranslateClient.syncClipboardToWebDav(cloudConfig, clipboardEntries)
                                .onSuccess { n -> onNotify("已加密同步 $n 条非敏感剪贴板记录到 WebDAV / NAS") }
                                .onFailure { err -> onNotify("同步失败：${err.message}") }
                        }
                    }
                }
                StudioChipButton("云同步拉取", proBadge = !entitlement.isPro) {
                    if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.CLOUD_UPLOAD, entitlement)) {
                        onRequirePro("WebDAV / NAS 云剪贴板同步为 Pro 专业版功能")
                    } else {
                        scope.launch {
                            CloudUploadAndTranslateClient.pullClipboardFromWebDav(cloudConfig)
                                .onSuccess { pulled ->
                                    onMergedPulledEntries(pulled)
                                    onNotify("已从云端拉取 ${pulled.size} 条剪贴板记录")
                                }
                                .onFailure { err -> onNotify("拉取失败：${err.message}") }
                        }
                    }
                }
                if (selectedClipIds.size >= 2) {
                    StudioChipButton("合并复制 (${selectedClipIds.size})") {
                        val picks = clipboardEntries.filter { it.id in selectedClipIds }
                        onMergeCopySelected(picks)
                        selectedClipIds = emptySet()
                    }
                }
                if (clipboardEntries.isNotEmpty()) {
                    StudioChipButton("清空") { onClearClipboard() }
                }
            }

            // Paste Queue Bar (FIFO / LIFO)
            Surface(
                shape = RoundedCornerShape(10.dp),
                color = StudioPalette.Card,
                border = BorderStroke(1.dp, StudioPalette.BorderSubtle),
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Text("粘贴队列 (${pasteQueue.size})", fontSize = 12.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                    StudioChipButton(if (pasteQueueLifo) "LIFO 后进先出" else "FIFO 先进先出") { onToggleQueueLifo() }
                    Button(enabled = pasteQueue.isNotEmpty(), onClick = onPopPasteQueue, contentPadding = STUDIO_BTN_PAD) {
                        Text("弹出下一条", fontSize = 11.5.sp)
                    }
                    if (pasteQueue.isNotEmpty()) {
                        TextButton(onClick = onClearPasteQueue) { Text("清队", fontSize = 11.sp) }
                    }
                }
            }

            LazyColumn(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (filteredClipboard.isEmpty()) {
                    item {
                        StudioSectionCard {
                            Text("剪贴板记录为空，点击「抓取」或「+ 常用片段」（支持 {{date}} / {{time}} / {{uuid}} 动态模板变量）。", fontSize = 12.sp, color = StudioPalette.TextMuted)
                        }
                    }
                } else {
                    items(filteredClipboard, key = { it.id }) { entry ->
                        val isSel = entry.id in selectedClipIds
                        StudioSectionCard(
                            modifier = Modifier.clickable {
                                selectedClipIds = if (isSel) selectedClipIds - entry.id else selectedClipIds + entry.id
                            }
                        ) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                Text(
                                    "${if (isSel) "☑ " else ""}${entry.kind.label}${if (entry.pinned) " · 置顶" else ""}",
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.Bold,
                                    color = StudioPalette.BrandText,
                                    modifier = Modifier.weight(1f)
                                )
                                if (entry.isSensitive) {
                                    Text("阅后即焚 · ${entry.sensitiveLabel}", fontSize = 10.5.sp, color = StudioPalette.ProText)
                                }
                                if (entry.colorHex.isNotBlank()) {
                                    Box(
                                        modifier = Modifier
                                            .size(14.dp)
                                            .clip(RoundedCornerShape(4.dp))
                                            .background(Color(cn.fwpt.pinshot.mobile.core.StudioBitmapEngine.parseColorSafe(entry.colorHex)))
                                    )
                                }
                            }
                            Text(
                                entry.previewText,
                                fontSize = 12.5.sp,
                                fontFamily = if (entry.kind == ClipboardItemKind.CODE) FontFamily.Monospace else FontFamily.Default,
                                maxLines = 3,
                                overflow = TextOverflow.Ellipsis,
                                color = StudioPalette.TextPrimary
                            )
                            Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                StudioChipButton("复制") { onCopyClipboardEntry(entry) }
                                StudioChipButton("10 项转换") { transformTarget = entry }
                                StudioChipButton("入队") { onEnqueueClipboard(entry) }
                                StudioChipButton(if (entry.pinned) "取消置顶" else "置顶") { onToggleClipboardPinned(entry.id) }
                                StudioChipButton("转贴图") { onCreateTextPin("剪贴板贴图", entry.textContent) }
                                StudioChipButton("删除") { onDeleteClipboardEntry(entry.id) }
                            }
                        }
                    }
                }
            }
        }
    }

    // Dialogs
    if (showNewGroupDialog) {
        AlertDialog(
            onDismissRequest = { showNewGroupDialog = false },
            title = { Text("新建贴图分组") },
            text = { OutlinedTextField(value = newGroupName, onValueChange = { newGroupName = it }, label = { Text("分组名称（如 UI 走查 / 参考资料）") }, singleLine = true) },
            confirmButton = {
                TextButton(onClick = {
                    if (newGroupName.isNotBlank()) onCreateGroup(newGroupName.trim())
                    newGroupName = ""; showNewGroupDialog = false
                }) { Text("创建") }
            },
            dismissButton = { TextButton(onClick = { showNewGroupDialog = false }) { Text("取消") } }
        )
    }

    if (showNewTextPinDialog) {
        AlertDialog(
            onDismissRequest = { showNewTextPinDialog = false },
            title = { Text("新建文字置顶贴图") },
            text = { OutlinedTextField(value = newTextPinBody, onValueChange = { newTextPinBody = it }, label = { Text("输入备忘、代码或公式内容") }, modifier = Modifier.fillMaxWidth()) },
            confirmButton = {
                TextButton(onClick = {
                    if (newTextPinBody.isNotBlank()) onCreateTextPin("文字贴图", newTextPinBody.trim())
                    newTextPinBody = ""; showNewTextPinDialog = false
                }) { Text("置顶") }
            },
            dismissButton = { TextButton(onClick = { showNewTextPinDialog = false }) { Text("取消") } }
        )
    }

    if (showSnippetDialog) {
        AlertDialog(
            onDismissRequest = { showSnippetDialog = false },
            title = { Text("新增常用片段（支持变量展开）") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("支持 {{date}}、{{time}}、{{datetime}}、{{uuid}} 动态变量", fontSize = 11.sp, color = StudioPalette.TextMuted)
                    OutlinedTextField(value = snippetInput, onValueChange = { snippetInput = it }, label = { Text("输入常用文本") }, modifier = Modifier.fillMaxWidth())
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    if (snippetInput.isNotBlank()) onAddManualSnippet(snippetInput)
                    snippetInput = ""; showSnippetDialog = false
                }) { Text("保存") }
            },
            dismissButton = { TextButton(onClick = { showSnippetDialog = false }) { Text("取消") } }
        )
    }

    val targetForTransform = transformTarget
    if (targetForTransform != null) {
        AlertDialog(
            onDismissRequest = { transformTarget = null },
            title = { Text("选择文本清洗与格式转换") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    ClipboardTextTransform.entries.forEach { mode ->
                        OutlinedButton(
                            onClick = {
                                onTransformAndCopy(targetForTransform, mode)
                                transformTarget = null
                            },
                            modifier = Modifier.fillMaxWidth(),
                            contentPadding = STUDIO_BTN_PAD
                        ) { Text(mode.label, fontSize = 12.5.sp) }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { transformTarget = null }) { Text("取消") } }
        )
    }

    val pinDetail = inspectingPin
    if (pinDetail != null) {
        AlertDialog(
            onDismissRequest = { inspectingPin = null },
            title = { Text(pinDetail.title) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("不透明度：${(pinDetail.opacity * 100).roundToInt()}%", fontSize = 12.sp)
                    Slider(
                        value = pinDetail.opacity,
                        onValueChange = { v ->
                            val updated = pinDetail.copy(opacity = v)
                            inspectingPin = updated
                            onUpdatePin(updated)
                        },
                        valueRange = 0.25f..1.0f
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        StudioChipButton("水平翻转", selected = pinDetail.flipHorizontal) {
                            val u = pinDetail.copy(flipHorizontal = !pinDetail.flipHorizontal)
                            inspectingPin = u; onUpdatePin(u)
                        }
                        StudioChipButton("垂直翻转", selected = pinDetail.flipVertical) {
                            val u = pinDetail.copy(flipVertical = !pinDetail.flipVertical)
                            inspectingPin = u; onUpdatePin(u)
                        }
                        StudioChipButton("锁定", selected = pinDetail.locked) {
                            val u = pinDetail.copy(locked = !pinDetail.locked)
                            inspectingPin = u; onUpdatePin(u)
                        }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { inspectingPin = null }) { Text("完成") } }
        )
    }
}
