package app.vasyan.android

import android.content.Context
import android.os.Build
import app.vasyan.android.core.AppUpdateChecker
import app.vasyan.android.core.AppUpdateInfo
import app.vasyan.android.core.AppUpdateState
import app.vasyan.android.core.RustCoreBridge
import app.vasyan.android.core.crypto.WasmRequestSigner
import app.vasyan.android.core.model.DailyMixItem
import app.vasyan.android.core.model.Track
import java.util.concurrent.ConcurrentHashMap
import app.vasyan.android.core.network.HumanCheckProvider
import app.vasyan.android.core.network.HumanCheckRequest
import app.vasyan.android.core.network.HumanCheckResult
import app.vasyan.android.core.network.InnertubeClient
import app.vasyan.android.core.network.VasyanApiClient
import app.vasyan.android.data.EncryptedSessionStorage
import app.vasyan.android.playback.LanConnectManager
import app.vasyan.android.playback.PlaybackPreferencesStore
import app.vasyan.android.playback.PlayerController
import app.vasyan.android.playback.TrackDownloadManager
import app.vasyan.android.playback.TrackLoudnessStore
import app.vasyan.android.playback.UsbBitPerfectManager
import app.vasyan.android.playback.UsbUac2Controller
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

class AppContainer(context: Context) {
    private val appContext = context.applicationContext
    private val appScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    val userAgent: String =
        "Mozilla/5.0 (Linux; Android ${Build.VERSION.RELEASE ?: "14"}; ${Build.MODEL ?: "Android"}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"

    private val _pendingHumanCheck = MutableStateFlow<HumanCheckRequest?>(null)
    val pendingHumanCheck: StateFlow<HumanCheckRequest?> = _pendingHumanCheck.asStateFlow()
    private var pendingHumanCheckDeferred: CompletableDeferred<HumanCheckResult?>? = null
    private val humanCheckLock = Any()

    private val _availableUpdate = MutableStateFlow<AppUpdateInfo?>(null)
    val availableUpdate: StateFlow<AppUpdateInfo?> = _availableUpdate.asStateFlow()

    init {
        appScope.launch {
            val state = AppUpdateChecker.checkForUpdate()
            if (state is AppUpdateState.Available) {
                _availableUpdate.value = state.info
            }
        }
    }

    fun dismissAvailableUpdate() {
        _availableUpdate.value = null
    }

    val apiBaseUrl: String = BuildConfig.VASYAN_API_BASE_URL
    val sessionStorage = EncryptedSessionStorage(appContext)
    val signer = WasmRequestSigner()
    val apiClient = VasyanApiClient(
        sessionStorage = sessionStorage,
        signer = signer,
        baseUrl = apiBaseUrl,
        clientVersion = "${BuildConfig.VERSION_NAME}-android",
        platform = "android",
        userAgent = userAgent,
        humanCheckProvider = HumanCheckProvider { request ->
            requestHumanCheck(request)
        },
        rawHttpExecutor = RustCoreBridge.createHttpExecutor(apiBaseUrl),
    )
    val innertubeClient = InnertubeClient()

    val playbackPreferencesStore = PlaybackPreferencesStore(appContext)
    val usbBitPerfectManager = UsbBitPerfectManager(appContext)
    val usbUac2Controller = UsbUac2Controller(
        context = appContext,
        preferencesStore = playbackPreferencesStore,
        scope = appScope,
    ).apply {
        start()
    }

    val loudnessStore = TrackLoudnessStore(
        context = appContext,
        scope = appScope
    )

    val downloadManager = TrackDownloadManager(
        context = appContext,
        innertubeClient = innertubeClient,
        apiClient = apiClient,
        scope = appScope,
        loudnessStore = loudnessStore,
        playbackPreferencesStore = playbackPreferencesStore
    )

    val playerController = PlayerController(
        context = appContext,
        apiClient = apiClient,
        innertubeClient = innertubeClient,
        scope = appScope,
        loudnessStore = loudnessStore,
        playbackPreferencesStore = playbackPreferencesStore
    ).also {
        it.downloadManager = downloadManager
        it.attachUsbUac2Controller(usbUac2Controller)
    }

