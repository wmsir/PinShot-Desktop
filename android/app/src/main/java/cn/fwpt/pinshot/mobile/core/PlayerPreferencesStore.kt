package cn.fwpt.pinshot.mobile.core

import android.content.SharedPreferences
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.min

enum class SwipeGestureAction(val label: String) {
    BRIGHTNESS("屏幕亮度"),
    VOLUME("媒体音量 (最高200%)"),
    DISABLED("关闭手势")
}

enum class MobileRepeatMode(val label: String) {
    LIST("列表循环"),
    ONE("单曲 / 单集循环"),
    SHUFFLE("随机播放"),
    OFF("顺序播完停");

    fun next(): MobileRepeatMode = entries[(ordinal + 1) % entries.size]
}

enum class MobileAspectMode(val label: String) {
    FIT("原始自适应"),
    ZOOM("铺满裁切"),
    FILL("全屏拉伸"),
    FIXED_WIDTH("宽屏对齐");

    fun next(): MobileAspectMode = entries[(ordinal + 1) % entries.size]
}

enum class MobileOrientationMode(val label: String) {
    AUTO("跟随系统"),
    LANDSCAPE("锁定横屏"),
    PORTRAIT("锁定竖屏");

    fun next(): MobileOrientationMode = entries[(ordinal + 1) % entries.size]
}

enum class MobileEqPreset(val label: String, val bandGainsDb: List<Int>) {
    FLAT("原声直出", listOf(0, 0, 0, 0, 0)),
    VOICE_STUDY("人声精听", listOf(-4, 0, 5, 4, 1)),
    CINEMA_BASS("影院低音", listOf(5, 2, 0, 2, 3)),
    POP("流行音乐", listOf(2, 1, 2, 3, 2)),
    CLASSICAL("古典交响", listOf(3, 1, 0, 2, 4)),
    ROCK("摇滚现场", listOf(5, 1, -1, 3, 5)),
    ACOUSTIC("民谣原声", listOf(2, 3, 2, 3, 2)),
    LATE_NIGHT("深夜护耳", listOf(-5, 1, 4, 2, -2));

    fun next(): MobileEqPreset = entries[(ordinal + 1) % entries.size]
}

enum class HardwareShortcutAction(val label: String, val keyHint: String) {
    PLAY_PAUSE("播放 / 暂停", "Space / K"),
    SEEK_BACK_SHORT("快退（短跨步）", "←"),
    SEEK_FWD_SHORT("快进（短跨步）", "→"),
    SEEK_BACK_FINE("微退 1 秒", "Shift + ←"),
    SEEK_FWD_FINE("微进 1 秒", "Shift + →"),
    SEEK_BACK_LONG("快退 30 秒", "Ctrl + ← / J"),
    SEEK_FWD_LONG("快进 30 秒", "Ctrl + → / L"),
    FRAME_PREV("逐帧后退 -1F", ","),
    FRAME_NEXT("逐帧前进 +1F", "."),
    SPEED_RESET("恢复 1.0× 原速", "Z"),
    SPEED_DOWN("精细减速 -0.1×", "X / ["),
    SPEED_UP("精细加速 +0.1×", "C / ]"),
    VOL_UP("音量增大 +5%", "↑"),
    VOL_DOWN("音量减小 -5%", "↓"),
    MUTE("静音切换", "M"),
    TOGGLE_SUBTITLE("切换字幕模式", "S"),
    AB_MARK_A("设定 A 点", "A"),
    AB_MARK_B("设定 B 点复读", "B"),
    CYCLE_REPEAT("切换循环模式", "R"),
    CYCLE_ASPECT("切换画面比例", "V"),
    ENTER_PIP("进入画中画", "P"),
    PREV_TRACK("上一集 / 上一曲", "PageUp"),
    NEXT_TRACK("下一集 / 下一曲", "PageDown")
}

data class MobilePlayerPreferences(
    val doubleTapSeekSec: Int = 10,
    val longPressSpeed: Float = 2.0f,
    val leftSwipeAction: SwipeGestureAction = SwipeGestureAction.BRIGHTNESS,
    val rightSwipeAction: SwipeGestureAction = SwipeGestureAction.VOLUME,
    val seekSensitivity: Float = 1.0f,
    val autoResume: Boolean = true,
    val autoPlayNext: Boolean = true,
    val skipIntroSec: Int = 0,
    val skipOutroSec: Int = 0,
    val repeatMode: MobileRepeatMode = MobileRepeatMode.LIST,
    val sleepTimerMinutes: Int = 0, // 0=off, -1=end of track, >0=minutes
    val backgroundAudioEnabled: Boolean = true,
    val keepScreenOn: Boolean = true,
    val preservePitch: Boolean = true,
    val maxVolumePercent: Int = 200,
    val subtitleFontSizeSp: Int = 17,
    val subtitleBgAlpha: Float = 0.75f,
    val pauseOnWordLookup: Boolean = true,
    val autoSpeakOnWordLookup: Boolean = false,
    val aspectMode: MobileAspectMode = MobileAspectMode.FIT,
    val orientationMode: MobileOrientationMode = MobileOrientationMode.AUTO,
    val eqPreset: MobileEqPreset = MobileEqPreset.FLAT,
    val showSyncedLyricsInAudio: Boolean = true
)

