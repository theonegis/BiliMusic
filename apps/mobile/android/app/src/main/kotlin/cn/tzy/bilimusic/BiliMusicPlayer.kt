package cn.tzy.bilimusic

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.HttpDataSource.InvalidResponseCodeException
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import java.io.File
import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

internal object NativeCore {
    init { System.loadLibrary("bilimusic_jni") }

    private external fun openNative(directory: ByteArray): ByteArray?
    private external fun callNative(request: ByteArray): ByteArray?
    private external fun restoreAccountNative(value: ByteArray): Boolean
    private external fun exportAccountNative(): ByteArray?

    fun open(directory: File): JSONObject = read(openNative(directory.path.encodeToByteArray()))
    fun call(request: JSONObject): JSONObject = read(callNative(request.toString().encodeToByteArray()))

    fun restoreAccount(vault: AccountVault): Boolean {
        val value = vault.read() ?: return false
        return try { restoreAccountNative(value) } finally { value.fill(0) }
    }

    fun saveAccount(vault: AccountVault): Boolean {
        val value = exportAccountNative() ?: return false
        return try { vault.save(value) } finally { value.fill(0) }
    }

    private fun read(response: ByteArray?): JSONObject =
        if (response == null) playbackError("Rust 播放服务没有响应")
        else try { JSONObject(response.decodeToString()) }
        catch (_: Exception) { playbackError("Rust 播放服务响应无效") }
}

internal fun playbackError(message: String): JSONObject =
    JSONObject().put("ok", false).put(
        "error", JSONObject().put("code", "playback").put("message", message),
    )

private class PlaybackStreamRecovery {
    enum class Action { RETRY, SKIP, STOP }

    var candidate = 0
        private set
    private var refreshed = false
    private var onlyUnsupported = true

    fun confirmProgress() {
        refreshed = false
        onlyUnsupported = true
    }

    fun afterFailure(httpStatus: Int?, networkFailure: Boolean, unsupported: Boolean): Action {
        if (networkFailure || httpStatus == 429) return Action.STOP
        if (!refreshed && httpStatus in listOf(401, 403, 404, 410)) {
            refreshed = true
            return Action.RETRY
        }
        onlyUnsupported = onlyUnsupported && unsupported
        if (candidate < 2) {
            candidate++
            return Action.RETRY
        }
        return if (onlyUnsupported) Action.SKIP else Action.STOP
    }

    fun shouldSkipSourceError(code: String): Boolean = when (code) {
        "permission", "not_found" -> true
        "no_audio" -> onlyUnsupported
        "no_audio_candidate" -> candidate > 0 && onlyUnsupported
        else -> false
    }
}

@UnstableApi
internal class BiliMusicPlayer private constructor(private val context: Context) {
    companion object {
        private var instance: BiliMusicPlayer? = null
        fun get(context: Context): BiliMusicPlayer =
            instance ?: BiliMusicPlayer(context.applicationContext).also { instance = it }
    }

    private val main = Handler(Looper.getMainLooper())
    private val store = Executors.newSingleThreadExecutor()
    private val network = Executors.newFixedThreadPool(3)
    private val cacheNetwork = Executors.newSingleThreadExecutor()
    private val accounts = Executors.newSingleThreadExecutor()
    private val accountVault = AccountVault(context)
    private var accountPersistent = false
    private var accountRestorePending = true
    private val ready = store.submit<JSONObject> {
        NativeCore.open(File(context.filesDir, "BiliMusic")).also { initialized ->
            if (initialized.optBoolean("ok")) restoreSavedAccount()
        }
    }
    private val player = ExoPlayer.Builder(context).build()
    private var snapshot = JSONObject()
    private var lastWidgetState: NowPlayingWidgetState? = null
    private var position = 0L
    private var lastPersisted = 0L
    private var eventSequence = 0L
    private var generation = 0
    private var loadedId: Long? = null
    private var recordedId: Long? = null
    private var wantsPlayback = false
    private var streamRecovery = PlaybackStreamRecovery()
    private var recoveryStartPosition: Long? = null
    private val failedIds = linkedSetOf<Long>()
    private var advancingAfterFailure = false
    private var pendingSelections = 0
    private var deferredUnavailable: DeferredUnavailable? = null
    private var deferredEndGeneration: Int? = null
    private var pauseRevision = 0
    private var status = "paused"
    private var quality = ""
    private var failure: String? = null
    private val events = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var callback: ((String) -> Unit)? = null
    var service: PlaybackService? = null

