package cn.tzy.bilimusic

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.IBinder
import androidx.media3.common.util.UnstableApi

@UnstableApi
class PlaybackService : Service() {
    companion object {
        private const val CHANNEL = "bilimusic-playback"
        private const val NOTIFICATION = 130
    }

    private lateinit var player: BiliMusicPlayer
    private lateinit var session: MediaSession
    private lateinit var notifications: NotificationManager
    private var lastNotification: Pair<String, String>? = null
    private var lastMetadata: Triple<String, String, Long>? = null

    override fun onCreate() {
        super.onCreate()
        player = BiliMusicPlayer.get(applicationContext)
        player.service = this
        notifications = getSystemService(NotificationManager::class.java)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            notifications.createNotificationChannel(
                NotificationChannel(CHANNEL, "BiliMusic 播放", NotificationManager.IMPORTANCE_LOW),
            )
        }
        session = MediaSession(this, "BiliMusic").apply {
            setSessionActivity(openApp())
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() = player.systemAction("play")
                override fun onPause() = player.systemAction("pause")
                override fun onSkipToNext() = player.systemAction("next")
                override fun onSkipToPrevious() = player.systemAction("previous")
                override fun onSeekTo(pos: Long) = player.systemAction("seek", pos)
                override fun onStop() = player.systemAction("stop")
            })
            isActive = true
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        startForeground(NOTIFICATION, notification())
        val op = intent?.action
        when (op) {
            NowPlayingWidget.PLAY -> player.widgetAction(play = true) { stopSelfResult(startId) }
            NowPlayingWidget.PAUSE -> player.widgetAction(play = false) { stopSelfResult(startId) }
            "next", "previous", "toggle", "stop" -> player.systemAction(op)
        }
        update(includeMetadata = true)
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        player.service = null
        if (player.active) player.systemAction("pause")
        session.release()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    fun update(includeMetadata: Boolean) {
        val track = player.track
        val title = track?.optString("title") ?: "BiliMusic"
        val artist = track?.optString("artist") ?: ""
        val metadata = Triple(title, artist, track?.optLong("duration_ms") ?: 0)
        if (includeMetadata || metadata != lastMetadata) {
            lastMetadata = metadata
            session.setMetadata(MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, metadata.third)
                .build())
        }
        val state = when (player.state) {
            "playing" -> PlaybackState.STATE_PLAYING
            "buffering" -> PlaybackState.STATE_BUFFERING
            "error" -> PlaybackState.STATE_ERROR
            else -> PlaybackState.STATE_PAUSED
        }
        session.setPlaybackState(PlaybackState.Builder()
            .setActions(
                PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_PLAY or
                    PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_SKIP_TO_PREVIOUS or
                    PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SEEK_TO or
                    PlaybackState.ACTION_STOP,
            )
            .setState(state, player.positionMs, if (state == PlaybackState.STATE_PLAYING) 1f else 0f)
            .build())
        val notification = title to player.state
        if (notification != lastNotification) {
            lastNotification = notification
            notifications.notify(NOTIFICATION, notification())
        }
    }

    private fun openApp(): PendingIntent = PendingIntent.getActivity(
        this, 50,
        Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private fun action(operation: String, icon: Int, label: String, code: Int): Notification.Action =
        Notification.Action.Builder(
            android.graphics.drawable.Icon.createWithResource(this, icon), label,
            PendingIntent.getService(
                this, code, Intent(this, PlaybackService::class.java).setAction(operation),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            ),
        ).build()

    @Suppress("DEPRECATION")
    private fun notification(): Notification {
        val track = player.track
        val isPlaying = player.active
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL)
        } else Notification.Builder(this)
        return builder
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(track?.optString("title") ?: "BiliMusic")
            .setContentText(track?.optString("artist") ?: "音乐播放")
            .setContentIntent(openApp())
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOnlyAlertOnce(true)
            .setOngoing(isPlaying)
            .addAction(action("previous", android.R.drawable.ic_media_previous, "上一首", 51))
            .addAction(action("toggle", if (isPlaying) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play, if (isPlaying) "暂停" else "播放", 52))
            .addAction(action("next", android.R.drawable.ic_media_next, "下一首", 53))
            .addAction(action("stop", android.R.drawable.ic_menu_close_clear_cancel, "结束播放", 54))
            .setStyle(Notification.MediaStyle()
                .setMediaSession(session.sessionToken)
                .setShowActionsInCompactView(0, 1, 2))
            .build()
    }
}
