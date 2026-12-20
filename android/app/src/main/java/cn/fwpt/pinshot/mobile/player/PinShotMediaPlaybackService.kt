package cn.fwpt.pinshot.mobile.player

import android.os.Process
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService

/**
 * Foreground Media3 MediaSessionService for background audio playback,
 * lock-screen controls, notification playback controls, and Bluetooth headset media buttons.
 * Enforces strict caller UID authorization so untrusted apps cannot inject arbitrary media URIs.
 */
@OptIn(UnstableApi::class)
class PinShotMediaPlaybackService : MediaSessionService() {
    companion object {
        @Volatile
        private var sharedPlayer: ExoPlayer? = null

        fun attachSharedPlayer(player: ExoPlayer) {
            sharedPlayer = player
        }

        fun detachSharedPlayer(player: ExoPlayer) {
            if (sharedPlayer === player) {
                sharedPlayer = null
            }
        }
    }

    private var mediaSession: MediaSession? = null
    private var ownsPlayer: Boolean = false

    private val sessionCallback = object : MediaSession.Callback {
        override fun onConnect(
            session: MediaSession,
            controller: MediaSession.ControllerInfo
        ): MediaSession.ConnectionResult {
            if (controller.uid == Process.myUid()) {
                return super.onConnect(session, controller)
            }
            // External SystemUI / Bluetooth controllers receive playback transport controls only
            val limitedPlayerCommands = Player.Commands.Builder()
                .addAll(
                    Player.COMMAND_PLAY_PAUSE,
                    Player.COMMAND_STOP,
                    Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
                    Player.COMMAND_SEEK_BACK,
                    Player.COMMAND_SEEK_FORWARD,
                    Player.COMMAND_SEEK_TO_NEXT,
                    Player.COMMAND_SEEK_TO_PREVIOUS,
                    Player.COMMAND_GET_CURRENT_MEDIA_ITEM,
                    Player.COMMAND_GET_METADATA
                )
                .build()
            return MediaSession.ConnectionResult.AcceptedResultBuilder(session)
                .setAvailablePlayerCommands(limitedPlayerCommands)
                .build()
        }
    }

    override fun onCreate() {
        super.onCreate()
        val existing = sharedPlayer
        val player = if (existing != null) {
            ownsPlayer = false
            existing
        } else {
            ownsPlayer = true
            val renderersFactory = DefaultRenderersFactory(this)
                .setExtensionRendererMode(DefaultRenderersFactory.EXTENSION_RENDERER_MODE_PREFER)
                .setEnableDecoderFallback(true)

            val audioAttrs = AudioAttributes.Builder()
                .setUsage(C.USAGE_MEDIA)
                .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
                .build()

            ExoPlayer.Builder(this, renderersFactory)
                .setAudioAttributes(audioAttrs, /* handleAudioFocus= */ true)
                .setHandleAudioBecomingNoisy(true)
                .build()
        }

        mediaSession = MediaSession.Builder(this, player)
            .setId("pinshot_media_playback_service")
            .setCallback(sessionCallback)
            .build()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? {
        return mediaSession
    }

    override fun onDestroy() {
        mediaSession?.run {
            if (ownsPlayer) {
                player.release()
            }
            release()
            mediaSession = null
        }
        super.onDestroy()
    }
}
