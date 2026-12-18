package cn.fwpt.pinshot.mobile.core

import android.content.Context
import android.content.SharedPreferences
import android.os.Build
import cn.fwpt.pinshot.mobile.BuildConfig
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import java.util.Locale
import java.util.UUID
import java.util.concurrent.TimeUnit

/**
 * Lightweight, non-blocking FWPT platform fleet telemetry reporter for PinShot Android.
 *
 * Sends minimal anonymous device check-ins (appKey, random persisted anonymous UUID, version,
 * generic device model, OS, arch, locale) to https://fwpt.cn/api/v1/inquiry/device-ping.
 * Respects user opt-out preference, rate-limits pings to at most once every 30 minutes,
 * never collects personal data, and silently ignores all network failures.
 */
object FwptTelemetryService {
    const val DEFAULT_PING_URL = "https://fwpt.cn/api/v1/inquiry/device-ping"
    const val PREFS_NAME = "pinshot_mobile_v1"
    const val KEY_ANON_DEVICE_ID = "fwpt_telemetry_anon_device_id_v1"
    const val KEY_OPT_OUT = "fwpt_telemetry_opt_out_v1"
    const val KEY_LAST_PING_AT = "fwpt_telemetry_last_ping_at_v1"
    private const val MIN_PING_INTERVAL_MS = 30L * 60L * 1000L

    private val httpClient: OkHttpClient by lazy {
        OkHttpClient.Builder()
            .connectTimeout(4, TimeUnit.SECONDS)
            .readTimeout(6, TimeUnit.SECONDS)
            .writeTimeout(6, TimeUnit.SECONDS)
            .callTimeout(8, TimeUnit.SECONDS)
            .retryOnConnectionFailure(false)
            .build()
    }

    fun isOptedOut(prefs: SharedPreferences): Boolean {
        return prefs.getBoolean(KEY_OPT_OUT, false)
    }

    fun setOptOut(prefs: SharedPreferences, optedOut: Boolean) {
        prefs.edit().putBoolean(KEY_OPT_OUT, optedOut).apply()
    }

    fun getOrCreateAnonymousDeviceId(prefs: SharedPreferences): String {
        val existing = prefs.getString(KEY_ANON_DEVICE_ID, "")?.trim().orEmpty()
        if (existing.length in 12..64 && existing.all { it.isLetterOrDigit() || it == '_' || it == '-' }) {
            return existing
        }
        val generated = generateAnonymousDeviceId()
        prefs.edit().putString(KEY_ANON_DEVICE_ID, generated).apply()
        return generated
    }

    fun generateAnonymousDeviceId(): String {
        return UUID.randomUUID().toString().replace("-", "").lowercase(Locale.ROOT)
    }

    fun buildPingPayloadJson(
        deviceId: String,
        appVersion: String,
        osVersion: String,
        arch: String,
        channel: String,
        deviceName: String,
        deviceModel: String,
        locale: String
    ): String {
        return JSONObject().apply {
            put("appKey", "pinshot")
            put("deviceId", deviceId)
            put("appVersion", appVersion.trim().take(40))
            put("os", "android")
            put("osVersion", osVersion.trim().take(48))
            put("arch", arch.trim().lowercase(Locale.ROOT).take(24))
            put("channel", channel.trim().lowercase(Locale.ROOT).take(32))
            put("deviceName", deviceName.trim().take(64))
            put("deviceModel", deviceModel.trim().take(64))
            put("locale", locale.trim().take(24))
        }.toString()
    }

    suspend fun pingOnStartupIfAllowed(
        context: Context,
        endpointUrl: String = DEFAULT_PING_URL,
        force: Boolean = false
    ): Boolean = withContext(Dispatchers.IO) {
        runCatching {
            val prefs = context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            if (isOptedOut(prefs)) {
                return@runCatching false
            }
            val now = System.currentTimeMillis()
            val lastPingAt = prefs.getLong(KEY_LAST_PING_AT, 0L)
            if (!force && lastPingAt > 0L && now - lastPingAt < MIN_PING_INTERVAL_MS) {
                return@runCatching false
            }

            val anonId = getOrCreateAnonymousDeviceId(prefs)
            val manufacturer = (Build.MANUFACTURER ?: "").trim()
            val model = (Build.MODEL ?: "Android").trim()
            val genericName = listOf("Android", manufacturer, model)
                .filter { it.isNotEmpty() }
                .distinct()
                .joinToString(" ")
                .take(64)
            val arch = Build.SUPPORTED_ABIS?.firstOrNull()?.takeIf { it.isNotBlank() } ?: "arm64-v8a"
            val osVersion = "Android ${Build.VERSION.RELEASE ?: Build.VERSION.SDK_INT}"
            val channel = if (BuildConfig.IS_PLAY_STORE) "android-play" else "android-direct"
            val locale = Locale.getDefault().toLanguageTag().ifBlank { "en" }

            val payload = buildPingPayloadJson(
                deviceId = anonId,
                appVersion = BuildConfig.VERSION_NAME,
                osVersion = osVersion,
                arch = arch,
                channel = channel,
                deviceName = genericName,
                deviceModel = model,
                locale = locale
            )
            val req = Request.Builder()
                .url(endpointUrl)
                .header("User-Agent", "PinShot-Android/${BuildConfig.VERSION_NAME}")
                .post(payload.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()

            httpClient.newCall(req).execute().use { resp ->
                if (resp.isSuccessful) {
                    prefs.edit().putLong(KEY_LAST_PING_AT, now).apply()
                    true
                } else {
                    false
                }
            }
        }.getOrDefault(false)
    }
}
