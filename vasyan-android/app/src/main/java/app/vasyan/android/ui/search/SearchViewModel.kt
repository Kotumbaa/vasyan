package app.vasyan.android.ui.search

import android.content.Context
import android.net.Uri
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import app.vasyan.android.AppContainer
import app.vasyan.android.core.model.SearchResult
import app.vasyan.android.core.model.Track
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json

enum class SearchCatalogSource(val label: String, val apiParam: String?) {
    SPOTIFY("Spotify", "spotify"),
    YOUTUBE("YouTube", null)
}

data class SearchUiState(
    val query: String = "",
    val source: SearchCatalogSource = SearchCatalogSource.SPOTIFY,
    val tracks: List<Track> = emptyList(),
    val artists: List<SearchResult.ArtistItem> = emptyList(),
    val albums: List<SearchResult.AlbumItem> = emptyList(),
    val playlists: List<SearchResult.PlaylistItem> = emptyList(),
    val history: List<String> = emptyList(),
    val detectedPlaylistId: String? = null,
    val detectedSpotifyPlaylistUrl: String? = null,
    val isLoading: Boolean = false,
    val errorMessage: String? = null
)

@OptIn(FlowPreview::class)
class SearchViewModel(
    private val container: AppContainer,
    context: Context? = null
) : ViewModel() {

    private val prefs = context?.applicationContext?.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val json = Json { ignoreUnknownKeys = true }
    private val listSerializer = ListSerializer(String.serializer())

    private val _state = MutableStateFlow(SearchUiState())
    val state: StateFlow<SearchUiState> = _state.asStateFlow()

    val likedTrackIds: StateFlow<Set<String>> = container.likedTrackIds
    val downloadedTracks: StateFlow<List<Track>> = container.downloadManager.downloadedTracks
    val cachedLikedTracks: StateFlow<List<Track>> = container.cachedLikedTracks
    val cachedRecentTracks: StateFlow<List<Track>> = container.cachedRecentTracks

    private val queryFlow = MutableStateFlow("")
    private val sourceFlow = MutableStateFlow(SearchCatalogSource.SPOTIFY)
    private val retryTrigger = MutableStateFlow(0)

    private data class CachedSearchEntry(
        val key: String,
        val items: List<SearchResult>,
        val timestampMs: Long
    )
    private val recentResults = ArrayList<CachedSearchEntry>()
    private var activeHistoryKey: String = historyKeyFor(null)

    init {
        viewModelScope.launch {
            container.sessionStorage.sessionFlow.collect { session ->
                val nextKey = historyKeyFor(session?.user?.id)
                if (nextKey != activeHistoryKey) {
                    activeHistoryKey = nextKey
                    recentResults.clear()
                    _state.update { it.copy(history = loadHistory(nextKey)) }
                } else if (_state.value.history.isEmpty()) {
                    _state.update { it.copy(history = loadHistory(nextKey)) }
                }
            }
        }
        viewModelScope.launch {
            combine(
                queryFlow.debounce(180L),
                sourceFlow,
                retryTrigger
            ) { rawQuery, source, retry -> Triple(rawQuery.trim(), source, retry) }
                .distinctUntilChanged()
                .collectLatest { (trimmed, source, _) ->
                    if (trimmed.isEmpty() || isSpotifyPlaylistUrl(trimmed) || extractYoutubePlaylistId(trimmed) != null) {
                        _state.update {
                            it.copy(
                                tracks = emptyList(),
                                artists = emptyList(),
                                albums = emptyList(),
                                playlists = emptyList(),
                                isLoading = false,
                                errorMessage = null
                            )
                        }
                        return@collectLatest
                    }
                    performSearch(trimmed, source)
                }
        }
    }

    private fun historyKeyFor(userId: String?): String =
        "search.history.${userId?.takeIf { it.isNotBlank() } ?: "guest"}"

    private fun loadHistory(key: String): List<String> {
        val raw = prefs?.getString(key, null) ?: return emptyList()
        return runCatching { json.decodeFromString(listSerializer, raw) }.getOrDefault(emptyList())
    }

    private fun saveHistory(entries: List<String>) {
        val trimmed = entries.take(MAX_HISTORY_ITEMS)
        _state.update { it.copy(history = trimmed) }
        prefs?.edit()?.putString(activeHistoryKey, json.encodeToString(listSerializer, trimmed))?.apply()
    }

    fun rememberCurrentQuery() {
        val q = _state.value.query.trim()
        if (q.isEmpty() || q.length > 180 || q.contains("/") ||
            q.startsWith("spotify:", ignoreCase = true) ||
            extractYoutubePlaylistId(q) != null || isSpotifyPlaylistUrl(q)
        ) return
        val older = _state.value.history.filterNot { it.equals(q, ignoreCase = true) }
        saveHistory(listOf(q) + older)
    }

    fun selectHistoryQuery(value: String) {
        val older = _state.value.history.filterNot { it.equals(value, ignoreCase = true) }
        saveHistory(listOf(value) + older)
        onQueryChange(value)
    }

    fun removeHistoryQuery(value: String) {
        saveHistory(_state.value.history.filterNot { it == value })
        recentResults.removeAll { it.key.endsWith("/$value") }
    }

    fun clearHistory() {
        saveHistory(emptyList())
        recentResults.clear()
    }

    fun submitSearch() {
        rememberCurrentQuery()
        retryTrigger.update { it + 1 }
    }

    fun onQueryChange(query: String) {
        val trimmed = query.trim()
        val spotifyUrl = trimmed.takeIf { isSpotifyPlaylistUrl(it) }
        val ytPlaylistId = if (spotifyUrl == null) extractYoutubePlaylistId(trimmed) else null
        _state.update {
            it.copy(
                query = query,
                detectedPlaylistId = ytPlaylistId,
                detectedSpotifyPlaylistUrl = spotifyUrl,
                errorMessage = null
            )
        }
        queryFlow.value = query
    }

    fun onSourceChange(source: SearchCatalogSource) {
        if (_state.value.source == source) return
        _state.update { it.copy(source = source, errorMessage = null) }
        sourceFlow.value = source
    }

    fun clearQuery() {
        onQueryChange("")
    }

    fun computeLocalMatches(query: String): List<Track> {
        val trimmed = query.trim()
        if (trimmed.isEmpty() || trimmed.contains("://")) return emptyList()
        val seen = HashSet<String>()
        val matches = ArrayList<Track>(5)
        val pools = listOf(
            downloadedTracks.value,
            cachedLikedTracks.value,
            cachedRecentTracks.value
        )
        for (pool in pools) {
            for (track in pool) {
                if (seen.add(track.id)) {
                    val haystack = "${track.title} ${track.artistNames}"
                    if (haystack.contains(trimmed, ignoreCase = true)) {
                        matches.add(track)
                        if (matches.size == 5) return matches
                    }
                }
            }
        }
        return matches
    }

    private suspend fun performSearch(query: String, source: SearchCatalogSource) {
        val cacheKey = "${source.name}/$query"
        val now = System.currentTimeMillis()
        recentResults.removeAll { now - it.timestampMs > CACHE_TTL_MS }
        val cached = recentResults.firstOrNull { it.key == cacheKey }
        if (cached != null) {
            applyResults(cached.items)
            if (now - cached.timestampMs < FRESH_CACHE_MS) {
                return
            }
        } else {
            _state.update { it.copy(isLoading = true, errorMessage = null) }
        }

        try {
            val items = withContext(Dispatchers.IO) {
                val vasyanItems = try {
                    container.apiClient.search(
                        query = query,
                        type = "all",
                        source = source.apiParam
                    ).items
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Throwable) {
                    emptyList()
                }

                if (vasyanItems.isNotEmpty() || source == SearchCatalogSource.SPOTIFY) {
                    vasyanItems
                } else {
                    container.innertubeClient.search(query = query, type = "track")
                }
            }
            if (items.isNotEmpty()) {
                recentResults.removeAll { it.key == cacheKey }
                recentResults.add(0, CachedSearchEntry(cacheKey, items, System.currentTimeMillis()))
                while (recentResults.size > MAX_CACHE_ENTRIES) {
                    recentResults.removeAt(recentResults.lastIndex)
                }
            }
            applyResults(items)
        } catch (e: CancellationException) {
            throw e
        } catch (error: Throwable) {
            _state.update {
                it.copy(
                    isLoading = false,
                    errorMessage = error.message ?: "Ошибка поиска"
                )
            }
        }
    }

    private fun applyResults(items: List<SearchResult>) {
        val tracks = items.filterIsInstance<SearchResult.TrackItem>().map { it.toTrack() }
        val artists = items.filterIsInstance<SearchResult.ArtistItem>()
        val albums = items.filterIsInstance<SearchResult.AlbumItem>()
        val playlists = items.filterIsInstance<SearchResult.PlaylistItem>()
        container.seedLikedTrackIds(tracks)
        _state.update {
            it.copy(
                tracks = tracks,
                artists = artists,
                albums = albums,
                playlists = playlists,
                isLoading = false,
                errorMessage = null
            )
        }
    }

    fun playTrackAt(index: Int, sourceList: List<Track> = _state.value.tracks, remember: Boolean = true) {
        if (remember) rememberCurrentQuery()
        if (index in sourceList.indices) {
            container.playerController.playQueue(sourceList, startIndex = index, shuffle = false)
        }
    }

    fun toggleLike(track: Track) {
        container.toggleLike(track)
    }

    private fun isSpotifyPlaylistUrl(input: String): Boolean =
        input.contains("open.spotify.com/playlist/", ignoreCase = true) ||
            input.contains("spotify.link/", ignoreCase = true)

    private fun extractYoutubePlaylistId(input: String): String? {
        val uri = runCatching { Uri.parse(input) }.getOrNull() ?: return null
        val listParam = uri.getQueryParameter("list")?.trim()
        if (!listParam.isNullOrBlank() && listParam.length in 10..128) return listParam
        return null
    }

    class Factory(
        private val container: AppContainer,
        private val context: Context? = null
    ) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            return SearchViewModel(container, context) as T
        }
    }

    companion object {
        private const val PREFS_NAME = "vasyan_search_history"
        private const val MAX_HISTORY_ITEMS = 12
        private const val MAX_CACHE_ENTRIES = 12
        private const val CACHE_TTL_MS = 90_000L
        private const val FRESH_CACHE_MS = 30_000L
    }
}
