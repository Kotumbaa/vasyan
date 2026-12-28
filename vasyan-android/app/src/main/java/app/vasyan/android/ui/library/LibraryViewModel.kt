package app.vasyan.android.ui.library

import android.content.Context
import android.net.Uri
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import app.vasyan.android.AppContainer
import app.vasyan.android.core.model.AuthSession
import app.vasyan.android.core.model.Track
import app.vasyan.android.core.model.UserPlaylist
import app.vasyan.android.playback.PlaybackPreferences
import app.vasyan.android.playback.PlaybackUiState
import app.vasyan.android.playback.PreferredPlatform
import app.vasyan.android.playback.RemotePlaybackState
import app.vasyan.android.playback.TrackDownloadState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class LibraryUiState(
    val playlists: List<UserPlaylist> = emptyList(),
    val likedTracks: List<Track> = emptyList(),
    val likedTracksCount: Int = 0,
    val recentTracks: List<Track> = emptyList(),
    val searchQuery: String = "",
    val isLoading: Boolean = true,
    val errorMessage: String? = null,
    val isImportingFiles: Boolean = false,
    val importStatus: String? = null,
    val isCreatePlaylistDialogOpen: Boolean = false,
    val isCreatingPlaylist: Boolean = false,
    val createPlaylistError: String? = null
)