object PlayerPreferencesStore {
    private const val PREF_KEY = "pinshot_mobile_player_prefs_v1"

    fun load(prefs: SharedPreferences): MobilePlayerPreferences {
        val raw = prefs.getString(PREF_KEY, "") ?: ""
        if (raw.isBlank()) return MobilePlayerPreferences()
        return runCatching {
            val o = JSONObject(raw)
            fun safeFloat(key: String, def: Float, lo: Float, hi: Float): Float {
                val v = o.optDouble(key, def.toDouble())
                return (if (v.isFinite()) v.toFloat() else def).coerceIn(lo, hi)
            }
            MobilePlayerPreferences(
                doubleTapSeekSec = o.optInt("doubleTapSeekSec", 10).coerceIn(3, 60),
                longPressSpeed = safeFloat("longPressSpeed", 2.0f, 1.25f, 3.0f),
                leftSwipeAction = runCatching { SwipeGestureAction.valueOf(o.optString("leftSwipeAction")) }
                    .getOrDefault(SwipeGestureAction.BRIGHTNESS),
                rightSwipeAction = runCatching { SwipeGestureAction.valueOf(o.optString("rightSwipeAction")) }
                    .getOrDefault(SwipeGestureAction.VOLUME),
                seekSensitivity = safeFloat("seekSensitivity", 1.0f, 0.4f, 2.0f),
                autoResume = o.optBoolean("autoResume", true),
                autoPlayNext = o.optBoolean("autoPlayNext", true),
                skipIntroSec = o.optInt("skipIntroSec", 0).coerceIn(0, 600),
                skipOutroSec = o.optInt("skipOutroSec", 0).coerceIn(0, 600),
                repeatMode = runCatching { MobileRepeatMode.valueOf(o.optString("repeatMode")) }
                    .getOrDefault(MobileRepeatMode.LIST),
                // Sleep timer is transient per session and must reset cleanly on cold start
                sleepTimerMinutes = 0,
                backgroundAudioEnabled = o.optBoolean("backgroundAudioEnabled", true),
                keepScreenOn = o.optBoolean("keepScreenOn", true),
                preservePitch = o.optBoolean("preservePitch", true),
                maxVolumePercent = o.optInt("maxVolumePercent", 200).coerceIn(100, 200),
                subtitleFontSizeSp = o.optInt("subtitleFontSizeSp", 17).coerceIn(12, 34),
                subtitleBgAlpha = safeFloat("subtitleBgAlpha", 0.75f, 0f, 1f),
                pauseOnWordLookup = o.optBoolean("pauseOnWordLookup", true),
                autoSpeakOnWordLookup = o.optBoolean("autoSpeakOnWordLookup", false),
                aspectMode = runCatching { MobileAspectMode.valueOf(o.optString("aspectMode")) }
                    .getOrDefault(MobileAspectMode.FIT),
                orientationMode = runCatching { MobileOrientationMode.valueOf(o.optString("orientationMode")) }
                    .getOrDefault(MobileOrientationMode.AUTO),
                eqPreset = runCatching { MobileEqPreset.valueOf(o.optString("eqPreset")) }
                    .getOrDefault(MobileEqPreset.FLAT),
                showSyncedLyricsInAudio = o.optBoolean("showSyncedLyricsInAudio", true)
            )
        }.getOrDefault(MobilePlayerPreferences())
    }

    fun save(prefs: SharedPreferences, value: MobilePlayerPreferences) {
        val json = JSONObject().apply {
            put("doubleTapSeekSec", value.doubleTapSeekSec)
            put("longPressSpeed", value.longPressSpeed.toDouble())
            put("leftSwipeAction", value.leftSwipeAction.name)
            put("rightSwipeAction", value.rightSwipeAction.name)
            put("seekSensitivity", value.seekSensitivity.toDouble())
            put("autoResume", value.autoResume)
            put("autoPlayNext", value.autoPlayNext)
            put("skipIntroSec", value.skipIntroSec)
            put("skipOutroSec", value.skipOutroSec)
            put("repeatMode", value.repeatMode.name)
            put("sleepTimerMinutes", value.sleepTimerMinutes)
            put("backgroundAudioEnabled", value.backgroundAudioEnabled)
            put("keepScreenOn", value.keepScreenOn)
            put("preservePitch", value.preservePitch)
            put("maxVolumePercent", value.maxVolumePercent)
            put("subtitleFontSizeSp", value.subtitleFontSizeSp)
            put("subtitleBgAlpha", value.subtitleBgAlpha.toDouble())
            put("pauseOnWordLookup", value.pauseOnWordLookup)
            put("autoSpeakOnWordLookup", value.autoSpeakOnWordLookup)
            put("aspectMode", value.aspectMode.name)
            put("orientationMode", value.orientationMode.name)
            put("eqPreset", value.eqPreset.name)
            put("showSyncedLyricsInAudio", value.showSyncedLyricsInAudio)
        }
        prefs.edit().putString(PREF_KEY, json.toString()).apply()
    }

