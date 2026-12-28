package app.vasyan.android.playback

import android.content.Intent
import androidx.annotation.OptIn
import kotlin.math.pow
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.cache.Cache
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.CacheSpan
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import androidx.media3.exoplayer.DecoderReuseEvaluation
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.analytics.AnalyticsListener
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import app.vasyan.android.VasyanApplication
import app.vasyan.android.R
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

class VasyanPlaybackService : MediaSessionService() {

    private var mediaSession: MediaSession? = null
    private var audioCache: SimpleCache? = null
    private var chunkedDataSourceFactory: ChunkedGoogleVideoDataSource.Factory? = null
    private var exoPlayer: ExoPlayer? = null
    private var remotePlayer: RemoteMediaPlayer? = null
    private var usbUac2Player: UsbUac2MediaPlayer? = null
    private var usbUac2ControllerRef: UsbUac2Controller? = null
    private var lastSyncedUac2PosMs: Long = Long.MIN_VALUE
    private var serviceScope: CoroutineScope? = null
    private var exoPlayerListener: Player.Listener? = null
    private var analyticsListener: AnalyticsListener? = null
    private var usbBitPerfectManagerRef: UsbBitPerfectManager? = null
    private var lastAppliedLoudnessDb: Float? = null
    private var playerControllerRef: PlayerController? = null
    private var downloadManagerRef: TrackDownloadManager? = null
    private var activeCacheKey: String? = null
    private var activeCacheListener: Cache.Listener? = null

    @OptIn(UnstableApi::class)
    override fun onCreate() {
        super.onCreate()

        val container = (applicationContext as VasyanApplication).container
        val lanConnectManager = container.lanConnectManager
        val playerController = container.playerController
        playerControllerRef = playerController

        val cacheDir = File(cacheDir, "audio_cache")
        val cache = SimpleCache(
            cacheDir,
            LeastRecentlyUsedCacheEvictor(AUDIO_CACHE_MAX_BYTES),
            StandaloneDatabaseProvider(this),
        )
        audioCache = cache
        val downloadManager = container.downloadManager
        downloadManagerRef = downloadManager
        downloadManager.attachAudioCache { audioCache }

        val dataSourceFactory = ChunkedGoogleVideoDataSource.Factory()
        chunkedDataSourceFactory = dataSourceFactory
        val cacheDataSourceFactory = CacheDataSource.Factory()
            .setCache(cache)
            .setUpstreamDataSourceFactory(dataSourceFactory)
            .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)

        val audioAttributes = AudioAttributes.Builder()
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .setUsage(C.USAGE_MEDIA)
            .build()

        val loadControl = DefaultLoadControl.Builder()
            .setBufferDurationsMs(
                /* minBufferMs = */ 15_000,
                /* maxBufferMs = */ 50_000,
                /* bufferForPlaybackMs = */ 250,
                /* bufferForPlaybackAfterRebufferMs = */ 500,
            )
            .build()

        val player = ExoPlayer.Builder(this)
            .setLoadControl(loadControl)
            .setMediaSourceFactory(
                DefaultMediaSourceFactory(LocalFirstDataSource.Factory(cacheDataSourceFactory))
                    .setLoadErrorHandlingPolicy(DefaultLoadErrorHandlingPolicy(/* minimumLoadableRetryCount = */ 6))
            )
            .setAudioAttributes(audioAttributes, /* handleAudioFocus = */ true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        exoPlayer = player

        val remote = RemoteMediaPlayer(lanConnectManager)
        remotePlayer = remote

        val uac2Controller = container.usbUac2Controller
        usbUac2ControllerRef = uac2Controller
        val uac2Player = UsbUac2MediaPlayer(playerController, uac2Controller)
        usbUac2Player = uac2Player

        mediaSession = MediaSession.Builder(this, player)
            .build()
        playerController.platformSessionToken = mediaSession?.platformToken

        playerController.onBeforeLocalPlayback = {
            val session = mediaSession
            if (session != null && session.player !== player) {
                session.setPlayer(player)
            }
        }
        playerController.onApplyLoudnessDb = { loudnessDb ->
            applyLoudnessNormalization(player, loudnessDb)
        }
        playerController.onClearAudioCache = {
            serviceScope?.launch(Dispatchers.IO) {
                val c = audioCache ?: return@launch
                runCatching {
                    c.keys.toList().forEach { key ->
                        c.removeResource(key)
                    }
                }
            }
        }

        val listener = object : Player.Listener {
            override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
                syncSessionPlayer(
                    lanConnectManager.remoteState.value,
                    usbUac2ControllerRef?.state?.value ?: UsbUac2UiState(),
                    playerController.state.value,
                )
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                syncSessionPlayer(
                    lanConnectManager.remoteState.value,
                    usbUac2ControllerRef?.state?.value ?: UsbUac2UiState(),
                    playerController.state.value,
                )
            }
        }
        exoPlayerListener = listener
        player.addListener(listener)

