package cn.fwpt.pinshot.mobile

import android.app.PictureInPictureParams
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Rational
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.lifecycleScope
import cn.fwpt.pinshot.mobile.core.FwptTelemetryService
import cn.fwpt.pinshot.mobile.core.HardwareShortcutAction
import cn.fwpt.pinshot.mobile.core.PlayerPreferencesStore
import cn.fwpt.pinshot.mobile.ui.PinShotMobileApp
import kotlinx.coroutines.launch
import java.io.File

class MainActivity : ComponentActivity() {
    companion object {
        const val ACTION_STANDALONE_VIEWER = "cn.fwpt.pinshot.ACTION_STANDALONE_VIEWER"
        const val ACTION_DOC_SCANNER = "cn.fwpt.pinshot.ACTION_DOC_SCANNER"
        const val ACTION_QUICK_CAPTURE_HUB = "cn.fwpt.pinshot.ACTION_QUICK_CAPTURE_HUB"
    }

    private var incomingMediaUri by mutableStateOf<Uri?>(null)
    private var incomingImageUri by mutableStateOf<Uri?>(null)
    private var incomingPdfUri by mutableStateOf<Uri?>(null)
    private var incomingSharedUris by mutableStateOf<List<Uri>>(emptyList())
    private var incomingSharedMime by mutableStateOf("")
    private var incomingSharedTick by mutableStateOf(0)
    private var quickCaptureHubTick by mutableStateOf(0)
    private var launchStandaloneViewer by mutableStateOf(false)
    private var launchDocScanner by mutableStateOf(false)
    private var docScannerLaunchTick by mutableStateOf(0)
    private var shortcutEventCounter by mutableStateOf(0)
    private var latestShortcutAction by mutableStateOf<HardwareShortcutAction?>(null)
    private var latestPercentJump by mutableStateOf<Int?>(null)
    private var isInPipMode by mutableStateOf(false)
    private var isPlayerTabActive by mutableStateOf(false)
    private var currentVideoAspect = Rational(16, 9)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        dispatchIncomingIntent(intent)
        setContent {
            PinShotMobileApp(
                initialMediaUri = incomingMediaUri,
                initialImageUri = incomingImageUri,
                initialPdfUri = incomingPdfUri,
                incomingSharedUris = incomingSharedUris,
                incomingSharedMime = incomingSharedMime,
                incomingSharedTick = incomingSharedTick,
                quickCaptureHubTick = quickCaptureHubTick,
                startStandaloneViewer = launchStandaloneViewer,
                startDocScanner = launchDocScanner,
                docScannerLaunchTick = docScannerLaunchTick,
                shortcutTick = shortcutEventCounter,
                shortcutAction = latestShortcutAction,
                percentJump = latestPercentJump,
                isInPipMode = isInPipMode,
                onPlayerScreenActiveChanged = { active -> isPlayerTabActive = active },
                onVideoSizeChanged = { w, h ->
                    if (w > 0 && h > 0) {
                        val ratio = w.toFloat() / h.toFloat()
                        currentVideoAspect = if (ratio in 0.42f..2.39f) {
                            Rational(w, h)
                        } else if (ratio < 0.42f) {
                            Rational(42, 100)
                        } else {
                            Rational(239, 100)
                        }
                    }
                },
                onEnterPip = { requestPipMode() }
            )
        }
        lifecycleScope.launch {
            FwptTelemetryService.pingOnStartupIfAllowed(applicationContext)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        dispatchIncomingIntent(intent)
    }

    private fun dispatchIncomingIntent(intent: Intent?) {
        if (intent == null) return
        if (intent.action == ACTION_QUICK_CAPTURE_HUB) {
            quickCaptureHubTick++
            return
        }
        if (intent.action == ACTION_DOC_SCANNER) {
            launchDocScanner = true
            docScannerLaunchTick++
            return
        }
        if (intent.action == ACTION_STANDALONE_VIEWER) {
            launchStandaloneViewer = true
            return
        }
        if (intent.action == Intent.ACTION_SEND || intent.action == Intent.ACTION_SEND_MULTIPLE) {
            val shared = extractSharedUris(intent)
            if (shared.isNotEmpty()) {
                incomingSharedUris = shared
                incomingSharedMime = intent.type.orEmpty()
                incomingSharedTick++
                return
            }
        }
        if (intent.action == Intent.ACTION_VIEW && isArchiveIntent(intent)) {
            val u = intent.data
            if (u != null) {
                incomingSharedUris = listOf(u)
                incomingSharedMime = intent.type.orEmpty().ifBlank { "application/zip" }
                incomingSharedTick++
                return
            }
        }
        val pdfUri = extractIncomingPdfUri(intent)
        if (pdfUri != null) {
            incomingPdfUri = pdfUri
            incomingSharedUris = listOf(pdfUri)
            incomingSharedMime = "application/pdf"
            incomingSharedTick++
            return
        }
        val imgUri = extractIncomingImageUri(intent)
        if (imgUri != null) {
            incomingImageUri = imgUri
            launchStandaloneViewer = true
            return
        }
        extractIncomingMediaUri(intent)?.let { incomingMediaUri = it }
    }