    val lanConnectManager = LanConnectManager(
        context = appContext,
        sessionFlow = sessionStorage.sessionFlow,
        playerController = playerController,
        scope = appScope
    ).apply {
        start()
    }

    private val _likedTrackIds = MutableStateFlow<Set<String>>(emptySet())
    val likedTrackIds: StateFlow<Set<String>> = _likedTrackIds.asStateFlow()

    private val _cachedLikedTracks = MutableStateFlow<List<Track>>(emptyList())
    val cachedLikedTracks: StateFlow<List<Track>> = _cachedLikedTracks.asStateFlow()

    private val _cachedRecentTracks = MutableStateFlow<List<Track>>(emptyList())
    val cachedRecentTracks: StateFlow<List<Track>> = _cachedRecentTracks.asStateFlow()

    private val _playlistVersion = MutableStateFlow(0)
    val playlistVersion: StateFlow<Int> = _playlistVersion.asStateFlow()

    fun updateCachedLikedTracks(tracks: List<Track>) {
        _cachedLikedTracks.value = tracks
    }

    fun updateCachedRecentTracks(tracks: List<Track>) {
        _cachedRecentTracks.value = tracks
    }

    fun bumpPlaylistVersion() {
        _playlistVersion.update { it + 1 }
    }

    private val cachedDailyMixes = ConcurrentHashMap<String, DailyMixItem>()

    fun cacheDailyMixes(mixes: List<DailyMixItem>) {
        mixes.forEach { cachedDailyMixes[it.id] = it }
    }

    fun getCachedDailyMix(id: String): DailyMixItem? = cachedDailyMixes[id]

    fun setUiForeground(isForeground: Boolean) {
        playerController.setUiForeground(isForeground)
        lanConnectManager.setUiForeground(isForeground)
    }

    private suspend fun requestHumanCheck(request: HumanCheckRequest): HumanCheckResult? {
        val deferred = CompletableDeferred<HumanCheckResult?>()
        synchronized(humanCheckLock) {
            pendingHumanCheckDeferred?.complete(null)
            pendingHumanCheckDeferred = deferred
            _pendingHumanCheck.value = request
        }
        return deferred.await()
    }

    fun submitHumanCheckResult(token: String?, clearanceCookie: String?) {
        val result = if (token.isNullOrBlank() && clearanceCookie.isNullOrBlank()) {
            null
        } else {
            HumanCheckResult(token = token, clearanceCookie = clearanceCookie)
        }
        synchronized(humanCheckLock) {
            pendingHumanCheckDeferred?.complete(result)
            pendingHumanCheckDeferred = null
            _pendingHumanCheck.value = null
        }
    }

    fun cancelHumanCheck() {
        synchronized(humanCheckLock) {
            pendingHumanCheckDeferred?.complete(null)
            pendingHumanCheckDeferred = null
            _pendingHumanCheck.value = null
        }
    }

    fun seedLikedTrackIds(tracks: List<Track>, replace: Boolean = false) {
        val liked = tracks.filter { it.isLiked }.mapTo(mutableSetOf()) { it.id }
        _likedTrackIds.update { current ->
            if (replace) liked else current + liked
        }
    }

    fun markTrackLiked(trackId: String, liked: Boolean) {
        _likedTrackIds.update { current ->
            if (liked) current + trackId else current - trackId
        }
    }

    fun toggleLike(track: Track) {
        val currentlyLiked = _likedTrackIds.value.contains(track.id)
        val targetLiked = !currentlyLiked
        markTrackLiked(track.id, targetLiked)
        if (targetLiked) {
            downloadManager.promoteFromCacheIfAvailable(track)
        }

        appScope.launch(Dispatchers.IO) {
            runCatching {
                if (targetLiked) {
                    apiClient.likeTrack(track.id, trackSnapshot = track)
                } else {
                    apiClient.unlikeTrack(track.id)
                }
            }.onFailure {
                // Revert optimistic update on failure
                markTrackLiked(track.id, currentlyLiked)
            }
        }
    }
}