        val usbManager = container.usbBitPerfectManager
        usbBitPerfectManagerRef = usbManager
        usbManager.setEnabled(container.playbackPreferencesStore.preferences.value.usbBitPerfectEnabled)
        usbManager.start()

        val usbAnalytics = object : AnalyticsListener {
            override fun onAudioInputFormatChanged(
                eventTime: AnalyticsListener.EventTime,
                format: Format,
                decoderReuseEvaluation: DecoderReuseEvaluation?,
            ) {
                usbManager.onTrackAudioFormat(
                    sampleRate = format.sampleRate,
                    channelCount = format.channelCount,
                    pcmEncoding = format.pcmEncoding,
                    mimeType = format.sampleMimeType,
                )
            }

            override fun onAudioTrackInitialized(
                eventTime: AnalyticsListener.EventTime,
                audioTrackConfig: AudioSink.AudioTrackConfig,
            ) {
                usbManager.onAudioTrackOpened(
                    sampleRate = audioTrackConfig.sampleRate,
                    encoding = audioTrackConfig.encoding,
                    offload = audioTrackConfig.offload,
                )
            }
        }
        analyticsListener = usbAnalytics
        player.addAnalyticsListener(usbAnalytics)

        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        serviceScope = scope
        scope.launch {
            container.playbackPreferencesStore.preferences
                .map { it.usbBitPerfectEnabled }
                .distinctUntilChanged()
                .collect { enabled ->
                    usbManager.setEnabled(enabled)
                }
        }
        scope.launch {
            usbManager.status
                .map { it.isBitPerfectActive }
                .distinctUntilChanged()
                .collect {
                    applyLoudnessNormalization(player, lastAppliedLoudnessDb)
                }
        }
        scope.launch {
            var previousTrack = playerController.state.value.currentTrack
            playerController.state
                .map { it.currentTrack }
                .distinctUntilChanged { a, b -> a?.id == b?.id }
                .collect { track ->
                    val prev = previousTrack
                    previousTrack = track
                    if (prev != null && container.likedTrackIds.value.contains(prev.id)) {
                        downloadManager.promoteFromCacheIfAvailable(prev)
                    }
                    detachActiveCacheListener()
                    if (track != null && track.id.isNotBlank()) {
                        if (container.likedTrackIds.value.contains(track.id)) {
                            downloadManager.promoteFromCacheIfAvailable(track)
                        }
                        val key = "track_${track.id}"
                        val listener = object : Cache.Listener {
                            override fun onSpanAdded(cache: Cache, span: CacheSpan) {
                                if (container.likedTrackIds.value.contains(track.id) &&
                                    !downloadManager.isDownloaded(track.id)
                                ) {
                                    downloadManager.promoteFromCacheIfAvailable(track)
                                }
                            }

                            override fun onSpanRemoved(cache: Cache, span: CacheSpan) = Unit

                            override fun onSpanTouched(
                                cache: Cache,
                                oldSpan: CacheSpan,
                                newSpan: CacheSpan,
                            ) = Unit
                        }
                        runCatching {
                            cache.addListener(key, listener)
                            activeCacheKey = key
                            activeCacheListener = listener
                        }
                    }
                }
        }
        scope.launch {
            combine(
                lanConnectManager.remoteState,
                uac2Controller.state,
                playerController.state.distinctUntilChanged { prev, next ->
                    prev.currentTrack?.id == next.currentTrack?.id &&
                        prev.isPlaying == next.isPlaying &&
                        prev.isBuffering == next.isBuffering &&
                        prev.durationMs == next.durationMs &&
                        (next.isPlaying && kotlin.math.abs(next.positionMs - lastSyncedUac2PosMs) <= 1_500L ||
                            prev.positionMs == next.positionMs)
                }
            ) { remoteState, uac2State, playbackState ->
                Triple(remoteState, uac2State, playbackState)
            }.collect { (remoteState, uac2State, playbackState) ->
                syncSessionPlayer(remoteState, uac2State, playbackState)
            }
        }
        syncSessionPlayer(
            lanConnectManager.remoteState.value,
            uac2Controller.state.value,
            playerController.state.value,
        )

