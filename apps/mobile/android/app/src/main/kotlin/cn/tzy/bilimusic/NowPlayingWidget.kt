package cn.tzy.bilimusic

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.View
import android.widget.RemoteViews
import org.json.JSONObject

internal data class NowPlayingWidgetState(
    val trackId: String? = null,
    val title: String = "",
    val artist: String = "",
    val status: String = "empty",
    val updatedAtMs: Long = 0,
) {
    val active: Boolean
        get() = status == "playing" || status == "buffering"

    val expired: Boolean
        get() = active && System.currentTimeMillis() - updatedAtMs >= 10 * 60 * 1000L

    fun sameSelection(other: NowPlayingWidgetState): Boolean =
        trackId == other.trackId && title == other.title && artist == other.artist && status == other.status

    fun encode(): String = JSONObject()
        .put("version", 1)
        .put("track_id", trackId ?: JSONObject.NULL)
        .put("title", title)
        .put("artist", artist)
        .put("status", status)
        .put("updated_at_ms", updatedAtMs)
        .toString()

    companion object {
        fun current(track: JSONObject?, status: String): NowPlayingWidgetState {
            val bvid = track?.optString("bvid").orEmpty()
            val cid = track?.optLong("cid") ?: 0
            if (track == null || bvid.isBlank() || cid <= 0) return NowPlayingWidgetState()
            return NowPlayingWidgetState(
                trackId = "$bvid:$cid",
                title = track.optString("title").takeCodePoints(160),
                artist = track.optString("artist").takeCodePoints(100),
                status = if (status == "playing" || status == "buffering") status else "paused",
                updatedAtMs = System.currentTimeMillis(),
            )
        }

        fun decode(encoded: String?): NowPlayingWidgetState {
            if (encoded == null) return NowPlayingWidgetState()
            return try {
                val data = JSONObject(encoded)
                val id = data.optString("track_id")
                val status = data.optString("status")
                if (data.optInt("version") != 1 || data.isNull("track_id") || id.isBlank() ||
                    status !in setOf("playing", "buffering", "paused")
                ) NowPlayingWidgetState() else NowPlayingWidgetState(
                    trackId = id,
                    title = data.optString("title"),
                    artist = data.optString("artist"),
                    status = status,
                    updatedAtMs = data.optLong("updated_at_ms"),
                )
            } catch (_: org.json.JSONException) {
                NowPlayingWidgetState()
            }
        }

        private fun String.takeCodePoints(limit: Int): String =
            substring(0, offsetByCodePoints(0, codePointCount(0, length).coerceAtMost(limit)))
    }
}

class NowPlayingWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val state = loadState(context)
        ids.forEach { render(context, manager, it, manager.getAppWidgetOptions(it), state) }
    }

    override fun onAppWidgetOptionsChanged(
        context: Context,
        manager: AppWidgetManager,
        id: Int,
        options: Bundle,
    ) {
        render(context, manager, id, options, loadState(context))
    }

    companion object {
        internal const val PLAY = "cn.tzy.bilimusic.widget.PLAY"
        internal const val PAUSE = "cn.tzy.bilimusic.widget.PAUSE"
        private const val STORAGE = "now_playing_widget"
        private const val KEY = "bilimusic.widget.now-playing.v1"

        private fun preferences(context: Context) =
            context.getSharedPreferences(STORAGE, Context.MODE_PRIVATE)

        internal fun loadState(context: Context): NowPlayingWidgetState =
            NowPlayingWidgetState.decode(preferences(context).getString(KEY, null))

        internal fun publish(context: Context, state: NowPlayingWidgetState, refresh: Boolean) {
            preferences(context).edit().putString(KEY, state.encode()).apply()
            if (!refresh) return
            val manager = AppWidgetManager.getInstance(context)
            val component = ComponentName(context, NowPlayingWidget::class.java)
            manager.getAppWidgetIds(component).forEach {
                render(context, manager, it, manager.getAppWidgetOptions(it), state)
            }
        }

        private fun render(
            context: Context,
            manager: AppWidgetManager,
            id: Int,
            options: Bundle,
            state: NowPlayingWidgetState,
        ) {
            val hasTrack = state.trackId != null
            val active = state.active && !state.expired
            val view = RemoteViews(context.packageName, R.layout.now_playing_widget)
            val label = when {
                !hasTrack -> R.string.widget_empty_status
                active && state.status == "buffering" -> R.string.widget_buffering
                active -> R.string.widget_playing
                else -> R.string.widget_paused
            }
            view.setTextViewText(R.id.widget_status, context.getString(label))
            view.setTextViewText(
                R.id.widget_title,
                state.title.ifBlank { context.getString(R.string.widget_app_name) },
            )
            view.setTextViewText(
                R.id.widget_artist,
                state.artist.ifBlank { context.getString(if (hasTrack) R.string.widget_open_player else R.string.widget_empty_hint) },
            )
            val width = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH)
            view.setViewVisibility(R.id.widget_art, if (width in 1..199) View.GONE else View.VISIBLE)
            view.setViewVisibility(R.id.widget_control, if (hasTrack) View.VISIBLE else View.GONE)
            view.setOnClickPendingIntent(R.id.widget_panel, openApp(context, id, hasTrack))
            if (hasTrack) {
                val icon = if (active) R.drawable.widget_pause else R.drawable.widget_play
                val actionLabel = context.getString(if (active) R.string.widget_pause_action else R.string.widget_play_action)
                view.setImageViewResource(R.id.widget_control, icon)
                view.setContentDescription(R.id.widget_control, actionLabel)
                val action = if (active) PAUSE else PLAY
                val intent = Intent(context, PlaybackService::class.java).setAction(action)
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
                val pending = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    PendingIntent.getForegroundService(context, id, intent, flags)
                } else {
                    PendingIntent.getService(context, id, intent, flags)
                }
                view.setOnClickPendingIntent(R.id.widget_control, pending)
            }
            manager.updateAppWidget(id, view)
        }

        private fun openApp(context: Context, id: Int, hasTrack: Boolean): PendingIntent {
            val uri = Uri.parse(if (hasTrack) "bilimusic://app/playing" else "bilimusic://app/")
            val intent = Intent(Intent.ACTION_VIEW, uri, context, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            return PendingIntent.getActivity(
                context, id, intent,
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
        }
    }
}
