package app.vasyan.android.playback

import android.content.ComponentName
import android.content.Context
import android.media.AudioManager
import android.net.Uri
import android.util.Log
import androidx.media3.common.DeviceInfo
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import app.vasyan.android.core.RustCoreBridge
import app.vasyan.android.core.lyrics.LyricsFormat
import app.vasyan.android.core.lyrics.LyricsParser
import app.vasyan.android.core.lyrics.SyncedLyrics
import app.vasyan.android.core.model.LyricsStreamEvent
import app.vasyan.android.core.model.Track
import app.vasyan.android.core.network.InnertubeClient
import app.vasyan.android.core.network.VasyanApiClient
import app.vasyan.android.core.network.ResolvedAudioStream
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import vasyan.core.ffi.FfiRepeatMode
import java.io.File
import java.time.Instant
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.guava.await
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.withTimeoutOrNull

interface RemotePlaybackBridge {
    fun isControllingRemoteSlave(): Boolean
    fun onLocalPlaybackClaimed()
    fun playQueueOnSlave(
        tracks: List<Track>,
        startIndex: Int,
        shuffle: Boolean,
        initialPositionMs: Long
    )
    fun sendSlaveCommand(action: String, positionMs: Long? = null, volume: Float? = null)
}

enum class RepeatMode {
    OFF,
    ALL,
    ONE
}

data class PlaybackUiState(
    val queue: List<Track> = emptyList(),
    val currentIndex: Int = -1,
    val currentTrack: Track? = null,
    val isPlaying: Boolean = false,
    val isBuffering: Boolean = false,
    val positionMs: Long = 0L,
    val durationMs: Long = 0L,
    val shuffleEnabled: Boolean = false,
    val repeatMode: RepeatMode = RepeatMode.OFF,
    val lyrics: SyncedLyrics? = null,
    val isLyricsLoading: Boolean = false,
    val activeStreamSource: String? = null,
    val errorMessage: String? = null,
    val isWaveActive: Boolean = false,
    val waveVibe: String = "all",
    val waveSeedLabel: String = "",
    val isWaveLoading: Boolean = false,
    val playbackSpeed: Float = 1.0f,
    val sleepTimerEndMs: Long? = null,
    val lyricOffsetMs: Long = 0L,
)

