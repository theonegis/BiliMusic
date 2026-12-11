package cn.tzy.bilimusic

import android.content.Context
import android.graphics.Color
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Gravity
import android.view.View
import android.view.TextureView
import android.widget.FrameLayout
import android.widget.TextView
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.common.StandardMessageCodec
import io.flutter.plugin.platform.PlatformView
import io.flutter.plugin.platform.PlatformViewFactory
import kotlin.math.abs
import kotlin.math.roundToInt

@UnstableApi
internal class MusicVideoFactory(
    private val audio: BiliMusicPlayer,
    private val messenger: BinaryMessenger,
) :
    PlatformViewFactory(StandardMessageCodec.INSTANCE) {
    override fun create(context: Context, viewId: Int, args: Any?): PlatformView {
        val arguments = args as? Map<*, *>
        return MusicVideoView(
            context, audio, MethodChannel(messenger, "bilimusic/video/$viewId"),
            arguments?.get("bvid") as? String ?: "",
            (arguments?.get("cid") as? Number)?.toLong() ?: 0L,
            arguments?.get("loading") as? String ?: "正在加载视频…",
            arguments?.get("retry") as? String ?: "视频暂时无法播放，点按重试",
        )
    }
}

@UnstableApi
private class MusicVideoView(
    context: Context,
    private val audio: BiliMusicPlayer,
    private val sizeChannel: MethodChannel,
    private val bvid: String,
    private val cid: Long,
    private val loadingLabel: String,
    private val retryLabel: String,
) : PlatformView {
    private val main = Handler(Looper.getMainLooper())
    private val surface = TextureView(context)
    private val message = TextView(context).apply {
        text = loadingLabel
        gravity = Gravity.CENTER
        setTextColor(Color.WHITE)
    }
    private val root = FrameLayout(context).apply {
        setBackgroundColor(Color.BLACK)
        addView(surface, FrameLayout.LayoutParams(1, 1, Gravity.CENTER))
        addView(message, FrameLayout.LayoutParams(-1, -1))
    }
    private var aspect: Float? = null
    private var disposed = false
    private var needsSeek = true
    private var renderedFrame = false
    private var bufferingSince: Long? = null
    private var video: ExoPlayer? = null
    private val sync = object : Runnable {
        override fun run() {
            syncToAudio()
            main.postDelayed(this, 150)
        }
    }

    init {
        sizeChannel.setMethodCallHandler { call, result ->
            when (call.method) {
                "getAspectRatio" -> result.success(aspect?.toDouble())
                "retryIfNeeded" -> result.success(retryIfNeeded())
                else -> result.notImplemented()
            }
        }
        root.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> fit() }
        message.setOnClickListener { retryIfNeeded() }
        load()
    }

    override fun getView(): View = root

    override fun dispose() {
        disposed = true
        sizeChannel.setMethodCallHandler(null)
        stop()
    }

    private fun load() {
        renderedFrame = false
        bufferingSince = null
        message.isClickable = false
        message.text = loadingLabel
        message.visibility = View.VISIBLE
        audio.videoStream(bvid, cid) { result ->
            if (disposed) return@videoStream
            val data = result.optJSONObject("data")
            val url = data?.optString("url").orEmpty()
            if (!result.optBoolean("ok") || url.isEmpty()) {
                fail()
                return@videoStream
            }
            val headers = data?.optJSONObject("headers")
            val http = DefaultHttpDataSource.Factory().setDefaultRequestProperties(
                headers?.keys()?.asSequence()?.associateWith { headers.getString(it) }.orEmpty(),
            )
            val picture = ExoPlayer.Builder(root.context).build()
            video = picture
            picture.trackSelectionParameters = picture.trackSelectionParameters.buildUpon()
                .setTrackTypeDisabled(C.TRACK_TYPE_AUDIO, true)
                .build()
            picture.volume = 0f
            picture.setVideoTextureView(surface)
            picture.addListener(object : Player.Listener {
                override fun onVideoSizeChanged(videoSize: VideoSize) {
                    if (disposed || video !== picture || videoSize.height <= 0) return
                    val ratio = videoSize.width * videoSize.pixelWidthHeightRatio / videoSize.height
                    if (!ratio.isFinite() || ratio <= 0 || ratio == aspect) return
                    aspect = ratio
                    fit()
                    sizeChannel.invokeMethod("aspectRatioChanged", ratio.toDouble())
                }

                override fun onRenderedFirstFrame() {
                    if (video !== picture) return
                    renderedFrame = true
                    message.visibility = View.GONE
                }
                override fun onPlayerError(error: PlaybackException) { main.post { if (video === picture) fail() } }
            })
            val item = MediaItem.fromUri(url)
            val position = audio.videoPosition(bvid, cid)?.first ?: 0
            picture.setMediaSource(ProgressiveMediaSource.Factory(http).createMediaSource(item), position)
            needsSeek = true
            picture.prepare()
            main.post(sync)
        }
    }

    private fun syncToAudio() {
        val picture = video ?: return
        val (position, playing) = audio.videoPosition(bvid, cid) ?: run {
            picture.pause()
            return
        }
        if (!root.isShown) {
            picture.pause()
            needsSeek = true
            return
        }
        if (picture.playbackState == Player.STATE_READY) {
            val tolerance = if (playing) 400L else 120L
            if (needsSeek || abs(picture.currentPosition - position) > tolerance) picture.seekTo(position)
            needsSeek = false
        }
        picture.playWhenReady = playing
        val buffering = playing && picture.playbackState == Player.STATE_BUFFERING
        val now = SystemClock.elapsedRealtime()
        bufferingSince = if (buffering) bufferingSince ?: now else null
        val stalled = bufferingSince?.let { now - it >= 350 } == true
        message.visibility = if (!renderedFrame || stalled) View.VISIBLE else View.GONE
    }

    private fun retryIfNeeded(): Boolean {
        if (disposed || video != null || !message.isClickable) return false
        load()
        return true
    }

    private fun fit() {
        val ratio = aspect ?: return
        if (root.width <= 0 || root.height <= 0) return
        val width = minOf(root.width, (root.height * ratio).roundToInt().coerceAtLeast(1))
        val height = minOf(root.height, (width / ratio).roundToInt().coerceAtLeast(1))
        val layout = surface.layoutParams as FrameLayout.LayoutParams
        if (layout.width == width && layout.height == height) return
        surface.layoutParams = FrameLayout.LayoutParams(width, height, Gravity.CENTER)
    }

    private fun fail() {
        stop()
        message.text = retryLabel
        message.isClickable = true
        message.visibility = View.VISIBLE
    }

    private fun stop() {
        main.removeCallbacks(sync)
        video?.release()
        video = null
    }
}
