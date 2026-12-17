package cn.fwpt.pinshot.mobile

import android.app.PictureInPictureParams
import android.content.Intent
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
import cn.fwpt.pinshot.mobile.core.HardwareShortcutAction
import cn.fwpt.pinshot.mobile.core.PlayerPreferencesStore
import cn.fwpt.pinshot.mobile.ui.PinShotMobileApp

class MainActivity : ComponentActivity() {
    private var incomingMediaUri by mutableStateOf<Uri?>(null)
    private var shortcutEventCounter by mutableStateOf(0)
    private var latestShortcutAction by mutableStateOf<HardwareShortcutAction?>(null)
    private var latestPercentJump by mutableStateOf<Int?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        incomingMediaUri = extractIncomingMediaUri(intent)
        setContent {
            PinShotMobileApp(
                initialMediaUri = incomingMediaUri,
                shortcutTick = shortcutEventCounter,
                shortcutAction = latestShortcutAction,
                percentJump = latestPercentJump,
                onEnterPip = { requestPipMode() }
            )
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        extractIncomingMediaUri(intent)?.let { incomingMediaUri = it }
    }

    fun requestPipMode(): Boolean {
        return runCatching {
            val builder = PictureInPictureParams.Builder()
                .setAspectRatio(Rational(16, 9))
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                builder.setAutoEnterEnabled(false)
            }
            enterPictureInPictureMode(builder.build())
            true
        }.getOrDefault(false)
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (event != null) {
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

    private fun extractIncomingMediaUri(intent: Intent?): Uri? {
        if (intent == null) return null
        return if (intent.action == Intent.ACTION_VIEW) intent.data else null
    }
}