class PlayerController(
    private val context: Context,
    private val apiClient: VasyanApiClient,
    private val innertubeClient: InnertubeClient,
    private val scope: CoroutineScope,
    private val loudnessStore: TrackLoudnessStore? = null,
    private val playbackPreferencesStore: PlaybackPreferencesStore? = null,
) {
    private val _state = MutableStateFlow(PlaybackUiState())
    val state: StateFlow<PlaybackUiState> = _state.asStateFlow()

    var onBeforeLocalPlayback: (() -> Unit)? = null
    var onApplyLoudnessDb: ((Float?) -> Unit)? = null
    var onClearAudioCache: (() -> Unit)? = null

    @Volatile
    var platformSessionToken: android.media.session.MediaSession.Token? = null

    /** Set by AppContainer; when a track is downloaded, playback uses the local file. */
    var downloadManager: TrackDownloadManager? = null

    /** Set by LanConnectManager; routes playback/controls to active Slave when this device is Master. */
    var remoteBridge: RemotePlaybackBridge? = null

    private var usbUac2Controller: UsbUac2Controller? = null
    private var isUac2PlaybackActive: Boolean = false
    private var uac2MonitorJob: Job? = null

    fun attachUsbUac2Controller(controller: UsbUac2Controller) {
        usbUac2Controller = controller
        controller.onDeviceDetached = {
            if (isUac2PlaybackActive) {
                stopUac2Session(updatePaused = true)
            }
        }
        controller.onAudioFocusLost = {
            if (isUac2PlaybackActive) {
                stopUac2Session(updatePaused = true)
            }
        }
    }

    private fun stopUac2Session(updatePaused: Boolean) {
        uac2MonitorJob?.cancel()
        uac2MonitorJob = null
        isUac2PlaybackActive = false
        usbUac2Controller?.stopAndRelease()
        if (updatePaused) {
            _state.update { it.copy(isPlaying = false, isBuffering = false) }
        }
    }

    private fun startUac2Monitor() {
        uac2MonitorJob?.cancel()
        uac2MonitorJob = scope.launch {
            while (isActive && isUac2PlaybackActive) {
                val st = usbUac2Controller?.pollStatus()
                if (st == null) {
                    delay(300L)
                    continue
                }
                if (st.error != null) {
                    stopUac2Session(updatePaused = true)
                    _state.update { it.copy(errorMessage = st.error) }
                    break
                }
                _state.update {
                    it.copy(
                        positionMs = st.positionMs.toLong().coerceAtLeast(0L),
                        durationMs = st.durationMs.toLong().takeIf { d -> d > 0L } ?: it.durationMs,
                        isPlaying = st.isPlaying,
                    )
                }
                if (st.isEnded) {
                    val current = _state.value
                    when (current.repeatMode) {
                        RepeatMode.ONE -> {
                            usbUac2Controller?.seekTo(0L)
                        }
                        RepeatMode.ALL -> {
                            if (current.currentIndex < current.queue.lastIndex) {
                                next()
                            } else if (current.queue.isNotEmpty()) {
                                playIndex(0)
                            }
                        }
                        RepeatMode.OFF -> next()
                    }
                    break
                }
                delay(250L)
            }
        }
    }

    private var mediaController: MediaController? = null
    private var resolveJob: Job? = null
    private var prefetchJob: Job? = null
    private val streamResolver = StreamResolver(apiClient, innertubeClient, playbackPreferencesStore)
    private val rustPlaybackCore = RustCoreBridge.createPlaybackCore()
    private val trackJson = Json { ignoreUnknownKeys = true; encodeDefaults = false }
    private val trackListSerializer = ListSerializer(Track.serializer())
    private val lyricsController = LyricsController(context, apiClient, scope) { lyrics, loading ->
        _state.update { it.copy(lyrics = lyrics, isLyricsLoading = loading) }
    }
    private val lyricOffsetPrefs = context.applicationContext.getSharedPreferences(
        "vasyan_lyric_offsets",
        Context.MODE_PRIVATE
    )
    private var sleepTimerJob: Job? = null
    private var positionTickerJob: Job? = null
    private var waveJob: Job? = null
    private var waveRefillJob: Job? = null
    private val waveSeenIds = ArrayDeque<String>(160)
    @Volatile
    private var lastRelayFallbackTrackId: String? = null
    @Volatile
    private var consecutiveErrorRetries: Int = 0
    @Volatile
    private var isUiForeground: Boolean = true

    private val playerListener = object : Player.Listener {
        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (isRemoteSessionAttached()) return
            _state.update { it.copy(isPlaying = isPlaying) }
            if (isPlaying) {
                startPositionTicker()
            } else {
                stopPositionTicker()
                updatePositionFromController()
            }
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            if (isRemoteSessionAttached()) return
            val controller = mediaController ?: return
            val effective = playWhenReady && controller.playbackState != Player.STATE_ENDED &&
                controller.playbackState != Player.STATE_IDLE
            _state.update { it.copy(isPlaying = effective) }
            if (effective) startPositionTicker() else stopPositionTicker()
        }

        override fun onDeviceInfoChanged(deviceInfo: DeviceInfo) {
            if (isUac2PlaybackActive) return
            if (deviceInfo.playbackType == DeviceInfo.PLAYBACK_TYPE_LOCAL) {
                val controller = mediaController ?: return
                val effective = controller.isPlaying ||
                    (controller.playWhenReady && controller.playbackState == Player.STATE_READY)
                _state.update { it.copy(isPlaying = effective) }
                if (effective) startPositionTicker() else stopPositionTicker()
            }
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            if (isRemoteSessionAttached()) return
            val buffering = playbackState == Player.STATE_BUFFERING
            _state.update { it.copy(isBuffering = buffering) }

            if (playbackState == Player.STATE_READY) {
                consecutiveErrorRetries = 0
                val controller = mediaController
                if (controller != null) {
                    val playing = controller.isPlaying || controller.playWhenReady
                    _state.update { it.copy(isPlaying = playing) }
                    if (playing) startPositionTicker()
                }
                updatePositionFromController()
            } else if (playbackState == Player.STATE_ENDED) {
                val current = _state.value
                when (current.repeatMode) {
                    RepeatMode.ONE -> {
                        seekLocal(0L)
                        playLocal()
                    }
                    RepeatMode.ALL -> {
                        if (current.currentIndex < current.queue.lastIndex) {
                            next()
                        } else if (current.queue.isNotEmpty()) {
                            playIndex(0)
                        }
                    }
                    RepeatMode.OFF -> next()
                }
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            Log.e("PlayerController", "ExoPlayer error (${error.errorCodeName}): ${error.message}", error)
            val current = _state.value
            val failedTrack = current.currentTrack
            if (current.activeStreamSource == "YT" &&
                failedTrack != null &&
                lastRelayFallbackTrackId != failedTrack.id
            ) {
                lastRelayFallbackTrackId = failedTrack.id
                streamResolver.invalidate(failedTrack.id)
                streamResolver.markPreferRelay()
                Log.w("PlayerController", "Direct YT playback failed for ${failedTrack.id}, retrying via worker relay")
                playIndex(current.currentIndex, initialPositionMs = current.positionMs, isAutoRetry = true)
                return
            }
            if (failedTrack != null && consecutiveErrorRetries < 3) {
                consecutiveErrorRetries += 1
                val attempt = consecutiveErrorRetries
                streamResolver.invalidate(failedTrack.id)
                val backoffMs = attempt * 1_500L
                Log.w(
                    "PlayerController",
                    "Playback error for ${failedTrack.id} (attempt $attempt/3, e.g. network switch), retrying in ${backoffMs}ms"
                )
                playIndex(
                    current.currentIndex,
                    initialPositionMs = current.positionMs,
                    retryDelayMs = backoffMs,
                    isAutoRetry = true
                )
                return
            }
            _state.update {
                it.copy(
                    isBuffering = false,
                    isPlaying = false,
                    errorMessage = error.cause?.message ?: error.message ?: error.errorCodeName
                )
            }
        }
    }

    private fun isRemoteSessionAttached(): Boolean {
        return mediaController?.deviceInfo?.playbackType == DeviceInfo.PLAYBACK_TYPE_REMOTE
    }

    fun ensureSessionConnected() {
        if (mediaController != null) return
        scope.launch {
            runCatching { ensureController() }
        }
    }

    private val controllerMutex = Mutex()

    private suspend fun ensureController(): MediaController {
        mediaController?.let { return it }
        return controllerMutex.withLock {
            mediaController?.let { return@withLock it }
            val token = SessionToken(
                context,
                ComponentName(context, VasyanPlaybackService::class.java)
            )
            val controller = MediaController.Builder(context, token).buildAsync().await()
            controller.addListener(playerListener)
            mediaController = controller
            controller
        }
    }

    fun playQueue(
        tracks: List<Track>,
        startIndex: Int = 0,
        shuffle: Boolean = false,
        initialPositionMs: Long = 0L,
        forceLocal: Boolean = false,
    ) {
        if (tracks.isEmpty()) return
        if (!forceLocal && remoteBridge?.isControllingRemoteSlave() == true) {
            remoteBridge?.playQueueOnSlave(tracks, startIndex, shuffle, initialPositionMs)
            return
        }
        remoteBridge?.onLocalPlaybackClaimed()
        val ordered = if (shuffle) {
            val picked = tracks.getOrNull(startIndex)
            val rest = tracks.filterIndexed { index, _ -> index != startIndex }.shuffled()
            if (picked != null) listOf(picked) + rest else tracks.shuffled()
        } else {
            tracks
        }
        val targetIndex = if (shuffle) 0 else startIndex.coerceIn(0, ordered.lastIndex)

        waveJob?.cancel()
        waveRefillJob?.cancel()
        runCatching {
            rustPlaybackCore?.setQueueJson(
                trackJson.encodeToString(trackListSerializer, ordered),
                targetIndex.toUInt()
            )
        }
        _state.update {
            it.copy(
                queue = ordered,
                currentIndex = targetIndex,
                shuffleEnabled = shuffle,
                errorMessage = null,
                isWaveActive = false,
                isWaveLoading = false
            )
        }
        playIndex(targetIndex, initialPositionMs = initialPositionMs)
    }

    fun startMyWave(vibe: String = _state.value.waveVibe) {
        val normalizedVibe = vibe.ifBlank { "all" }
        waveJob?.cancel()
        waveRefillJob?.cancel()
        remoteBridge?.onLocalPlaybackClaimed()
        _state.update {
            it.copy(
                waveVibe = normalizedVibe,
                isWaveLoading = true,
                errorMessage = null
            )
        }
        waveJob = scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    apiClient.getMyWave(
                        vibe = normalizedVibe,
                        excludeIds = waveSeenIds.toList(),
                        limit = 20
                    )
                }
            }
            val resp = result.getOrNull()
            if (resp == null || resp.items.isEmpty()) {
                _state.update {
                    it.copy(
                        isWaveLoading = false,
                        errorMessage = result.exceptionOrNull()?.message ?: "Не удалось запустить волну"
                    )
                }
                return@launch
            }
            recordWaveSeen(resp.items)
            runCatching {
                rustPlaybackCore?.startWaveJson(
                    resp.vibe,
                    trackJson.encodeToString(trackListSerializer, resp.items)
                )
            }
            _state.update {
                it.copy(
                    queue = resp.items,
                    currentIndex = 0,
                    shuffleEnabled = false,
                    repeatMode = RepeatMode.OFF,
                    isWaveActive = true,
                    waveVibe = resp.vibe,
                    waveSeedLabel = resp.seedLabel,
                    isWaveLoading = false,
                    errorMessage = null
                )
            }
            playIndex(0)
        }
    }

    fun setWaveVibe(vibe: String) {
        val normalized = vibe.ifBlank { "all" }
        if (_state.value.waveVibe == normalized && _state.value.isWaveActive) return
        _state.update { it.copy(waveVibe = normalized) }
        if (_state.value.isWaveActive) {
            startMyWave(normalized)
        }
    }

    private fun recordWaveSeen(tracks: List<Track>) {
        for (t in tracks) {
            if (!waveSeenIds.contains(t.id)) {
                waveSeenIds.addLast(t.id)
                while (waveSeenIds.size > 150) {
                    waveSeenIds.removeFirst()
                }
            }
        }
    }

    private fun maybeRefillWave(currentIndex: Int) {
        val cur = _state.value
        if (!cur.isWaveActive || waveRefillJob?.isActive == true) return
        rustPlaybackCore?.playIndexJson(currentIndex.toUInt())
        val needsRefill = rustPlaybackCore?.needsWaveRefill()
            ?: (cur.queue.isNotEmpty() && currentIndex >= cur.queue.size - 3)
        if (!needsRefill) return

        val vibe = cur.waveVibe
        val exclude = rustPlaybackCore?.waveExcludeIds()?.takeIf { it.isNotEmpty() }
            ?: (waveSeenIds.toList() + cur.queue.map { it.id }).distinct().takeLast(150)
        waveRefillJob = scope.launch {
            val resp = withContext(Dispatchers.IO) {
                runCatching {
                    apiClient.getMyWave(vibe = vibe, excludeIds = exclude, limit = 16)
                }.getOrNull()
            } ?: return@launch

            if (resp.items.isEmpty() || !_state.value.isWaveActive) return@launch
            recordWaveSeen(resp.items)
            runCatching {
                rustPlaybackCore?.appendWaveTracksJson(
                    trackJson.encodeToString(trackListSerializer, resp.items)
                )
            }
            _state.update { latest ->
                if (!latest.isWaveActive) return@update latest
                val existingIds = latest.queue.mapTo(HashSet()) { it.id }
                val additions = resp.items.filter { it.id !in existingIds }
                if (additions.isEmpty()) latest else latest.copy(queue = latest.queue + additions)
            }
        }
    }

    fun playSingle(track: Track, initialPositionMs: Long = 0L, forceLocal: Boolean = false) {
        playQueue(
            listOf(track),
            startIndex = 0,
            shuffle = false,
            initialPositionMs = initialPositionMs,
            forceLocal = forceLocal
        )
    }

    fun playLocal() {
        if (isUac2PlaybackActive) {
            remoteBridge?.onLocalPlaybackClaimed()
            if (usbUac2Controller?.resume() == true) {
                _state.update { it.copy(isPlaying = true, errorMessage = null) }
                startUac2Monitor()
            }
            return
        }
        val controller = mediaController ?: return
        remoteBridge?.onLocalPlaybackClaimed()
        onBeforeLocalPlayback?.invoke()
        _state.update { it.copy(isPlaying = true, errorMessage = null) }
        startPositionTicker()
        if (controller.playbackState == Player.STATE_IDLE && controller.mediaItemCount > 0) {
            controller.prepare()
        }
        if (!controller.playWhenReady || !controller.isPlaying) {
            controller.play()
        }
    }

    fun pauseLocal() {
        if (isUac2PlaybackActive) {
            uac2MonitorJob?.cancel()
            uac2MonitorJob = null
            usbUac2Controller?.pause()
            _state.update { it.copy(isPlaying = false) }
            return
        }
        val controller = mediaController ?: return
        if (isRemoteSessionAttached()) return
        _state.update { it.copy(isPlaying = false) }
        stopPositionTicker()
        if (controller.playWhenReady || controller.isPlaying) {
            controller.pause()
        }
    }

    fun setLocalVolume(volume: Float) {
        if (isUac2PlaybackActive) {
            usbUac2Controller?.setVolume(volume)
            return
        }
        val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        val max = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
        val target = (volume.coerceIn(0f, 1f) * max).toInt().coerceIn(0, max)
        audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, target, 0)
    }

    fun getLocalVolume(): Float {
        if (isUac2PlaybackActive) {
            return usbUac2Controller?.state?.value?.volume ?: 1f
        }
        val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return 1f
        val max = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
        return (audioManager.getStreamVolume(AudioManager.STREAM_MUSIC).toFloat() / max).coerceIn(0f, 1f)
    }

    fun play() {
        if (remoteBridge?.isControllingRemoteSlave() == true) {
            remoteBridge?.sendSlaveCommand("play")
            return
        }
        playLocal()
    }

    fun pause() {
        if (remoteBridge?.isControllingRemoteSlave() == true) {
            remoteBridge?.sendSlaveCommand("pause")
            return
        }
        pauseLocal()
    }

    fun togglePlayPause() {
        if (remoteBridge?.isControllingRemoteSlave() == true) {
            remoteBridge?.sendSlaveCommand("toggle")
            return
        }
        if (isUac2PlaybackActive) {
            if (_state.value.isPlaying) pauseLocal() else playLocal()
            return
        }
        val controller = mediaController ?: return
        val currentlyPlaying = _state.value.isPlaying || (!isRemoteSessionAttached() && (controller.isPlaying || controller.playWhenReady))
        if (currentlyPlaying) {
            onBeforeLocalPlayback?.invoke()
            _state.update { it.copy(isPlaying = false) }
            stopPositionTicker()
            controller.pause()
        } else {
            remoteBridge?.onLocalPlaybackClaimed()
            onBeforeLocalPlayback?.invoke()
            _state.update { it.copy(isPlaying = true, errorMessage = null) }
            startPositionTicker()
            if (controller.playbackState == Player.STATE_IDLE && controller.mediaItemCount > 0) {
                controller.prepare()
            }
            controller.play()
        }
    }

    fun seekLocal(positionMs: Long) {
        if (isUac2PlaybackActive) {
            val clamped = positionMs.coerceAtLeast(0L)
            usbUac2Controller?.seekTo(clamped)
            _state.update { it.copy(positionMs = clamped) }
            return
        }
        val controller = mediaController ?: return
        onBeforeLocalPlayback?.invoke()
        val clamped = positionMs.coerceAtLeast(0L)
        controller.seekTo(clamped)
        _state.update { it.copy(positionMs = clamped) }
    }

    fun seekTo(positionMs: Long) {
        if (remoteBridge?.isControllingRemoteSlave() == true) {
            remoteBridge?.sendSlaveCommand("seek", positionMs = positionMs.coerceAtLeast(0L))
            return
        }
        seekLocal(positionMs)
    }

    fun next() {
        if (remoteBridge?.isControllingRemoteSlave() == true) {
            remoteBridge?.sendSlaveCommand("next")
            return
        }
        val current = _state.value
        if (current.queue.isEmpty()) return
        val nextIndex = current.currentIndex + 1
        if (nextIndex <= current.queue.lastIndex) {
            playIndex(nextIndex)
        }
    }

    fun previous() {
        if (remoteBridge?.isControllingRemoteSlave() == true) {
            remoteBridge?.sendSlaveCommand("prev")
            return
        }
        val current = _state.value
        if (current.queue.isEmpty()) return
        if (current.positionMs > 3000L) {
            seekTo(0L)
            return
        }
        val prevIndex = (current.currentIndex - 1).coerceAtLeast(0)
        playIndex(prevIndex)
    }

    fun toggleShuffle() {
        val current = _state.value
        val nextShuffle = !current.shuffleEnabled
        _state.update { it.copy(shuffleEnabled = nextShuffle) }
        if (nextShuffle && current.queue.size > 1) {
            val active = current.currentTrack
            val rest = current.queue.filter { it.id != active?.id }.shuffled()
            val reordered = if (active != null) listOf(active) + rest else current.queue.shuffled()
            _state.update { it.copy(queue = reordered, currentIndex = 0) }
        }
    }

    fun cycleRepeatMode() {
        val rustNext = rustPlaybackCore?.cycleRepeatMode()
        _state.update { current ->
            val nextMode = when (rustNext) {
                FfiRepeatMode.OFF -> RepeatMode.OFF
                FfiRepeatMode.ALL -> RepeatMode.ALL
                FfiRepeatMode.ONE -> RepeatMode.ONE
                null -> when (current.repeatMode) {
                    RepeatMode.OFF -> RepeatMode.ALL
                    RepeatMode.ALL -> RepeatMode.ONE
                    RepeatMode.ONE -> RepeatMode.OFF
                }
            }
            current.copy(repeatMode = nextMode)
        }
    }

    fun playNext(track: Track) {
        val current = _state.value
        if (current.queue.isEmpty() || current.currentIndex < 0) {
            playSingle(track)
            return
        }
        runCatching {
            rustPlaybackCore?.playNextJson(trackJson.encodeToString(Track.serializer(), track))
        }
        val insertIndex = (current.currentIndex + 1).coerceAtMost(current.queue.size)
        val updated = current.queue.toMutableList().apply {
            add(insertIndex, track)
        }
        _state.update { it.copy(queue = updated) }
    }

    fun enqueueLast(track: Track) {
        val current = _state.value
        if (current.queue.isEmpty() || current.currentIndex < 0) {
            playSingle(track)
            return
        }
        val updated = current.queue.toMutableList().apply {
            add(track)
        }
        _state.update { it.copy(queue = updated) }
    }

    fun removeFromQueue(index: Int) {
        val current = _state.value
        if (index !in current.queue.indices || index == current.currentIndex) return
        val updated = current.queue.toMutableList().apply {
            removeAt(index)
        }
        val nextCurrentIndex = if (index < current.currentIndex) {
            (current.currentIndex - 1).coerceAtLeast(0)
        } else {
            current.currentIndex
        }
        _state.update { it.copy(queue = updated, currentIndex = nextCurrentIndex) }
    }

    fun moveQueueItem(fromIndex: Int, toIndex: Int) {
        val current = _state.value
        if (fromIndex !in current.queue.indices || toIndex !in current.queue.indices || fromIndex == toIndex) return
        val updated = current.queue.toMutableList()
        val item = updated.removeAt(fromIndex)
        updated.add(toIndex, item)
        val nextCurrentIndex = when {
            fromIndex == current.currentIndex -> toIndex
            fromIndex < current.currentIndex && toIndex >= current.currentIndex -> current.currentIndex - 1
            fromIndex > current.currentIndex && toIndex <= current.currentIndex -> current.currentIndex + 1
            else -> current.currentIndex
        }
        _state.update { it.copy(queue = updated, currentIndex = nextCurrentIndex) }
    }

    fun setPlaybackSpeed(speed: Float) {
        val clamped = speed.coerceIn(0.5f, 2.0f)
        _state.update { it.copy(playbackSpeed = clamped) }
        if (!isUac2PlaybackActive) {
            runCatching { mediaController?.setPlaybackSpeed(clamped) }
        }
    }

    fun setSleepTimerMinutes(minutes: Int) {
        sleepTimerJob?.cancel()
        sleepTimerJob = null
        if (minutes <= 0) {
            _state.update { it.copy(sleepTimerEndMs = null) }
            return
        }
        val delayMs = minutes * 60_000L
        val endMs = System.currentTimeMillis() + delayMs
        _state.update { it.copy(sleepTimerEndMs = endMs) }
        sleepTimerJob = scope.launch {
            delay(delayMs)
            if (isUac2PlaybackActive) {
                usbUac2Controller?.pause()
            } else {
                mediaController?.pause()
            }
            _state.update { it.copy(isPlaying = false, sleepTimerEndMs = null) }
        }
    }

    fun setLyricOffsetMs(offsetMs: Long) {
        val trackId = _state.value.currentTrack?.id
        val clamped = offsetMs.coerceIn(-30_000L, 30_000L)
        if (!trackId.isNullOrBlank()) {
            lyricOffsetPrefs.edit().putLong("lyricDelay.$trackId", clamped).apply()
        }
        _state.update { it.copy(lyricOffsetMs = clamped) }
    }

    fun reloadLyrics() {
        val track = _state.value.currentTrack ?: return
        lyricsController.load(track, forceNetwork = true)
    }

    fun savePersonalLyrics(rawLrc: String): Boolean {
        val track = _state.value.currentTrack ?: return false
        val parsed = lyricsController.savePersonalLrc(track, rawLrc) ?: return false
        setLyricOffsetMs(0L)
        _state.update { it.copy(lyrics = parsed, isLyricsLoading = false) }
        return true
    }

    fun playQueueIndex(index: Int) {
        val current = _state.value
        if (index in current.queue.indices) {
            playIndex(index)
        }
    }

    fun clearError() {
        _state.update { it.copy(errorMessage = null) }
    }

    fun clearStreamCache() {
        streamResolver.clearCache()
        lastRelayFallbackTrackId = null
        onClearAudioCache?.invoke()
    }

    private fun playIndex(
        index: Int,
        initialPositionMs: Long = 0L,
        retryDelayMs: Long = 0L,
        isAutoRetry: Boolean = false,
    ) {
        val track = _state.value.queue.getOrNull(index) ?: return
        if (!isAutoRetry) {
            consecutiveErrorRetries = 0
        }
        val wasRapidSkip = !isAutoRetry && resolveJob?.isActive == true
        resolveJob?.cancel()

        val clampedInitialPos = initialPositionMs.coerceAtLeast(0L)
        val savedOffsetMs = lyricOffsetPrefs.getLong("lyricDelay.${track.id}", 0L)
        _state.update {
            it.copy(
                currentIndex = index,
                currentTrack = track,
                isBuffering = true,
                positionMs = clampedInitialPos,
                durationMs = track.durationMs,
                errorMessage = null,
                lyricOffsetMs = savedOffsetMs
            )
        }

        if (!isAutoRetry) {
            if (isUiForeground) {
                loadLyrics(track)
            } else {
                lyricsController.cancel(resetLyrics = true)
            }
            maybeRefillWave(index)
        }

        resolveJob = scope.launch {
            if (retryDelayMs > 0L) {
                delay(retryDelayMs)
            } else if (wasRapidSkip) {
                delay(180L)
            }
            runCatching {
                val localUri = downloadManager?.localUriFor(track.id)
                val cached = streamResolver.getCached(track.id)

                val resolvedPlayable: CachedResolvedStream = when {
                    localUri != null -> {
                        val savedLoudness = loudnessStore?.get(track.id)
                        if (savedLoudness == null) {
                            localUri.path?.let { path ->
                                scope.launch(Dispatchers.Default) {
                                    val measured = AudioLoudnessAnalyzer.measureLoudnessDb(File(path))
                                    if (measured != null) {
                                        loudnessStore?.put(track.id, measured)
                                        withContext(Dispatchers.Main.immediate) {
                                            if (_state.value.currentTrack?.id == track.id) {
                                                onApplyLoudnessDb?.invoke(measured)
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        CachedResolvedStream(
                            url = localUri.toString(),
                            isHls = false,
                            sourceLabel = "LOCAL",
                            expiresAtMs = Long.MAX_VALUE,
                            loudnessDb = savedLoudness
                        )
                    }
                    cached != null -> cached.copy(
                        loudnessDb = cached.loudnessDb ?: loudnessStore?.get(track.id)
                    )
                    else -> withContext(Dispatchers.IO) {
                        var lastErr: Throwable? = null
                        var resolved: CachedResolvedStream? = null
                        for (attempt in 1..3) {
                            try {
                                resolved = streamResolver.resolveDirectOrRelay(track, System.currentTimeMillis())
                                break
                            } catch (e: CancellationException) {
                                throw e
                            } catch (e: Throwable) {
                                lastErr = e
                                if (attempt < 3) {
                                    Log.w("PlayerController", "Resolve attempt $attempt/3 failed for ${track.id}: ${e.message}")
                                    delay(attempt * 1_500L)
                                }
                            }
                        }
                        resolved ?: throw (lastErr ?: IllegalStateException("Failed to resolve stream"))
                    }.let { fresh ->
                        val metaLoudness = fresh.loudnessDb
                        if (metaLoudness != null) {
                            loudnessStore?.put(track.id, metaLoudness)
                            fresh
                        } else {
                            fresh.copy(loudnessDb = loudnessStore?.get(track.id))
                        }
                    }.also { fresh ->
                        streamResolver.putCached(track.id, fresh)
                    }
                }
                val uac2 = usbUac2Controller
                val useUac2 = playbackPreferencesStore?.preferences?.value?.usbDirectUac2Enabled == true &&
                    uac2?.canPlayDirect() == true
                if (useUac2 && uac2 != null) {
                    runCatching { ensureController() }
                    runCatching { mediaController?.pause() }
                    stopPositionTicker()
                    val uac2Res = uac2.playSource(
                        urlOrPath = resolvedPlayable.url,
                        isHls = resolvedPlayable.isHls,
                        startMs = clampedInitialPos,
                    )
                    if (uac2Res.isSuccess) {
                        val st = uac2Res.getOrThrow()
                        isUac2PlaybackActive = true
                        _state.update {
                            it.copy(
                                activeStreamSource = "${resolvedPlayable.sourceLabel}·USB",
                                isPlaying = st.isPlaying,
                                isBuffering = false,
                                durationMs = st.durationMs.toLong().takeIf { d -> d > 0L } ?: it.durationMs,
                                errorMessage = null,
                            )
                        }
                        runCatching { ensureController() }
                        startUac2Monitor()
                        prefetchNextTrack(index)
                        return@runCatching
                    } else {
                        Log.w("PlayerController", "UAC2 failed, falling back to ExoPlayer: ${uac2Res.exceptionOrNull()?.message}")
                        isUac2PlaybackActive = false
                    }
                } else if (isUac2PlaybackActive) {
                    stopUac2Session(updatePaused = false)
                }

                _state.update { it.copy(activeStreamSource = resolvedPlayable.sourceLabel) }
                val playUri = Uri.parse(resolvedPlayable.url)
                val controller = ensureController()
                onBeforeLocalPlayback?.invoke()
                val knownLoudness = resolvedPlayable.loudnessDb ?: loudnessStore?.get(track.id)
                onApplyLoudnessDb?.invoke(knownLoudness)
                if (knownLoudness == null && resolvedPlayable.url.startsWith("http")) {
                    scope.launch(Dispatchers.IO) {
                        val measured = AudioLoudnessAnalyzer.measureRemoteSampledLoudnessDb(
                            streamUrl = resolvedPlayable.url,
                            isHls = resolvedPlayable.isHls,
                            tempDir = context.cacheDir,
                        )
                        if (measured != null) {
                            loudnessStore?.put(track.id, measured)
                            withContext(Dispatchers.Main) {
                                if (_state.value.currentTrack?.id == track.id) {
                                    onApplyLoudnessDb?.invoke(measured)
                                }
                            }
                            apiClient.reportTrackLoudness(track.id, measured)
                        }
                    }
                }
                val metadata = MediaMetadata.Builder()
                    .setTitle(track.title)
                    .setArtist(track.artistNames)
                    .setAlbumTitle(track.album?.title)
                    .apply {
                        track.cover?.url?.let { setArtworkUri(Uri.parse(it)) }
                    }
                    .build()

                val mediaItem = MediaItem.Builder()
                    .setMediaId(track.id)
                    .apply {
                        if (resolvedPlayable.isHls) {
                            setMimeType(MimeTypes.APPLICATION_M3U8)
                        } else {
                            setCustomCacheKey("track_${track.id}")
                        }
                    }
                    .setUri(playUri)
                    .setMediaMetadata(metadata)
                    .build()

                controller.setMediaItem(mediaItem, clampedInitialPos)
                controller.prepare()
                val speed = _state.value.playbackSpeed
                if (speed != 1.0f) {
                    runCatching { controller.setPlaybackSpeed(speed) }
                }
                controller.play()
                prefetchNextTrack(index)
            }.onFailure { error ->
                if (error is CancellationException) throw error
                Log.e("PlayerController", "Failed to resolve/play ${track.id}: ${error.message}", error)
                _state.update {
                    it.copy(
                        isBuffering = false,
                        isPlaying = false,
                        errorMessage = error.message ?: "Failed to load audio stream"
                    )
                }
            }
        }
    }

    private fun prefetchNextTrack(currentIndex: Int) {
        val nextTrack = _state.value.queue.getOrNull(currentIndex + 1) ?: return
        if (downloadManager?.localUriFor(nextTrack.id) != null) return
        if (streamResolver.getCached(nextTrack.id) != null) return
        prefetchJob?.cancel()
        prefetchJob = scope.launch(Dispatchers.IO) {
            delay(1_000L)
            runCatching {
                val resolved = streamResolver.resolveDirectOrRelay(nextTrack, System.currentTimeMillis())
                streamResolver.putCached(nextTrack.id, resolved)
            }
        }
    }

    private fun loadLyrics(track: Track) {
        lyricsController.load(track)
    }

    fun setUiForeground(foreground: Boolean) {
        if (isUiForeground == foreground) return
        isUiForeground = foreground
        if (foreground) {
            updatePositionFromController()
            if (_state.value.isPlaying) {
                startPositionTicker()
            }
            val current = _state.value.currentTrack
            if (current != null && _state.value.lyrics == null && !_state.value.isLyricsLoading) {
                loadLyrics(current)
            }
        } else {
            stopPositionTicker()
            if (_state.value.isLyricsLoading) {
                lyricsController.cancel(resetLyrics = false)
                _state.update { it.copy(isLyricsLoading = false) }
            }
        }
    }

    private fun startPositionTicker() {
        if (!isUiForeground) return
        if (positionTickerJob?.isActive == true) return
        positionTickerJob = scope.launch {
            while (isActive && isUiForeground) {
                updatePositionFromController()
                delay(200L)
            }
        }
    }

    private fun stopPositionTicker() {
        positionTickerJob?.cancel()
        positionTickerJob = null
    }

    private fun updatePositionFromController() {
        val controller = mediaController ?: return
        if (isRemoteSessionAttached()) return
        val pos = controller.currentPosition.coerceAtLeast(0L)
        val dur = controller.duration.takeIf { it > 0L } ?: _state.value.currentTrack?.durationMs ?: 0L
        _state.update { it.copy(positionMs = pos, durationMs = dur) }
    }

    fun release() {
        sleepTimerJob?.cancel()
        sleepTimerJob = null
        stopPositionTicker()
        stopUac2Session(updatePaused = false)
        resolveJob?.cancel()
        lyricsController.cancel()
        prefetchJob?.cancel()
        mediaController?.removeListener(playerListener)
        mediaController?.release()
        mediaController = null
    }
}