        val notificationProvider = DefaultMediaNotificationProvider.Builder(this)
            .setChannelId(NOTIFICATION_CHANNEL_ID)
            .setChannelName(R.string.playback_notification_channel_name)
            .build()
            .apply {
                setSmallIcon(R.drawable.ic_vasyan_notification)
            }
        setMediaNotificationProvider(notificationProvider)
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? {
        return mediaSession
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        val player = mediaSession?.player
        if (player == null ||
            !player.playWhenReady ||
            player.mediaItemCount == 0 ||
            player.playbackState == Player.STATE_ENDED
        ) {
            stopSelf()
        }
    }

    private fun syncSessionPlayer(
        remoteState: RemotePlaybackState?,
        uac2State: UsbUac2UiState,
        playbackState: PlaybackUiState,
    ) {
        val session = mediaSession ?: return
        val local = exoPlayer ?: return
        val remote = remotePlayer ?: return
        val uac2 = usbUac2Player ?: return

        if (uac2State.isActive) {
            lastSyncedUac2PosMs = playbackState.positionMs
            uac2.updateState(
                UsbUac2SessionSnapshot(
                    track = playbackState.currentTrack,
                    isPlaying = uac2State.isPlaying,
                    positionMs = playbackState.positionMs,
                    durationMs = playbackState.durationMs,
                    volume = uac2State.volume,
                )
            )
            if (session.player !== uac2) {
                session.setPlayer(uac2)
            }
            return
        }

        uac2.updateState(null)
        lastSyncedUac2PosMs = Long.MIN_VALUE

        val isLocalBuffering = playbackState.isBuffering
        val isLocalActive = local.playWhenReady ||
            local.playbackState == Player.STATE_BUFFERING ||
            isLocalBuffering

        val shouldUseRemote = !isLocalActive &&
            remoteState?.track != null &&
            (remoteState.isPlaying || remoteState.isSlave || session.player === remote)

        if (shouldUseRemote) {
            remote.updateState(remoteState)
            if (session.player !== remote) {
                session.setPlayer(remote)
            }
        } else {
            if (remoteState?.track == null) {
                remote.updateState(null)
            }
            if (session.player !== local) {
                session.setPlayer(local)
            }
        }
    }

    @OptIn(UnstableApi::class)
    private fun detachActiveCacheListener() {
        val key = activeCacheKey
        val listener = activeCacheListener
        activeCacheKey = null
        activeCacheListener = null
        if (key != null && listener != null) {
            runCatching { audioCache?.removeListener(key, listener) }
        }
    }

    @OptIn(UnstableApi::class)
    override fun onDestroy() {
        detachActiveCacheListener()
        downloadManagerRef?.attachAudioCache(null)
        downloadManagerRef = null
        serviceScope?.cancel()
        serviceScope = null
        playerControllerRef?.platformSessionToken = null
        playerControllerRef?.onBeforeLocalPlayback = null
        playerControllerRef?.onApplyLoudnessDb = null
        playerControllerRef?.onClearAudioCache = null
        playerControllerRef = null
        exoPlayerListener?.let { listener ->
            exoPlayer?.removeListener(listener)
        }
        exoPlayerListener = null
        analyticsListener?.let { listener ->
            exoPlayer?.removeAnalyticsListener(listener)
        }
        analyticsListener = null
        usbBitPerfectManagerRef?.stop()
        usbBitPerfectManagerRef = null
        mediaSession?.run {
            release()
            mediaSession = null
        }
        exoPlayer?.release()
        exoPlayer = null
        remotePlayer?.release()
        remotePlayer = null
        usbUac2Player?.release()
        usbUac2Player = null
        usbUac2ControllerRef = null
        audioCache?.release()
        audioCache = null
        chunkedDataSourceFactory?.release()
        chunkedDataSourceFactory = null
        super.onDestroy()
    }

    private fun applyLoudnessNormalization(player: ExoPlayer, loudnessDb: Float?) {
        lastAppliedLoudnessDb = loudnessDb
        if (usbBitPerfectManagerRef?.status?.value?.isBitPerfectActive == true) {
            player.volume = 1.0f
            return
        }
        player.volume = if (loudnessDb != null && loudnessDb.isFinite()) {
            10f.pow(-loudnessDb / 20f).coerceIn(0.25f, 1.0f)
        } else {
            0.90f
        }
    }

    companion object {
        const val NOTIFICATION_CHANNEL_ID = "vasyan_playback"
        private const val AUDIO_CACHE_MAX_BYTES = 512L * 1024L * 1024L
    }
}
