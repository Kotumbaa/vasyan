package app.vasyan.android.ui.home

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import app.vasyan.android.AppContainer
import app.vasyan.android.core.model.AuthSession
import app.vasyan.android.core.model.DailyMixItem
import app.vasyan.android.core.model.Track
import app.vasyan.android.core.model.WaveVibe
import app.vasyan.android.playback.PlaybackPreferences
import app.vasyan.android.playback.PlaybackUiState
import app.vasyan.android.playback.PreferredPlatform
import app.vasyan.android.playback.RemotePlaybackState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class HomeUiState(
    val dailyMixes: List<DailyMixItem> = emptyList(),
    val popularTracks: List<Track> = emptyList(),
    val recentTracks: List<Track> = emptyList(),
    val likedTracks: List<Track> = emptyList(),
    val mostPlayedTracks: List<Track> = emptyList(),
    val isLoading: Boolean = true,
    val errorMessage: String? = null
) {
    val isEmpty: Boolean
        get() = dailyMixes.isEmpty() &&
            popularTracks.isEmpty() &&
            recentTracks.isEmpty() &&
            likedTracks.isEmpty() &&
            mostPlayedTracks.isEmpty()
}

class HomeViewModel(
    private val container: AppContainer
) : ViewModel() {

    private val _state = MutableStateFlow(HomeUiState())
    val state: StateFlow<HomeUiState> = _state.asStateFlow()

    val likedTrackIds: StateFlow<Set<String>> = container.likedTrackIds
    val playbackState: StateFlow<PlaybackUiState> = container.playerController.state
    val downloadedTracks: StateFlow<List<Track>> = container.downloadManager.downloadedTracks
    val playbackPreferences: StateFlow<PlaybackPreferences> = container.playbackPreferencesStore.preferences
    val session: StateFlow<AuthSession?> = container.sessionStorage.sessionFlow
    val remoteState: StateFlow<RemotePlaybackState?> = container.lanConnectManager.remoteState
    val isLocalSlave: StateFlow<Boolean> = container.lanConnectManager.isLocalSlave

    fun handoffToPhone() {
        container.lanConnectManager.handoffToPhone()
    }

    fun setHasPlatformPriority(enabled: Boolean) {
        container.playbackPreferencesStore.setHasPlatformPriority(enabled)
        container.playerController.clearStreamCache()
    }

    fun setPreferredPlatform(platform: PreferredPlatform) {
        container.playbackPreferencesStore.setPreferredPlatform(platform)
        container.playerController.clearStreamCache()
    }

    fun redownloadAllAndClearCache() {
        container.playerController.clearStreamCache()
        container.downloadManager.redownloadAll()
    }

    private var refreshJob: Job? = null

    init {
        refresh()
    }

    fun refresh() {
        refreshJob?.cancel()
        _state.update { it.copy(isLoading = true, errorMessage = null) }

        refreshJob = viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                val mixesDeferred = async { runCatching { container.apiClient.getDailyMixes() } }
                val popular7dDeferred = async {
                    runCatching { container.apiClient.getPopularTracks(window = "7d", limit = 20) }
                }
                val historyDeferred = async {
                    runCatching { container.apiClient.getHistory(limit = 20) }
                }
                val likedDeferred = async {
                    runCatching { container.apiClient.listLikedTracks(limit = 20) }
                }
                val popularAllDeferred = async {
                    runCatching { container.apiClient.getPopularTracks(window = "all", limit = 20) }
                }

                HomeFetchResult(
                    mixes = mixesDeferred.await(),
                    popular7d = popular7dDeferred.await(),
                    history = historyDeferred.await(),
                    liked = likedDeferred.await(),
                    popularAll = popularAllDeferred.await()
                )
            }

            val mixes = result.mixes.getOrNull()?.items.orEmpty()
            if (mixes.isNotEmpty()) {
                container.cacheDailyMixes(mixes)
            }
            val popularTracks = result.popular7d.getOrNull()?.items
                .orEmpty()
                .map { item ->
                    if (item.track.viewer == null && item.viewer != null) {
                        item.track.copy(viewer = item.viewer)
                    } else {
                        item.track
                    }
                }
            val recentTracks = result.history.getOrNull()?.items
                .orEmpty()
                .map { it.track }
                .distinctBy { it.id }
            val likedTracks = result.liked.getOrNull()?.items
                .orEmpty()
                .map { it.track }
            val mostPlayedTracks = result.popularAll.getOrNull()?.items
                .orEmpty()
                .map { item ->
                    if (item.track.viewer == null && item.viewer != null) {
                        item.track.copy(viewer = item.viewer)
                    } else {
                        item.track
                    }
                }

            val allTracks = buildList {
                addAll(popularTracks)
                addAll(recentTracks)
                addAll(likedTracks)
                addAll(mostPlayedTracks)
                mixes.forEach { addAll(it.tracks) }
            }
            if (allTracks.isNotEmpty()) {
                container.seedLikedTrackIds(allTracks, replace = false)
            }
            likedTracks.forEach { container.markTrackLiked(it.id, true) }

            val allFailed = result.mixes.isFailure &&
                result.popular7d.isFailure &&
                result.history.isFailure &&
                result.liked.isFailure &&
                result.popularAll.isFailure

            val firstError = result.popular7d.exceptionOrNull()
                ?: result.history.exceptionOrNull()
                ?: result.liked.exceptionOrNull()
                ?: result.mixes.exceptionOrNull()
                ?: result.popularAll.exceptionOrNull()

            _state.update {
                it.copy(
                    dailyMixes = mixes,
                    popularTracks = popularTracks,
                    recentTracks = recentTracks,
                    likedTracks = likedTracks,
                    mostPlayedTracks = mostPlayedTracks,
                    isLoading = false,
                    errorMessage = if (allFailed) {
                        firstError?.message ?: "Не удалось загрузить ленту"
                    } else {
                        null
                    }
                )
            }
        }
    }

    fun playPopularTrackAt(index: Int) {
        val tracks = _state.value.popularTracks
        if (index in tracks.indices) {
            container.playerController.playQueue(tracks, startIndex = index, shuffle = false)
        }
    }

    fun playRecentTrackAt(index: Int) {
        val tracks = _state.value.recentTracks
        if (index in tracks.indices) {
            container.playerController.playQueue(tracks, startIndex = index, shuffle = false)
        }
    }

    fun playLikedTrackAt(index: Int) {
        val tracks = _state.value.likedTracks
        if (index in tracks.indices) {
            container.playerController.playQueue(tracks, startIndex = index, shuffle = false)
        }
    }

    fun playMostPlayedTrackAt(index: Int) {
        val tracks = _state.value.mostPlayedTracks
        if (index in tracks.indices) {
            container.playerController.playQueue(tracks, startIndex = index, shuffle = false)
        }
    }

    fun playDailyMix(mix: DailyMixItem) {
        if (mix.tracks.isNotEmpty()) {
            container.playerController.playQueue(mix.tracks, startIndex = 0, shuffle = false)
        }
    }

    fun startOrToggleMyWave(vibe: WaveVibe) {
        val current = container.playerController.state.value
        if (current.isWaveActive && current.waveVibe == vibe.id) {
            container.playerController.togglePlayPause()
        } else {
            container.playerController.startMyWave(vibe.id)
        }
    }

    fun selectWaveVibe(vibe: WaveVibe) {
        container.playerController.setWaveVibe(vibe.id)
    }

    fun toggleLike(track: Track) {
        container.toggleLike(track)
    }

    private data class HomeFetchResult(
        val mixes: Result<app.vasyan.android.core.model.DailyMixesResponse>,
        val popular7d: Result<app.vasyan.android.core.model.PopularTracksResponse>,
        val history: Result<app.vasyan.android.core.model.PlaybackHistoryResponse>,
        val liked: Result<app.vasyan.android.core.model.LikedTracksPage>,
        val popularAll: Result<app.vasyan.android.core.model.PopularTracksResponse>
    )

    class Factory(private val container: AppContainer) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            return HomeViewModel(container) as T
        }
    }
}