    @Suppress("DEPRECATION")
    private fun extractSharedUris(intent: Intent): List<Uri> {
        return when (intent.action) {
            Intent.ACTION_SEND -> {
                val single = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM)
                }
                listOfNotNull(single)
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                val list = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
                }
                list?.filterNotNull().orEmpty()
            }
            else -> emptyList()
        }
    }

    private fun isArchiveIntent(intent: Intent): Boolean {
        val mime = intent.type.orEmpty().lowercase()
        if (mime in setOf(
                "application/zip",
                "application/x-7z-compressed",
                "application/vnd.rar",
                "application/x-rar-compressed"
            )
        ) return true
        val lower = intent.data?.toString().orEmpty().lowercase()
        return lower.endsWith(".zip") || lower.endsWith(".cbz") || lower.endsWith(".7z") ||
            lower.endsWith(".rar") || lower.endsWith(".cbr")
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        isInPipMode = isInPictureInPictureMode
    }

    fun requestPipMode(): Boolean {
        return runCatching {
            val builder = PictureInPictureParams.Builder()
                .setAspectRatio(currentVideoAspect)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                builder.setAutoEnterEnabled(false)
            }
            enterPictureInPictureMode(builder.build())
        }.getOrDefault(false)
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (event != null && isPlayerTabActive) {
            if (keyCode in KeyEvent.KEYCODE_0..KeyEvent.KEYCODE_9 && !event.isCtrlPressed && !event.isAltPressed) {
                latestPercentJump = (keyCode - KeyEvent.KEYCODE_0) * 10
                latestShortcutAction = null
                shortcutEventCounter++
                return true
            }
            val keyName = keyCodeToCanonicalName(keyCode)
            if (keyName != null) {
                val mapped = PlayerPreferencesStore.mapHardwareKey(
                    keyName = keyName,
                    ctrlPressed = event.isCtrlPressed,
                    shiftPressed = event.isShiftPressed
                )
                if (mapped != null) {
                    latestShortcutAction = mapped
                    latestPercentJump = null
                    shortcutEventCounter++
                    return true
                }
            }
        }
        return super.onKeyDown(keyCode, event)
    }

    private fun keyCodeToCanonicalName(keyCode: Int): String? = when (keyCode) {
        KeyEvent.KEYCODE_SPACE -> "SPACE"
        KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE -> "MEDIA_PLAY_PAUSE"
        KeyEvent.KEYCODE_MEDIA_NEXT -> "MEDIA_NEXT"
        KeyEvent.KEYCODE_MEDIA_PREVIOUS -> "MEDIA_PREVIOUS"
        KeyEvent.KEYCODE_DPAD_LEFT -> "DPAD_LEFT"
        KeyEvent.KEYCODE_DPAD_RIGHT -> "DPAD_RIGHT"
        KeyEvent.KEYCODE_DPAD_UP -> "DPAD_UP"
        KeyEvent.KEYCODE_DPAD_DOWN -> "DPAD_DOWN"
        KeyEvent.KEYCODE_COMMA -> "COMMA"
        KeyEvent.KEYCODE_PERIOD -> "PERIOD"
        KeyEvent.KEYCODE_LEFT_BRACKET -> "LEFT_BRACKET"
        KeyEvent.KEYCODE_RIGHT_BRACKET -> "RIGHT_BRACKET"
        KeyEvent.KEYCODE_DEL -> "BACKSPACE"
        KeyEvent.KEYCODE_PAGE_UP -> "PAGE_UP"
        KeyEvent.KEYCODE_PAGE_DOWN -> "PAGE_DOWN"
        KeyEvent.KEYCODE_A -> "A"
        KeyEvent.KEYCODE_B -> "B"
        KeyEvent.KEYCODE_C -> "C"
        KeyEvent.KEYCODE_J -> "J"
        KeyEvent.KEYCODE_K -> "K"
        KeyEvent.KEYCODE_L -> "L"
        KeyEvent.KEYCODE_M -> "M"
        KeyEvent.KEYCODE_P -> "P"
        KeyEvent.KEYCODE_R -> "R"
        KeyEvent.KEYCODE_S -> "S"
        KeyEvent.KEYCODE_V -> "V"
        KeyEvent.KEYCODE_X -> "X"
        KeyEvent.KEYCODE_Z -> "Z"
        else -> null
    }

    @Suppress("DEPRECATION")
    private fun extractIncomingImageUri(intent: Intent?): Uri? {
        if (intent == null) return null
        val mime = intent.type.orEmpty()
        if (!mime.startsWith("image/", ignoreCase = true)) return null
        return when (intent.action) {
            Intent.ACTION_VIEW -> intent.data
            Intent.ACTION_SEND -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
            } else {
                intent.getParcelableExtra(Intent.EXTRA_STREAM)
            }
            else -> null
        }
    }

    @Suppress("DEPRECATION")
    private fun extractIncomingPdfUri(intent: Intent?): Uri? {
        if (intent == null) return null
        val mime = intent.type.orEmpty()
        val data = intent.data
        val isPdf = mime.equals("application/pdf", ignoreCase = true) ||
            data?.toString()?.lowercase()?.endsWith(".pdf") == true
        if (!isPdf) return null
        return when (intent.action) {
            Intent.ACTION_VIEW -> data
            Intent.ACTION_SEND -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
            } else {
                intent.getParcelableExtra(Intent.EXTRA_STREAM)
            }
            else -> null
        }
    }

    private fun extractIncomingMediaUri(intent: Intent?): Uri? {
        if (intent == null || intent.action != Intent.ACTION_VIEW) return null
        if (intent.type?.startsWith("image/", ignoreCase = true) == true) return null
        val uri = intent.data ?: return null
        if (uri.scheme.equals("file", ignoreCase = true)) {
            val path = uri.path ?: return null
            val canonical = runCatching { File(path).canonicalPath }.getOrNull() ?: return null
            val appDataDir = runCatching { applicationInfo.dataDir?.let { File(it).canonicalPath } }.getOrNull()
            if (appDataDir != null && (canonical == appDataDir || canonical.startsWith("$appDataDir/"))) {
                return null
            }
            if (canonical.startsWith("/data/data/") || canonical.startsWith("/data/user/")) {
                return null
            }
        }
        return uri
    }
}