class LibraryViewModel(
    private val container: AppContainer
) : ViewModel() {

    private val _state = MutableStateFlow(LibraryUiState())
    val state: StateFlow<LibraryUiState> = _state.asStateFlow()

    val likedTrackIds: StateFlow<Set<String>> = container.likedTrackIds
    val playbackState: StateFlow<PlaybackUiState> = container.playerController.state
    val downloadedTracks: StateFlow<List<Track>> = container.downloadManager.downloadedTracks
    val downloadStates: StateFlow<Map<String, TrackDownloadState>> = container.downloadManager.states
    val playbackPreferences: StateFlow<PlaybackPreferences> = container.playbackPreferencesStore.preferences
    val session: StateFlow<AuthSession?> = container.sessionStorage.sessionFlow
    val remoteState: StateFlow<RemotePlaybackState?> = container.lanConnectManager.remoteState
    val isLocalSlave: StateFlow<Boolean> = container.lanConnectManager.isLocalSlave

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

    fun stopDownloadBatch() {
        container.downloadManager.stopBatch()
    }

    fun importLocalAudioUris(context: Context, uris: List<Uri>) {
        if (uris.isEmpty()) return
        val appContext = context.applicationContext
        _state.update { it.copy(isImportingFiles = true, importStatus = "Импортируем файлы…") }
        viewModelScope.launch {
            var importedCount = 0
            for (uri in uris) {
                if (container.downloadManager.importLocalAudio(appContext, uri) != null) {
                    importedCount += 1
                }
            }
            _state.update {
                it.copy(
                    isImportingFiles = false,
                    importStatus = if (importedCount > 0) {
                        "Добавлено файлов · $importedCount"
                    } else {
                        "Не удалось добавить выбранные файлы"
                    }
                )
            }
        }
    }

    fun clearImportStatus() {
        _state.update { it.copy(importStatus = null) }
    }

    private var refreshJob: Job? = null

    fun playDownloaded(index: Int, shuffle: Boolean = false) {
        val tracks = downloadedTracks.value
        if (tracks.isNotEmpty()) {
            container.playerController.playQueue(
                tracks,
                startIndex = if (shuffle) tracks.indices.random() else index.coerceIn(0, tracks.lastIndex),
                shuffle = shuffle
            )
        }
    }

    init {
        refresh()
        viewModelScope.launch {
            container.playlistVersion.drop(1).collect {
                refresh()
            }
        }
    }

    fun refresh() {
        refreshJob?.cancel()
        _state.update { it.copy(isLoading = true, errorMessage = null) }

        refreshJob = viewModelScope.launch {
            runCatching {
                withContext(Dispatchers.IO) {
                    val playlistsDeferred = async { container.apiClient.listPlaylists() }
                    val likedDeferred = async {
                        val allLiked = mutableListOf<Track>()
                        var cursor: String? = null
                        var pages = 0
                        do {
                            val page = container.apiClient.listLikedTracks(limit = 100, cursor = cursor)
                            allLiked.addAll(page.items.map { it.track })
                            cursor = page.nextCursor
                            pages += 1
                        } while (!cursor.isNullOrBlank() && pages < 20)
                        allLiked.distinctBy { it.id }
                    }
                    val historyDeferred = async {
                        runCatching { container.apiClient.getHistory(limit = 25) }.getOrNull()
                    }
                    Triple(
                        playlistsDeferred.await(),
                        likedDeferred.await(),
                        historyDeferred.await()
                    )
                }
            }.onSuccess { (playlists, likedTracks, historyPage) ->
                val recentTracks = historyPage?.items
                    .orEmpty()
                    .map { it.track }
                    .distinctBy { it.id }

                container.seedLikedTrackIds(likedTracks, replace = false)
                container.updateCachedLikedTracks(likedTracks)
                container.updateCachedRecentTracks(recentTracks)
                container.downloadManager.promoteCachedTracks(likedTracks)

                _state.update {
                    it.copy(
                        playlists = playlists,
                        likedTracks = likedTracks,
                        likedTracksCount = likedTracks.size,
                        recentTracks = recentTracks,
                        isLoading = false,
                        errorMessage = null
                    )
                }
            }.onFailure { error ->
                _state.update {
                    it.copy(
                        isLoading = false,
                        errorMessage = error.message ?: "Не удалось загрузить медиатеку"
                    )
                }
            }
        }
    }

    fun onSearchQueryChange(query: String) {
        _state.update { it.copy(searchQuery = query) }
    }

    fun clearSearchQuery() {
        _state.update { it.copy(searchQuery = "") }
    }

    fun playAllLiked() {
        val tracks = _state.value.likedTracks
        if (tracks.isNotEmpty()) {
            container.playerController.playQueue(tracks, startIndex = 0, shuffle = false)
        }
    }

    fun playLikedTrack(track: Track) {
        val tracks = _state.value.likedTracks
        val index = tracks.indexOfFirst { it.id == track.id }.coerceAtLeast(0)
        if (tracks.isNotEmpty()) {
            container.playerController.playQueue(tracks, startIndex = index, shuffle = false)
        }
    }

    fun playRecentTrackAt(index: Int) {
        val tracks = _state.value.recentTracks
        if (index in tracks.indices) {
            container.playerController.playQueue(tracks, startIndex = index, shuffle = false)
        }
    }

    fun toggleLike(track: Track) {
        container.toggleLike(track)
    }

    fun openCreatePlaylistDialog() {
        _state.update {
            it.copy(
                isCreatePlaylistDialogOpen = true,
                createPlaylistError = null
            )
        }
    }

    fun dismissCreatePlaylistDialog() {
        if (_state.value.isCreatingPlaylist) return
        _state.update {
            it.copy(
                isCreatePlaylistDialogOpen = false,
                createPlaylistError = null
            )
        }
    }

    fun createPlaylist(title: String, description: String?) {
        if (_state.value.isCreatingPlaylist) return
        val trimmedTitle = title.trim()
        if (trimmedTitle.isEmpty()) {
            _state.update { it.copy(createPlaylistError = "Введите название плейлиста") }
            return
        }
        val trimmedDescription = description?.trim()?.takeIf { it.isNotEmpty() }

        _state.update { it.copy(isCreatingPlaylist = true, createPlaylistError = null) }

        viewModelScope.launch {
            runCatching {
                withContext(Dispatchers.IO) {
                    container.apiClient.createPlaylist(
                        title = trimmedTitle,
                        description = trimmedDescription
                    )
                }
            }.onSuccess { created ->
                _state.update { current ->
                    current.copy(
                        playlists = listOf(created) + current.playlists.filterNot { it.id == created.id },
                        isCreatingPlaylist = false,
                        isCreatePlaylistDialogOpen = false,
                        createPlaylistError = null
                    )
                }
                container.bumpPlaylistVersion()
            }.onFailure { error ->
                _state.update {
                    it.copy(
                        isCreatingPlaylist = false,
                        createPlaylistError = error.message ?: "Не удалось создать плейлист"
                    )
                }
            }
        }
    }

    fun logout() {
        container.apiClient.logout()
    }

    class Factory(private val container: AppContainer) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            return LibraryViewModel(container) as T
        }
    }
}
