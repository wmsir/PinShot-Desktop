package cn.fwpt.pinshot.mobile.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import cn.fwpt.pinshot.mobile.core.CloudUploadAndTranslateClient
import cn.fwpt.pinshot.mobile.core.CloudUploadConfig
import cn.fwpt.pinshot.mobile.core.CloudUploadCore
import cn.fwpt.pinshot.mobile.core.ExportImageFormat
import cn.fwpt.pinshot.mobile.core.FilenameTemplateEngine
import cn.fwpt.pinshot.mobile.core.ImageUploadProvider
import cn.fwpt.pinshot.mobile.core.OfflineLegalDocuments
import cn.fwpt.pinshot.mobile.core.StudioAppPreferences
import cn.fwpt.pinshot.mobile.core.UploadLinkFormat
import kotlinx.coroutines.launch

@Composable
fun StudioSettingsExtensionCards(
    studioPrefs: StudioAppPreferences,
    cloudConfig: CloudUploadConfig,
    onUpdateStudioPrefs: (StudioAppPreferences) -> Unit,
    onSaveCloudConfig: (CloudUploadConfig) -> Unit,
    onExportBackup: () -> String,
    onImportBackup: (String) -> Result<String>,
    onCopyText: (String, String) -> Unit,
    onNotify: (String) -> Unit
) {
    val scope = rememberCoroutineScope()
    var editCloud by remember(cloudConfig) { mutableStateOf(cloudConfig) }
    var testResult by remember { mutableStateOf("") }
    var testing by remember { mutableStateOf(false) }

    var tplInput by remember(studioPrefs.filenameTemplate) { mutableStateOf(studioPrefs.filenameTemplate) }
    var showBackupImport by remember { mutableStateOf(false) }
    var importJsonText by remember { mutableStateOf("") }
    var legalDocTitle by remember { mutableStateOf<String?>(null) }

    // 1. Unified Free vs Pro Feature Matrix
    StudioSectionCard {
        Text("全端统一免费 / Pro 权益一览", fontWeight = FontWeight.Bold, fontSize = 15.sp, color = StudioPalette.BrandText)
        val rows = listOf(
            "基础截屏 / 照片导入 / 15 项标注含手动马赛克与模糊" to "永久免费",
            "像素取色 / WCAG / 离线扫码 / 多图 PDF / 双图对比" to "永久免费",
            "5 张置顶贴图 / 智能剪贴板 10 项转换 / 悬浮提词器" to "永久免费",
            "全格式本地视频与无损音乐影院播放（支持 PiP/手势）" to "永久免费",
            "无限贴图分组 / 滚动长图 / 系统录屏与视频转 GIF" to "Pro 专业版",
            "端侧离线识字 / 智能脱敏 / 表格代码提取 / 图文 SOP" to "Pro 专业版",
            "截图美化水印 / 个人图床云同步 / AI 字幕 / 云盘海报墙" to "Pro 专业版"
        )
        rows.forEach { (feature, tier) ->
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(feature, fontSize = 12.sp, color = StudioPalette.TextSecondary, modifier = Modifier.weight(1f))
                Text(
                    tier,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.Bold,
                    color = if (tier == "永久免费") StudioPalette.Success else StudioPalette.ProText
                )
            }
        }
    }

    // 2. Export Format & Naming Template
    StudioSectionCard {
        Text("导出格式、命名模板与剪贴板策略", fontWeight = FontWeight.Bold, fontSize = 15.sp, color = StudioPalette.TextPrimary)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ExportImageFormat.entries.forEach { fmt ->
                StudioChipButton(fmt.label, selected = studioPrefs.exportFormat == fmt) {
                    onUpdateStudioPrefs(studioPrefs.copy(exportFormat = fmt))
                }
            }
        }
        OutlinedTextField(
            value = tplInput,
            onValueChange = { tplInput = it },
            label = { Text("文件名模板（支持 {type} {yyyyMMdd} {HHmmss} {seq}）") },
            modifier = Modifier.fillMaxWidth(),
            singleLine = true
        )
        val preview = FilenameTemplateEngine.formatExportFileName(tplInput, "Shot", seq = studioPrefs.filenameSeq)
        Text("预览：$preview.${studioPrefs.exportFormat.ext}", fontSize = 11.5.sp, fontFamily = FontFamily.Monospace, color = StudioPalette.BrandText)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("敏感剪贴板阅后即焚", fontSize = 12.5.sp, modifier = Modifier.weight(1f))
            listOf(60 to "1分钟", 300 to "5分钟", 900 to "15分钟").forEach { (sec, lbl) ->
                StudioChipButton(lbl, selected = studioPrefs.clipboardAutoBurnSec == sec) {
                    onUpdateStudioPrefs(studioPrefs.copy(clipboardAutoBurnSec = sec))
                }
            }
        }
        Button(
            onClick = {
                onUpdateStudioPrefs(studioPrefs.copy(filenameTemplate = tplInput.trim().ifEmpty { "PinShot_{type}_{yyyyMMdd}_{HHmmss}" }))
                onNotify("导出命名与剪贴板偏好已保存")
            },
            modifier = Modifier.fillMaxWidth()
        ) { Text("保存导出与命名偏好") }
    }

    // 3. BYO Cloud Image Host & NAS Sync (10 Presets)
    StudioSectionCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("个人图床与云剪贴板同步 (WebDAV / S3 / HTTP)", fontWeight = FontWeight.Bold, fontSize = 14.5.sp, modifier = Modifier.weight(1f))
            Switch(checked = editCloud.enabled, onCheckedChange = { editCloud = editCloud.copy(enabled = it) })
        }
        Text("所有密钥仅加密存放于本机硬件安全密钥库，直连您的私有 NAS 或对象存储，绝不经由第三方中转。", fontSize = 11.sp, color = StudioPalette.TextMuted)
        Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            CloudUploadCore.PRESETS.forEach { preset ->
                StudioChipButton(preset.name, selected = editCloud.presetId == preset.id) {
                    editCloud = editCloud.copy(
                        enabled = true,
                        presetId = preset.id,
                        provider = preset.provider,
                        region = preset.defaultRegion,
                        pathPrefix = preset.defaultPathPrefix,
                        pathStyle = preset.defaultPathStyle
                    )
                }
            }
        }
        OutlinedTextField(
            value = editCloud.endpoint,
            onValueChange = { editCloud = editCloud.copy(endpoint = it) },
            label = { Text("服务地址 Endpoint (https://...)") },
            modifier = Modifier.fillMaxWidth(),
            singleLine = true
        )
        if (editCloud.provider == ImageUploadProvider.S3_COMPATIBLE) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = editCloud.bucket,
                    onValueChange = { editCloud = editCloud.copy(bucket = it) },
                    label = { Text("Bucket") },
                    modifier = Modifier.weight(1f),
                    singleLine = true
                )
                OutlinedTextField(
                    value = editCloud.region,
                    onValueChange = { editCloud = editCloud.copy(region = it) },
                    label = { Text("Region") },
                    modifier = Modifier.weight(1f),
                    singleLine = true
                )
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                value = editCloud.accessKeyOrUser,
                onValueChange = { editCloud = editCloud.copy(accessKeyOrUser = it) },
                label = { Text(if (editCloud.provider == ImageUploadProvider.S3_COMPATIBLE) "Access Key" else "用户名") },
                modifier = Modifier.weight(1f),
                singleLine = true
            )
            OutlinedTextField(
                value = editCloud.secretKeyOrPass,
                onValueChange = { editCloud = editCloud.copy(secretKeyOrPass = it) },
                label = { Text(if (editCloud.provider == ImageUploadProvider.S3_COMPATIBLE) "Secret Key" else "密码 / Token") },
                visualTransformation = PasswordVisualTransformation(),
                modifier = Modifier.weight(1f),
                singleLine = true
            )
        }
        OutlinedTextField(
            value = editCloud.publicBaseUrl,
            onValueChange = { editCloud = editCloud.copy(publicBaseUrl = it) },
            label = { Text("自定义访问域名前缀（可选，如 https://img.example.com）") },
            modifier = Modifier.fillMaxWidth(),
            singleLine = true
        )
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            UploadLinkFormat.entries.forEach { lf ->
                StudioChipButton(lf.label, selected = editCloud.linkFormat == lf) {
                    editCloud = editCloud.copy(linkFormat = lf)
                }
            }
        }
        if (testResult.isNotBlank()) {
            Text(testResult, fontSize = 11.5.sp, color = StudioPalette.BrandText)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(
                enabled = !testing,
                onClick = {
                    scope.launch {
                        testing = true
                        testResult = "正在测试图床连通性…"
                        CloudUploadAndTranslateClient.testConnection(editCloud)
                            .onSuccess { testResult = it }
                            .onFailure { testResult = "测试失败：${it.message}" }
                        testing = false
                    }
                },
                modifier = Modifier.weight(1f)
            ) { Text(if (testing) "测试中…" else "测试连接") }
            Button(
                onClick = {
                    onSaveCloudConfig(editCloud)
                    onNotify("图床配置已加密保存到系统密钥库")
                },
                modifier = Modifier.weight(1f)
            ) { Text("保存图床配置") }
        }
    }

    // 4. Backup / Restore & Offline Built-in Legal Reader
    StudioSectionCard {
        Text("配置备份恢复与离线法律文档", fontWeight = FontWeight.Bold, fontSize = 15.sp, color = StudioPalette.TextPrimary)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(
                onClick = {
                    val json = onExportBackup()
                    onCopyText("PinShot 配置备份", json)
                    onNotify("已导出配置、色板与贴图分组 JSON 到剪贴板（不含密钥）")
                },
                modifier = Modifier.weight(1f)
            ) { Text("复制配置备份", fontSize = 12.sp) }
            OutlinedButton(
                onClick = { showBackupImport = true },
                modifier = Modifier.weight(1f)
            ) { Text("恢复备份 JSON", fontSize = 12.sp) }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(
                onClick = { legalDocTitle = "privacy" },
                modifier = Modifier.weight(1f)
            ) { Text("离线阅读隐私政策", fontSize = 12.sp) }
            OutlinedButton(
                onClick = { legalDocTitle = "terms" },
                modifier = Modifier.weight(1f)
            ) { Text("离线阅读用户协议", fontSize = 12.sp) }
        }
    }

    if (showBackupImport) {
        AlertDialog(
            onDismissRequest = { showBackupImport = false },
            title = { Text("粘贴 PinShot 备份 JSON") },
            text = {
                OutlinedTextField(
                    value = importJsonText,
                    onValueChange = { importJsonText = it },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 120.dp, max = 220.dp),
                    label = { Text("备份 JSON 内容") }
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    onImportBackup(importJsonText)
                        .onSuccess { onNotify(it) }
                        .onFailure { onNotify("恢复失败：${it.message}") }
                    importJsonText = ""
                    showBackupImport = false
                }) { Text("立即恢复") }
            },
            dismissButton = { TextButton(onClick = { showBackupImport = false }) { Text("取消") } }
        )
    }

    val activeLegal = legalDocTitle
    if (activeLegal != null) {
        AlertDialog(
            onDismissRequest = { legalDocTitle = null },
            title = { Text(if (activeLegal == "privacy") "隐私政策（离线内置版）" else "用户协议（离线内置版）") },
            text = {
                Column(modifier = Modifier.heightIn(max = 380.dp).verticalScroll(rememberScrollState())) {
                    Text(
                        text = if (activeLegal == "privacy") OfflineLegalDocuments.PRIVACY_POLICY else OfflineLegalDocuments.TERMS_OF_SERVICE,
                        fontSize = 12.5.sp,
                        color = StudioPalette.TextSecondary
                    )
                }
            },
            confirmButton = { TextButton(onClick = { legalDocTitle = null }) { Text("关闭") } }
        )
    }
}