    private data class DeferredUnavailable(val generation: Int, val reason: String, val message: String)

    init {
        val attributes = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .build()
        player.setAudioAttributes(attributes, true)
        player.setHandleAudioBecomingNoisy(true)
        player.setWakeMode(C.WAKE_MODE_LOCAL)
        player.addListener(object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) {
                if (playbackState == Player.STATE_ENDED && isCurrentMedia()) {
                    advanceAfterEnd()
                }
            }

            override fun onEvents(player: Player, events: Player.Events) {
                if (isCurrentMedia()) updateStatus()
            }

            override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
                val interrupted = reason == Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_BECOMING_NOISY ||
                    reason == Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS
                if (interrupted && isCurrentMedia()) {
                    pauseRevision++
                    wantsPlayback = false
                    capturePosition()
                    saveProgress()
                }
            }

            override fun onPlayerError(error: PlaybackException) {
                if (isCurrentMedia()) retryStream(error)
            }
        })
        main.post(object : Runnable {
            override fun run() {
                if (status == "playing" && isCurrentMedia()) {
                    position = player.currentPosition
                    recoveryStartPosition?.let { start ->
                        if (position > start) {
                            streamRecovery.confirmProgress()
                            failedIds.clear()
                            recoveryStartPosition = null
                        }
                    }
                    if (kotlin.math.abs(position - lastPersisted) >= 4_000) saveProgress()
                    publish()
                }
                main.postDelayed(this, 500)
            }
        })
    }

    fun connect(messenger: MobileFlutterApi) {
        callback = { event ->
            events.launch { runCatching { messenger.playbackChanged(event) } }
        }
    }

    fun disconnect() {
        callback = null
        saveProgress()
    }

    fun call(request: String, reply: (Result<String>) -> Unit) {
        val json = try { JSONObject(request) } catch (_: Exception) {
            reply(Result.success(playbackError("播放服务请求无效").toString()))
            return
        }
        perform(json) { reply(Result.success(it.toString())) }
    }

    private val currentId: Long?
        get() = if (snapshot.isNull("current_id")) null else snapshot.optLong("current_id")
    val track: JSONObject?
        get() {
            val id = currentId ?: return null
            snapshot.optJSONObject("current")?.optJSONObject("track")?.let { return it }
            val queue = snapshot.optJSONArray("queue") ?: return null
            return (0 until queue.length()).asSequence()
                .mapNotNull(queue::optJSONObject)
                .firstOrNull { it.optLong("id") == id }?.optJSONObject("track")
        }

    val positionMs: Long get() = position
    val state: String get() = status
    val active: Boolean get() = wantsPlayback

    fun videoPosition(bvid: String, cid: Long): Pair<Long, Boolean>? {
        val current = track ?: return null
        if (current.optString("bvid") != bvid || current.optLong("cid") != cid) return null
        return if (isCurrentMedia()) player.currentPosition to player.isPlaying else position to false
    }

    fun videoStream(bvid: String, cid: Long, reply: (JSONObject) -> Unit) {
        val current = track
        if (current == null || current.optString("bvid") != bvid || current.optLong("cid") != cid) {
            reply(playbackError("当前曲目已切换"))
            return
        }
        network.execute {
            val result = callCore(JSONObject().put("op", "video_stream").put("track", current))
            main.post { reply(result) }
        }
    }

    fun systemAction(op: String, position: Long? = null) {
        val resolved = if (op == "toggle") {
            if (wantsPlayback) "pause" else "play"
        } else op
        val request = JSONObject().put("op", resolved)
        if (position != null) request.put("position_ms", position)
        perform(request)
    }

    fun widgetAction(play: Boolean, onEmpty: () -> Unit) {
        if (track != null) {
            systemAction(if (play) "play" else "pause")
            return
        }
        mutate(JSONObject().put("op", "snapshot")) {
            if (play && track != null) systemAction("play") else onEmpty()
        }
    }

    private fun perform(request: JSONObject, callback: ((JSONObject) -> Unit)? = null) {
        when (val op = request.optString("op")) {
            "cache_audio", "audio_cache_list", "clear_audio_cache" -> cacheNetwork.execute {
                val result = callCore(request)
                main.post { callback?.invoke(result) }
            }
            "lan_status", "lan_pair", "lan_sync", "lan_forget" -> network.execute {
                val result = callCore(request)
                main.post {
                    if (result.optBoolean("ok") && (op == "lan_pair" || op == "lan_sync")) {
                        mutate(JSONObject().put("op", "snapshot")) { callback?.invoke(result) }
                    } else {
                        callback?.invoke(result)
                    }
                }
            }
            "search", "detail", "lyrics", "remote_following", "remote_save_creator", "remote_favorite_folders", "remote_favorite_items",
            "remote_favorite_tracks", "remote_watch_later", "remote_history", "remote_resolve" -> network.execute {
                val result = callCore(request)
                main.post { callback?.invoke(result) }
            }
            "auth_cancel" -> store.execute {
                val result = callCore(request)
                main.post { callback?.invoke(result) }
            }
            "auth_status", "auth_start", "auth_poll", "auth_logout" -> accounts.execute {
                val result = callAccount(op, request)
                main.post { callback?.invoke(result) }
            }
            "play" -> {
                if (currentId == null) {
                    val first = snapshot.optJSONArray("queue")?.optJSONObject(0)
                    if (first != null) {
                        mutate(JSONObject().put("op", "select").put("id", first.optLong("id")), callback)
                        return
                    }
                }
                track?.let { media ->
                    failure = null
                    wantsPlayback = true
                    if (!advancingAfterFailure && ensureService()) {
                        failedIds.clear()
                        if (loadedId == currentId && isCurrentMedia() && player.playerError == null) {
                            player.play()
                            updateStatus()
                        } else if (loadedId != currentId || player.playerError != null) {
                            load(media, position)
                        }
                    }
                }
                callback?.invoke(success())
            }
            "pause", "stop" -> {
                pause()
                if (op == "stop") service?.stopSelf()
                callback?.invoke(success())
            }
            "seek" -> {
                val duration = track?.optLong("duration_ms") ?: 0
                val requested = request.optLong("position_ms").coerceAtLeast(0)
                position = if (duration > 0) requested.coerceAtMost(duration) else requested
                if (recoveryStartPosition != null) recoveryStartPosition = position
                if (isCurrentMedia()) player.seekTo(position)
                saveProgress()
                publish()
                callback?.invoke(success())
            }
            else -> mutate(request, callback)
        }
    }

    private fun callCore(request: JSONObject): JSONObject {
        return try {
            val initialized = ready.get()
            if (initialized.optBoolean("ok")) NativeCore.call(request) else initialized
        } catch (_: Exception) {
            playbackError("无法打开本机音乐库")
        }
    }

    private fun restoreSavedAccount() {
        accountPersistent = NativeCore.restoreAccount(accountVault)
        accountRestorePending = !accountPersistent && accountVault.hasRecord()
    }

    private fun callAccount(op: String, request: JSONObject): JSONObject = try {
        val initialized = ready.get()
        if (!initialized.optBoolean("ok")) {
            initialized
        } else {
            prepareAccountRequest(op) ?: NativeCore.call(request).also { result ->
                result.optJSONObject("data")?.let { updateAccountPersistence(op, it) }
            }
        }
    } catch (_: Exception) {
        playbackError("暂时无法使用本机账号服务")
    }

    private fun prepareAccountRequest(op: String): JSONObject? {
        when (op) {
            "auth_status" -> if (accountRestorePending) restoreSavedAccount()
            "auth_start", "auth_logout" -> {
                if (op == "auth_start" && accountPersistent) {
                    return playbackError("请先退出当前哔哩哔哩登录")
                }
                if ((op == "auth_logout" || accountVault.hasRecord()) && !accountVault.clear()) {
                    return playbackError("无法清除本机登录凭据，请重试")
                }
                accountPersistent = false
                accountRestorePending = false
            }
        }
        return null
    }

    private fun updateAccountPersistence(op: String, data: JSONObject) {
        when (data.optString("status")) {
            "logged_in" -> {
                if (op == "auth_poll") {
                    accountPersistent = NativeCore.saveAccount(accountVault)
                    if (!accountPersistent) accountVault.clear()
                }
                data.put("persistent", accountPersistent)
            }
            "expired" -> if (op == "auth_status") {
                accountPersistent = false
                accountRestorePending = false
                accountVault.clear()
            }
        }
    }

    private fun mutate(request: JSONObject, callback: ((JSONObject) -> Unit)? = null) {
        val op = request.optString("op")
        val start = op in setOf("play_now", "play_group", "replace_queue", "select", "next", "previous")
        val selectionRevision = pauseRevision
        if (start) pendingSelections++
        store.execute {
            val result = callCore(request)
            main.post {
                if (start) pendingSelections--
                val next = result.optJSONObject("data")
                if (!result.optBoolean("ok") || next == null) {
                    callback?.invoke(result)
                    if (start) resumeDeferredRecovery()
                    return@post
                }
                val oldId = currentId
                snapshot = next
                val changed = oldId != currentId
                val canStartSelection = start && (pauseRevision == selectionRevision || wantsPlayback)
                val endedCurrent = !changed && deferredEndGeneration == generation
                if (op == "play_now" && !changed && canStartSelection && !endedCurrent) {
                    perform(JSONObject().put("op", "play"), callback)
                    resumeDeferredRecovery()
                    return@post
                }
                val recovering = op == "skip_unavailable"
                val selected = track
                if (changed || start) {
                    if (!recovering) failedIds.clear()
                    advancingAfterFailure = false
                    position = if (endedCurrent) 0L else next.optLong("position_ms")
                }
                when {
                    selected != null && (canStartSelection || !start && changed && wantsPlayback) -> {
                        wantsPlayback = true
                        if (ensureService()) load(selected, position)
                    }
                    changed || start -> reset()
                }
                publish(includeSnapshot = true)
                callback?.invoke(success())
                if (start) resumeDeferredRecovery()
            }
        }
    }

    private fun ensureService(): Boolean {
        if (service != null) return true
        val intent = Intent(context, PlaybackService::class.java)
        return try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) context.startForegroundService(intent)
            else context.startService(intent)
            true
        } catch (_: IllegalStateException) {
            fail("请回到应用开始播放")
            false
        } catch (_: SecurityException) {
            fail("无法启用系统媒体播放服务")
            false
        }
    }

    private fun load(track: JSONObject, position: Long, retry: Boolean = false) {
        val id = currentId ?: return
        if (!retry) streamRecovery = PlaybackStreamRecovery()
        val skip = streamRecovery.candidate
        discardMedia()
        val request = generation
        loadedId = id
        lastPersisted = position
        this.position = position
        recoveryStartPosition = position
        quality = ""
        status = if (wantsPlayback) "buffering" else "paused"
        failure = null
        publish()
        network.execute {
            val local = track.optString("local_path").takeIf { it.isNotBlank() && it != "null" }
            val result = if (local != null) {
                JSONObject().put("ok", true).put(
                    "data", JSONObject().put("url", android.net.Uri.fromFile(File(local))).put("quality", "本机"),
                )
            } else {
                callCore(JSONObject().put("op", "stream").put("track", track).put("skip", skip))
            }
            main.post {
                if (request != generation || id != currentId) return@post
                val stream = result.optJSONObject("data")
                if (!result.optBoolean("ok") || stream == null) {
                    val details = result.optJSONObject("error")
                    val code = details?.optString("code").orEmpty()
                    val message = details?.optString("message") ?: "没有可用的音轨"
                    if (streamRecovery.shouldSkipSourceError(code)) {
                        skipUnavailable(code, message)
                    } else {
                        fail(message)
                    }
                    return@post
                }
                val headers = stream.optJSONObject("headers") ?: JSONObject()
                quality = stream.optString("quality")
                val http = DefaultHttpDataSource.Factory().setDefaultRequestProperties(
                    headers.keys().asSequence().associateWith(headers::optString),
                )
                val source = ProgressiveMediaSource.Factory(DefaultDataSource.Factory(context, http))
                    .createMediaSource(MediaItem.Builder()
                        .setMediaId(request.toString())
                        .setUri(stream.optString("url"))
                        .build())
                player.setMediaSource(source, this.position)
                player.prepare()
                player.playWhenReady = wantsPlayback
                publish()
            }
        }
    }

    private fun isCurrentMedia(): Boolean =
        player.currentMediaItem?.mediaId == generation.toString() && currentId == loadedId

    private fun pause() {
        pauseRevision++
        wantsPlayback = false
        player.pause()
        status = "paused"
        capturePosition()
        saveProgress()
        publish()
    }

    private fun capturePosition() {
        if (isCurrentMedia()) {
            val observed = player.currentPosition
            if (observed > 0 || position == 0L) position = observed.coerceAtLeast(0)
        }
    }

    private fun discardMedia() {
        generation++
        loadedId = null
        recordedId = null
        player.stop()
        player.clearMediaItems()
    }

    private fun reset() {
        discardMedia()
        wantsPlayback = false
        advancingAfterFailure = false
        status = "paused"
        quality = ""
        failure = null
    }

    private fun retryStream(error: PlaybackException) {
        capturePosition()
        val track = track ?: return
        val local = track.optString("local_path")
        if (local.isNotBlank() && local != "null") {
            fail("无法播放该音频文件")
            return
        }
        val http = generateSequence<Throwable>(error) { it.cause }
            .filterIsInstance<InvalidResponseCodeException>().firstOrNull()
        val networkFailure = error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED ||
            error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT
        val unsupported = http == null && error.errorCode in setOf(
            PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED,
            PlaybackException.ERROR_CODE_DECODING_FORMAT_EXCEEDS_CAPABILITIES,
            PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED,
        )
        when (streamRecovery.afterFailure(http?.responseCode, networkFailure, unsupported)) {
            PlaybackStreamRecovery.Action.RETRY -> load(track, position, retry = true)
            PlaybackStreamRecovery.Action.SKIP -> skipUnavailable("unsupported_audio", "没有可用的音轨")
            PlaybackStreamRecovery.Action.STOP -> fail("音频流暂时无法播放，请重试")
        }
    }

    private fun skipUnavailable(reason: String, message: String) {
        if (pendingSelections > 0) {
            capturePosition()
            discardMedia()
            deferredUnavailable = DeferredUnavailable(generation, reason, message)
            return
        }
        val id = currentId
        if (!wantsPlayback || id == null || !failedIds.add(id)) {
            fail(message)
            return
        }
        capturePosition()
        saveProgress()
        discardMedia()
        val requestGeneration = generation
        advancingAfterFailure = true
        status = "buffering"
        Log.i("BiliMusicPlayback", "Unavailable playback entry $id: $reason; trying the next entry")
        publish()
        mutate(JSONObject().put("op", "skip_unavailable").put("id", id)
            .put("failed_ids", JSONArray(failedIds))) { response ->
            if (currentId == id && generation == requestGeneration) {
                fail(if (response.optBoolean("ok")) "播放列表中没有后续可播放的曲目\n$message" else message)
            }
        }
    }

    private fun resumeDeferredRecovery() {
        if (pendingSelections != 0) return
        val deferred = deferredUnavailable
        val ended = deferredEndGeneration
        deferredUnavailable = null
        deferredEndGeneration = null
        if (deferred != null && deferred.generation == generation) {
            skipUnavailable(deferred.reason, deferred.message)
        }
        if (ended == generation) advanceAfterEnd()
    }

    private fun advanceAfterEnd() {
        if (!wantsPlayback) return
        if (pendingSelections > 0) {
            deferredEndGeneration = generation
        } else {
            perform(JSONObject().put("op", "next").put("natural", true))
        }
    }

    private fun fail(message: String) {
        capturePosition()
        saveProgress()
        reset()
        status = "error"
        failure = message
        publish()
    }

    private fun updateStatus() {
        if (failure != null) return
        status = when {
            player.isPlaying -> "playing"
            wantsPlayback && player.playbackState == Player.STATE_BUFFERING -> "buffering"
            else -> "paused"
        }
        val id = currentId
        if (status == "playing" && id != null && recordedId != id) {
            recordedId = id
            mutate(JSONObject().put("op", "record_play").put("id", id))
        }
        publish()
    }

    private fun saveProgress() {
        val id = currentId ?: return
        val value = position
        lastPersisted = value
        store.execute {
            callCore(JSONObject().put("op", "progress").put("id", id).put("position_ms", value))
        }
    }

    private fun event(includeSnapshot: Boolean): JSONObject =
        JSONObject().put("sequence", eventSequence)
            .put("status", status)
            .put("position_ms", position)
            .put("quality", quality)
            .put("error", failure ?: JSONObject.NULL)
            .apply { if (includeSnapshot) put("snapshot", snapshot) }

    private fun success(): JSONObject =
        JSONObject().put("ok", true).put("data", event(includeSnapshot = true))

    private fun publish(includeSnapshot: Boolean = false) {
        eventSequence++
        callback?.invoke(event(includeSnapshot).toString())
        service?.update(includeMetadata = includeSnapshot)
        updateWidget()
    }

    private fun updateWidget() {
        val next = NowPlayingWidgetState.current(track, status)
        val previous = lastWidgetState ?: NowPlayingWidget.loadState(context)
        val changed = !next.sameSelection(previous)
        val renewalDue = next.active && next.updatedAtMs - previous.updatedAtMs >= 60_000
        if (changed || renewalDue) {
            NowPlayingWidget.publish(context, next, refresh = changed || previous.expired)
            lastWidgetState = next
        }
    }
}