    fun computeNextQueueIndex(
        currentIndex: Int,
        queueSize: Int,
        repeatMode: MobileRepeatMode,
        direction: Int,
        randomFloat: Float = kotlin.random.Random.nextFloat()
    ): Int? {
        if (queueSize <= 0) return null
        if (repeatMode == MobileRepeatMode.ONE && direction > 0) {
            return currentIndex.coerceIn(0, queueSize - 1)
        }
        if (repeatMode == MobileRepeatMode.SHUFFLE) {
            if (queueSize == 1) return 0
            var idx = (min(0.9999f, max(0f, randomFloat)) * queueSize).toInt()
            if (idx == currentIndex) idx = (idx + 1) % queueSize
            return idx
        }
        val next = currentIndex + direction
        if (next in 0 until queueSize) return next
        return if (repeatMode == MobileRepeatMode.LIST) {
            ((next % queueSize) + queueSize) % queueSize
        } else {
            null
        }
    }

    fun mapHardwareKey(
        keyName: String,
        ctrlPressed: Boolean = false,
        shiftPressed: Boolean = false
    ): HardwareShortcutAction? {
        return when (keyName.uppercase()) {
            "SPACE", "K", "MEDIA_PLAY_PAUSE" -> HardwareShortcutAction.PLAY_PAUSE
            "ARROW_LEFT", "DPAD_LEFT" -> when {
                ctrlPressed -> HardwareShortcutAction.SEEK_BACK_LONG
                shiftPressed -> HardwareShortcutAction.SEEK_BACK_FINE
                else -> HardwareShortcutAction.SEEK_BACK_SHORT
            }
            "ARROW_RIGHT", "DPAD_RIGHT" -> when {
                ctrlPressed -> HardwareShortcutAction.SEEK_FWD_LONG
                shiftPressed -> HardwareShortcutAction.SEEK_FWD_FINE
                else -> HardwareShortcutAction.SEEK_FWD_SHORT
            }
            "J" -> HardwareShortcutAction.SEEK_BACK_LONG
            "L" -> HardwareShortcutAction.SEEK_FWD_LONG
            "COMMA" -> HardwareShortcutAction.FRAME_PREV
            "PERIOD" -> HardwareShortcutAction.FRAME_NEXT
            "Z", "BACKSPACE" -> HardwareShortcutAction.SPEED_RESET
            "X", "LEFT_BRACKET" -> HardwareShortcutAction.SPEED_DOWN
            "C", "RIGHT_BRACKET" -> HardwareShortcutAction.SPEED_UP
            "ARROW_UP", "DPAD_UP" -> HardwareShortcutAction.VOL_UP
            "ARROW_DOWN", "DPAD_DOWN" -> HardwareShortcutAction.VOL_DOWN
            "M" -> HardwareShortcutAction.MUTE
            "S" -> HardwareShortcutAction.TOGGLE_SUBTITLE
            "A" -> HardwareShortcutAction.AB_MARK_A
            "B" -> HardwareShortcutAction.AB_MARK_B
            "R" -> HardwareShortcutAction.CYCLE_REPEAT
            "V" -> HardwareShortcutAction.CYCLE_ASPECT
            "P" -> HardwareShortcutAction.ENTER_PIP
            "PAGE_UP", "MEDIA_PREVIOUS" -> HardwareShortcutAction.PREV_TRACK
            "PAGE_DOWN", "MEDIA_NEXT" -> HardwareShortcutAction.NEXT_TRACK
            else -> null
        }
    }

    fun saveResumePosition(prefs: SharedPreferences, mediaId: String, positionMs: Long, durationMs: Long) {
        if (mediaId.isBlank() || durationMs <= 0L) return
        val key = "resume_pos_$mediaId"
        if (positionMs < 5_000L || positionMs > durationMs - 15_000L) {
            prefs.edit().remove(key).apply()
        } else {
            prefs.edit().putLong(key, positionMs).apply()
        }
    }

    fun getResumePosition(prefs: SharedPreferences, mediaId: String): Long {
        if (mediaId.isBlank()) return 0L
        return prefs.getLong("resume_pos_$mediaId", 0L)
    }
}
