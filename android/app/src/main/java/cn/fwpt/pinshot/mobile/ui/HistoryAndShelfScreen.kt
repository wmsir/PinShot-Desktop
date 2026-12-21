package cn.fwpt.pinshot.mobile.ui

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import cn.fwpt.pinshot.mobile.core.EntitlementSnapshot
import cn.fwpt.pinshot.mobile.core.HistoryItemKind
import cn.fwpt.pinshot.mobile.core.HistoryRecordItem
import cn.fwpt.pinshot.mobile.core.PinyinSearchEngine
import cn.fwpt.pinshot.mobile.core.ProFeatureKey
import cn.fwpt.pinshot.mobile.core.StagingShelfItem
import cn.fwpt.pinshot.mobile.core.StudioBitmapEngine
import cn.fwpt.pinshot.mobile.core.WhisperAndEntitlementCore
import kotlinx.coroutines.launch
import java.io.File

@Composable
fun HistoryAndShelfTabScreen(
    entitlement: EntitlementSnapshot,
    history: List<HistoryRecordItem>,
    stagingShelf: List<StagingShelfItem>,
    onReEditHistory: (HistoryRecordItem) -> Unit,
    onOpenPhotoEditorHistory: (HistoryRecordItem) -> Unit,
    onToggleStarred: (String) -> Unit,
    onRenameHistory: (String, String) -> Unit,
    onDeleteHistoryBatch: (Set<String>) -> Unit,
    onPinHistoryItem: (HistoryRecordItem) -> Unit,
    onAddToShelf: (HistoryRecordItem) -> Unit,
    onRemoveShelfItem: (String) -> Unit,
    onClearShelf: () -> Unit,
    onBatchIndexOcr: () -> Unit,
    onOpenBatchTool: (StudioToolSheet, List<File>) -> Unit,
    onUploadHistoryItem: (HistoryRecordItem) -> Unit,
    onRequirePro: (String) -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var subTab by remember { mutableIntStateOf(0) } // 0 = History, 1 = Staging Shelf
    var query by remember { mutableStateOf("") }
    var kindFilter by remember { mutableStateOf<HistoryItemKind?>(null) }
    var starredOnly by remember { mutableStateOf(false) }
    var selectedIds by remember { mutableStateOf<Set<String>>(emptySet()) }
    var renameTarget by remember { mutableStateOf<HistoryRecordItem?>(null) }
    var renameInput by remember { mutableStateOf("") }

    val filteredHistory = remember(history, query, kindFilter, starredOnly) {
        history.mapNotNull { item ->
            if (kindFilter != null && item.kind != kindFilter) return@mapNotNull null
            if (starredOnly && !item.starred) return@mapNotNull null
            val hit = PinyinSearchEngine.matchHistoryItem(item, query, includeOcr = true) ?: return@mapNotNull null
            item to hit.second
        }
    }

    Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            StudioChipButton("历史图库 (${history.size})", selected = subTab == 0) { subTab = 0 }
            StudioChipButton("中转暂存篮 (${stagingShelf.size})", selected = subTab == 1) { subTab = 1 }
            Spacer(Modifier.weight(1f))
            if (subTab == 0) {
                StudioChipButton("批量离线建索引", proBadge = !entitlement.isPro) {
                    if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.OFFLINE_OCR, entitlement)) {
                        onRequirePro("离线图内文字搜索索引为 Pro 专业版功能")
                    } else {
                        onBatchIndexOcr()
                    }
                }
            }
        }

        if (subTab == 0) {
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                label = { Text("搜索标题、拼音首字母或图内 OCR 文字", fontSize = 12.sp) },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true
            )

            Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                StudioChipButton("全部", selected = kindFilter == null && !starredOnly) {
                    kindFilter = null; starredOnly = false
                }
                StudioChipButton("★ 收藏", selected = starredOnly) { starredOnly = !starredOnly }
                HistoryItemKind.entries.forEach { k ->
                    StudioChipButton(k.label, selected = kindFilter == k) { kindFilter = k }
                }
            }

            if (selectedIds.isNotEmpty()) {
                val chosenFiles = history.filter { it.id in selectedIds }.map { File(it.filePath) }.filter { it.isFile }
                Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    StudioChipButton("已选 ${selectedIds.size} 项 · 取消") { selectedIds = emptySet() }
                    StudioChipButton("拼长图") { onOpenBatchTool(StudioToolSheet.MULTI_STITCH, chosenFiles) }
                    StudioChipButton("导 PDF") { onOpenBatchTool(StudioToolSheet.PDF_EXPORT, chosenFiles) }
                    StudioChipButton("做 SOP", proBadge = !entitlement.isPro) {
                        if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.GUIDE_EXPORT, entitlement)) {
                            onRequirePro("图文 SOP 操作手册导出为 Pro 专业版功能")
                        } else {
                            onOpenBatchTool(StudioToolSheet.SOP_BUILDER, chosenFiles)
                        }
                    }
                    if (chosenFiles.size >= 2) {
                        StudioChipButton("双图对比") { onOpenBatchTool(StudioToolSheet.SPLIT_COMPARE, chosenFiles.take(2)) }
                    }
                    StudioChipButton("批量删除") {
                        onDeleteHistoryBatch(selectedIds)
                        selectedIds = emptySet()
                    }
                }
            }

            LazyColumn(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (filteredHistory.isEmpty()) {
                    item {
                        StudioSectionCard {
                            Text("暂无匹配的历史作品。完成截图、标注、精修、拼接或录屏后会自动归档于此（最高支持 1,000 条）。", fontSize = 12.5.sp, color = StudioPalette.TextMuted)
                        }
                    }
                } else {
                    items(filteredHistory, key = { it.first.id }) { (item, snippet) ->
                        val isSel = item.id in selectedIds
                        StudioSectionCard {
                            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                                AsyncFileThumbnail(filePath = item.filePath, modifier = Modifier.size(66.dp))
                                Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                    Text(
                                        "${if (item.starred) "★ " else ""}${item.title}",
                                        fontWeight = FontWeight.SemiBold,
                                        fontSize = 13.sp,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis
                                    )
                                    Text(
                                        "${item.kind.label} · ${if (item.width > 0) "${item.width}×${item.height} · " else ""}${(item.fileSizeBytes / 1024).coerceAtLeast(1)} KB",
                                        fontSize = 11.sp,
                                        color = StudioPalette.TextMuted
                                    )
                                    if (snippet.isNotBlank() && snippet != item.title) {
                                        Text("图内文字：$snippet", fontSize = 11.sp, color = StudioPalette.BrandText, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    }
                                }
                                StudioChipButton(if (isSel) "✓ 已选" else "多选", selected = isSel) {
                                    selectedIds = if (isSel) selectedIds - item.id else selectedIds + item.id
                                }
                            }
                            Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                if (item.kind != HistoryItemKind.VIDEO && item.kind != HistoryItemKind.PDF && item.kind != HistoryItemKind.SOP_GUIDE) {
                                    StudioChipButton("二次标注") { onReEditHistory(item) }
                                    StudioChipButton("精修") { onOpenPhotoEditorHistory(item) }
                                    StudioChipButton("贴图") { onPinHistoryItem(item) }
                                }
                                StudioChipButton("入暂存篮") { onAddToShelf(item) }
                                StudioChipButton("上传图床", proBadge = !entitlement.isPro) { onUploadHistoryItem(item) }
                                StudioChipButton("分享") {
                                    scope.launch {
                                        val mime = when (item.kind) {
                                            HistoryItemKind.PDF -> "application/pdf"
                                            HistoryItemKind.VIDEO -> "video/mp4"
                                            HistoryItemKind.GIF -> "image/gif"
                                            else -> "image/png"
                                        }
                                        StudioBitmapEngine.shareFile(context, File(item.filePath), mime)
                                    }
                                }
                                StudioChipButton(if (item.starred) "取消收藏" else "收藏") { onToggleStarred(item.id) }
                                StudioChipButton("改名") { renameTarget = item; renameInput = item.title }
                                StudioChipButton("删除") { onDeleteHistoryBatch(setOf(item.id)) }
                            }
                        }
                    }
                }
            }
        } else {
            // Cross-Module Staging Shelf
            val imageFiles = stagingShelf.filter { it.kind == "image" && it.filePath.isNotBlank() }.map { File(it.filePath) }.filter { it.isFile }
            Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Button(enabled = imageFiles.size >= 2, onClick = { onOpenBatchTool(StudioToolSheet.MULTI_STITCH, imageFiles) }, contentPadding = STUDIO_BTN_PAD) {
                    Text("一键拼长图", fontSize = 12.sp)
                }
                OutlinedButton(enabled = imageFiles.isNotEmpty(), onClick = { onOpenBatchTool(StudioToolSheet.PDF_EXPORT, imageFiles) }, contentPadding = STUDIO_BTN_PAD) {
                    Text("一键导 PDF", fontSize = 12.sp)
                }
                OutlinedButton(enabled = imageFiles.isNotEmpty(), onClick = {
                    if (!WhisperAndEntitlementCore.isFeatureUnlocked(ProFeatureKey.GUIDE_EXPORT, entitlement)) {
                        onRequirePro("图文 SOP 手册导出为 Pro 专业版功能")
                    } else {
                        onOpenBatchTool(StudioToolSheet.SOP_BUILDER, imageFiles)
                    }
                }, contentPadding = STUDIO_BTN_PAD) {
                    Text("一键出 SOP", fontSize = 12.sp)
                }
                OutlinedButton(enabled = imageFiles.size >= 2, onClick = { onOpenBatchTool(StudioToolSheet.SPLIT_COMPARE, imageFiles.take(2)) }, contentPadding = STUDIO_BTN_PAD) {
                    Text("双图对比", fontSize = 12.sp)
                }
                if (stagingShelf.isNotEmpty()) {
                    OutlinedButton(onClick = onClearShelf, contentPadding = STUDIO_BTN_PAD) { Text("清空", fontSize = 12.sp) }
                }
            }

            LazyColumn(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (stagingShelf.isEmpty()) {
                    item {
                        StudioSectionCard {
                            Text("中转暂存篮为空。可从历史图库将多张素材加入暂存篮，统一拼长图、导出多页 PDF 或制作图文 SOP 操作手册。", fontSize = 12.5.sp, color = StudioPalette.TextMuted)
                        }
                    }
                } else {
                    items(stagingShelf, key = { it.id }) { s ->
                        StudioSectionCard {
                            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                                if (s.filePath.isNotBlank()) {
                                    AsyncFileThumbnail(s.filePath, modifier = Modifier.size(54.dp))
                                }
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(s.title, fontWeight = FontWeight.SemiBold, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    Text(s.previewText.ifBlank { s.kind }, fontSize = 11.sp, color = StudioPalette.TextMuted, maxLines = 1)
                                }
                                StudioChipButton("移出") { onRemoveShelfItem(s.id) }
                            }
                        }
                    }
                }
            }
        }
    }

    val target = renameTarget
    if (target != null) {
        AlertDialog(
            onDismissRequest = { renameTarget = null },
            title = { Text("重命名作品") },
            text = { OutlinedTextField(value = renameInput, onValueChange = { renameInput = it }, singleLine = true, modifier = Modifier.fillMaxWidth()) },
            confirmButton = {
                TextButton(onClick = {
                    if (renameInput.isNotBlank()) onRenameHistory(target.id, renameInput.trim())
                    renameTarget = null
                }) { Text("保存") }
            },
            dismissButton = { TextButton(onClick = { renameTarget = null }) { Text("取消") } }
        )
    }
}
