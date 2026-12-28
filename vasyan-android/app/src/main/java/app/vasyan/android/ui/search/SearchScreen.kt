package app.vasyan.android.ui.search

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.SystemUpdateAlt
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.vasyan.android.AppContainer
import app.vasyan.android.R
import app.vasyan.android.core.model.SearchResult
import app.vasyan.android.ui.components.TrackListSkeleton
import app.vasyan.android.ui.components.TrackRow
import app.vasyan.android.ui.components.VasyanCoverArt
import app.vasyan.android.ui.components.VasyanPanel
import app.vasyan.android.ui.library.LibraryCoverRail
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.VasyanShapes
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

private enum class SearchContentPhase {
    LOADING,
    ERROR,
    BLANK,
    DIRECT_LINK,
    EMPTY,
    RESULTS
}

private enum class SearchFilter(val label: String) {
    ALL("Все"),
    TRACKS("Треки"),
    ARTISTS("Артисты"),
    ALBUMS("Альбомы"),
    PLAYLISTS("Плейлисты")
}

@Composable
fun SearchScreen(
    viewModel: SearchViewModel,
    container: AppContainer,
    onOpenArtist: (String) -> Unit = {},
    onOpenAlbum: (String) -> Unit = {},
    onOpenCatalogPlaylist: (String) -> Unit = {},
    onOpenImportPlaylist: () -> Unit = {},
    bottomContentPadding: PaddingValues = PaddingValues(0.dp)
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val likedIds by container.likedTrackIds.collectAsStateWithLifecycle()
    val downloadedTracks by viewModel.downloadedTracks.collectAsStateWithLifecycle()
    val cachedLikedTracks by viewModel.cachedLikedTracks.collectAsStateWithLifecycle()
    val cachedRecentTracks by viewModel.cachedRecentTracks.collectAsStateWithLifecycle()
    val currentPlayingTrackId by remember(container) {
        container.playerController.state.map { it.currentTrack?.id }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(initialValue = container.playerController.state.value.currentTrack?.id)

    var selectedFilter by rememberSaveable { mutableStateOf(SearchFilter.ALL) }
    var confirmClearHistory by remember { mutableStateOf(false) }

    val reducedMotion = rememberReducedMotion()
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    val normalDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_NORMAL
    val focusManager = LocalFocusManager.current
    val listState = rememberLazyListState()

    LaunchedEffect(listState.isScrollInProgress) {
        if (listState.isScrollInProgress) {
            focusManager.clearFocus()
        }
    }

    val localMatches = remember(state.query, downloadedTracks, cachedLikedTracks, cachedRecentTracks) {
        viewModel.computeLocalMatches(state.query)
    }

    val density = LocalDensity.current
    val statusBarTop = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    var topBarHeightPx by remember { mutableIntStateOf(0) }
    val topBarHeightDp = if (topBarHeightPx > 0) {
        with(density) { topBarHeightPx.toDp() }
    } else {
        statusBarTop + 178.dp
    }

    val contentPhase = when {
        state.query.isBlank() -> SearchContentPhase.BLANK
        state.detectedPlaylistId != null || state.detectedSpotifyPlaylistUrl != null -> SearchContentPhase.DIRECT_LINK
        state.isLoading && state.tracks.isEmpty() && state.artists.isEmpty() && state.albums.isEmpty() && state.playlists.isEmpty() ->
            SearchContentPhase.LOADING
        state.errorMessage != null && state.tracks.isEmpty() && localMatches.isEmpty() -> SearchContentPhase.ERROR
        state.tracks.isEmpty() &&
            state.artists.isEmpty() &&
            state.albums.isEmpty() &&
            state.playlists.isEmpty() &&
            localMatches.isEmpty() -> SearchContentPhase.EMPTY
        else -> SearchContentPhase.RESULTS
    }

    val trackKeys = remember(state.tracks) {
        val counts = HashMap<String, Int>(state.tracks.size)
        state.tracks.map { track ->
            val occ = counts.getOrDefault(track.id, 0)
            counts[track.id] = occ + 1
            if (occ == 0) "track_${track.id}" else "track_${track.id}_dup$occ"
        }
    }

    Box(modifier = Modifier.fillMaxSize()) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .imePadding()
        ) {
            Crossfade(
                targetState = contentPhase,
                animationSpec = VasyanMotion.easeOutTween(normalDuration),
                label = "searchContentPhase"
            ) { phase ->
                when (phase) {
                    SearchContentPhase.LOADING -> {
                        Column(
                            modifier = Modifier
                                .fillMaxSize()
                                .padding(top = topBarHeightDp + 10.dp)
                        ) {
                            TrackListSkeleton(count = 7)
                        }
                    }
                    SearchContentPhase.ERROR -> {
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .padding(horizontal = 16.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            VasyanPanel(
                                shape = VasyanShapes.Panel,
                                containerColor = Color.White.copy(alpha = 0.07f),
                                borderColor = Color.Transparent
                            ) {
                                Text(
                                    text = state.errorMessage.orEmpty(),
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = VasyanColors.TextSecondary,
                                    modifier = Modifier.padding(20.dp)
                                )
                            }
                        }
                    }
                    SearchContentPhase.DIRECT_LINK -> {
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .padding(top = topBarHeightDp + 24.dp, start = 18.dp, end = 18.dp),
                            contentAlignment = Alignment.TopCenter
                        ) {
                            val playlistId = state.detectedPlaylistId
                            val isSpotify = state.detectedSpotifyPlaylistUrl != null
                            Surface(
                                onClick = {
                                    if (playlistId != null) {
                                        onOpenCatalogPlaylist(playlistId)
                                    } else {
                                        onOpenImportPlaylist()
                                    }
                                },
                                shape = RoundedCornerShape(18.dp),
                                color = VasyanColors.MintAccent,
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 14.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.SpaceBetween
                                ) {
                                    Text(
                                        text = if (isSpotify) "Импортировать плейлист Spotify" else "Открыть плейлист",
                                        style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.Bold),
                                        color = VasyanColors.AmbientBase
                                    )
                                    Icon(
                                        imageVector = Icons.Rounded.ChevronRight,
                                        contentDescription = null,
                                        tint = VasyanColors.AmbientBase
                                    )
                                }
                            }
                        }
                    }
                    SearchContentPhase.EMPTY -> {
                        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            Text(
                                text = "Ничего не найдено",
                                style = MaterialTheme.typography.bodyMedium,
                                color = VasyanColors.TextTertiary
                            )
                        }
                    }
                    SearchContentPhase.BLANK -> {
                        LazyColumn(
                            state = listState,
                            modifier = Modifier.fillMaxSize(),
                            contentPadding = PaddingValues(
                                top = topBarHeightDp + 10.dp,
                                bottom = (bottomContentPadding.calculateBottomPadding() + 28.dp).coerceAtLeast(152.dp)
                            ),
                            verticalArrangement = Arrangement.spacedBy(14.dp)
                        ) {
                            if (state.history.isNotEmpty()) {
                                item(key = "history_header") {
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(horizontal = 18.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.SpaceBetween
                                    ) {
                                        Text(
                                            text = "Недавние запросы",
                                            style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
                                            color = VasyanColors.TextPrimary
                                        )
                                        TextButton(onClick = { confirmClearHistory = true }) {
                                            Text("Очистить", color = VasyanColors.MintAccent)
                                        }
                                    }
                                }
                                items(
                                    items = state.history,
                                    key = { "q_$it" }
                                ) { value ->
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .clickable {
                                                selectedFilter = SearchFilter.ALL
                                                viewModel.selectHistoryQuery(value)
                                            }
                                            .padding(start = 18.dp, end = 8.dp, top = 4.dp, bottom = 4.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(12.dp)
                                    ) {
                                        Icon(
                                            imageVector = Icons.Rounded.History,
                                            contentDescription = null,
                                            tint = Color.White.copy(alpha = 0.55f),
                                            modifier = Modifier.size(20.dp)
                                        )
                                        Text(
                                            text = value,
                                            style = MaterialTheme.typography.bodyMedium,
                                            color = VasyanColors.TextPrimary,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier.weight(1f)
                                        )
                                        IconButton(onClick = { viewModel.removeHistoryQuery(value) }) {
                                            Icon(
                                                imageVector = Icons.Rounded.Close,
                                                contentDescription = "Удалить запрос",
                                                tint = Color.White.copy(alpha = 0.45f),
                                                modifier = Modifier.size(18.dp)
                                            )
                                        }
                                    }
                                }
                            }

                            item(key = "import_shortcut") {
                                val interaction = remember { MutableInteractionSource() }
                                Surface(
                                    onClick = onOpenImportPlaylist,
                                    interactionSource = interaction,
                                    shape = RoundedCornerShape(16.dp),
                                    color = Color.White.copy(alpha = 0.07f),
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(horizontal = 18.dp)
                                        .pressScale(interaction, targetScale = 0.98f)
                                ) {
                                    Row(
                                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 14.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(12.dp)
                                    ) {
                                        Icon(
                                            imageVector = Icons.Rounded.SystemUpdateAlt,
                                            contentDescription = null,
                                            tint = VasyanColors.MintAccent,
                                            modifier = Modifier.size(22.dp)
                                        )
                                        Text(
                                            text = "Импортировать плейлист",
                                            style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Medium),
                                            color = VasyanColors.TextPrimary,
                                            modifier = Modifier.weight(1f)
                                        )
                                        Icon(
                                            imageVector = Icons.Rounded.ChevronRight,
                                            contentDescription = null,
                                            tint = Color.White.copy(alpha = 0.45f),
                                            modifier = Modifier.size(18.dp)
                                        )
                                    }
                                }
                            }

                            if (cachedRecentTracks.isNotEmpty()) {
                                item(key = "blank_recent_header") {
                                    Text(
                                        text = "Недавно играло",
                                        style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                                        color = VasyanColors.TextPrimary,
                                        modifier = Modifier.padding(horizontal = 18.dp, vertical = 4.dp)
                                    )
                                }
                                val preview = cachedRecentTracks.take(8)
                                itemsIndexed(
                                    items = preview,
                                    key = { index, track -> "blank_rec_${index}_${track.id}" }
                                ) { index, track ->
                                    Box(modifier = Modifier.padding(horizontal = 10.dp)) {
                                        TrackRow(
                                            track = track,
                                            isLiked = likedIds.contains(track.id),
                                            isPlayingCurrent = currentPlayingTrackId == track.id,
                                            onClick = { viewModel.playTrackAt(index, preview, remember = false) },
                                            onToggleLike = { viewModel.toggleLike(track) }
                                        )
                                    }
                                }
                            } else {
                                if (cachedLikedTracks.isNotEmpty()) {
                                    item(key = "blank_liked_rail") {
                                        LibraryCoverRail(
                                            title = "Любимые треки",
                                            tracks = cachedLikedTracks,
                                            currentTrackId = currentPlayingTrackId,
                                            onTrackClick = { idx ->
                                                viewModel.playTrackAt(idx, cachedLikedTracks, remember = false)
                                            }
                                        )
                                    }
                                }
                                if (downloadedTracks.isNotEmpty()) {
                                    item(key = "blank_device_rail") {
                                        LibraryCoverRail(
                                            title = "На устройстве",
                                            tracks = downloadedTracks,
                                            currentTrackId = currentPlayingTrackId,
                                            onTrackClick = { idx ->
                                                viewModel.playTrackAt(idx, downloadedTracks, remember = false)
                                            }
                                        )
                                    }
                                }
                            }
                        }
                    }
                    SearchContentPhase.RESULTS -> {
                        LazyColumn(
                            state = listState,
                            modifier = Modifier.fillMaxSize(),
                            contentPadding = PaddingValues(
                                top = topBarHeightDp + 6.dp,
                                bottom = (bottomContentPadding.calculateBottomPadding() + 28.dp).coerceAtLeast(152.dp)
                            ),
                            verticalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            if (localMatches.isNotEmpty() && (selectedFilter == SearchFilter.ALL || selectedFilter == SearchFilter.TRACKS)) {
                                item(key = "local_matches_header") {
                                    Text(
                                        text = "В медиатеке и истории",
                                        style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
                                        color = VasyanColors.TextPrimary,
                                        modifier = Modifier.padding(horizontal = 18.dp, vertical = 4.dp)
                                    )
                                }
                                itemsIndexed(
                                    items = localMatches,
                                    key = { index, track -> "loc_${index}_${track.id}" }
                                ) { index, track ->
                                    Box(modifier = Modifier.padding(horizontal = 10.dp)) {
                                        TrackRow(
                                            track = track,
                                            isLiked = likedIds.contains(track.id),
                                            isPlayingCurrent = currentPlayingTrackId == track.id,
                                            onClick = { viewModel.playTrackAt(index, localMatches, remember = false) },
                                            onToggleLike = { viewModel.toggleLike(track) }
                                        )
                                    }
                                }
                            }

                            when (selectedFilter) {
                                SearchFilter.ALL -> {
                                    if (state.artists.isNotEmpty()) {
                                        item(key = "all_artists_header") {
                                            SectionChevronHeader("Артисты") {
                                                selectedFilter = SearchFilter.ARTISTS
                                            }
                                        }
                                        item(key = "all_artists_rail") {
                                            ArtistRail(
                                                items = state.artists,
                                                onClick = { onOpenArtist(it.id) }
                                            )
                                        }
                                    }
                                    if (state.tracks.isNotEmpty()) {
                                        item(key = "all_tracks_header") {
                                            SectionChevronHeader("Треки") {
                                                selectedFilter = SearchFilter.TRACKS
                                            }
                                        }
                                        val topTracks = state.tracks.take(5)
                                        itemsIndexed(
                                            items = topTracks,
                                            key = { index, _ -> "all_${trackKeys[index]}" }
                                        ) { index, track ->
                                            Box(modifier = Modifier.padding(horizontal = 10.dp)) {
                                                TrackRow(
                                                    track = track,
                                                    isLiked = likedIds.contains(track.id),
                                                    isPlayingCurrent = currentPlayingTrackId == track.id,
                                                    onClick = { viewModel.playTrackAt(index, state.tracks, remember = true) },
                                                    onToggleLike = { viewModel.toggleLike(track) }
                                                )
                                            }
                                        }
                                    }
                                    if (state.albums.isNotEmpty()) {
                                        item(key = "all_albums_header") {
                                            SectionChevronHeader("Альбомы") {
                                                selectedFilter = SearchFilter.ALBUMS
                                            }
                                        }
                                        item(key = "all_albums_rail") {
                                            ReleaseRail(
                                                items = state.albums,
                                                onClick = { onOpenAlbum(it.id) }
                                            )
                                        }
                                    }
                                    if (state.playlists.isNotEmpty()) {
                                        item(key = "all_playlists_header") {
                                            SectionChevronHeader("Плейлисты") {
                                                selectedFilter = SearchFilter.PLAYLISTS
                                            }
                                        }
                                        items(
                                            items = state.playlists.take(3),
                                            key = { "all_pl_${it.id}" }
                                        ) { playlist ->
                                            CatalogPlaylistRow(
                                                item = playlist,
                                                onClick = { onOpenCatalogPlaylist(playlist.id) }
                                            )
                                        }
                                    }
                                }
                                SearchFilter.TRACKS -> {
                                    itemsIndexed(
                                        items = state.tracks,
                                        key = { index, _ -> trackKeys[index] }
                                    ) { index, track ->
                                        Box(modifier = Modifier.padding(horizontal = 10.dp)) {
                                            TrackRow(
                                                track = track,
                                                isLiked = likedIds.contains(track.id),
                                                isPlayingCurrent = currentPlayingTrackId == track.id,
                                                onClick = { viewModel.playTrackAt(index, state.tracks, remember = true) },
                                                onToggleLike = { viewModel.toggleLike(track) }
                                            )
                                        }
                                    }
                                }
                                SearchFilter.ARTISTS -> {
                                    items(
                                        items = state.artists,
                                        key = { "art_${it.id}" }
                                    ) { artist ->
                                        ArtistListRow(
                                            item = artist,
                                            onClick = { onOpenArtist(artist.id) }
                                        )
                                    }
                                }
                                SearchFilter.ALBUMS -> {
                                    items(
                                        items = state.albums,
                                        key = { "alb_${it.id}" }
                                    ) { album ->
                                        AlbumListRow(
                                            item = album,
                                            onClick = { onOpenAlbum(album.id) }
                                        )
                                    }
                                }
                                SearchFilter.PLAYLISTS -> {
                                    items(
                                        items = state.playlists,
                                        key = { "pl_${it.id}" }
                                    ) { playlist ->
                                        CatalogPlaylistRow(
                                            item = playlist,
                                            onClick = { onOpenCatalogPlaylist(playlist.id) }
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Translucent top header (no Haze inside LiquidGlassTheme)
        Column(
            modifier = Modifier
                .align(Alignment.TopCenter)
                .fillMaxWidth()
                .onSizeChanged { topBarHeightPx = it.height }
                .background(VasyanColors.AmbientBase.copy(alpha = 0.88f))
                .background(
                    Brush.verticalGradient(
                        0.0f to Color.White.copy(alpha = 0.04f),
                        0.96f to Color.Transparent,
                        1.0f to Color.White.copy(alpha = 0.05f)
                    )
                )
                .statusBarsPadding()
                .padding(bottom = 10.dp)
        ) {
            Spacer(modifier = Modifier.height(14.dp))

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(
                    text = "Поиск",
                    style = MaterialTheme.typography.headlineMedium.copy(fontWeight = FontWeight.Bold),
                    color = VasyanColors.TextPrimary
                )
                Row(
                    modifier = Modifier
                        .clip(CircleShape)
                        .background(Color.White.copy(alpha = 0.08f))
                        .padding(3.dp),
                    horizontalArrangement = Arrangement.spacedBy(2.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    SearchCatalogSource.entries.forEach { src ->
                        val active = state.source == src
                        val srcInteraction = remember(src) { MutableInteractionSource() }
                        val pillBg by animateColorAsState(
                            targetValue = if (active) Color.White else Color.Transparent,
                            animationSpec = VasyanMotion.easeOutTween(fastDuration),
                            label = "searchSourceBg"
                        )
                        val pillText by animateColorAsState(
                            targetValue = if (active) VasyanColors.BgCanvas else VasyanColors.TextSecondary,
                            animationSpec = VasyanMotion.easeOutTween(fastDuration),
                            label = "searchSourceText"
                        )
                        Box(
                            modifier = Modifier
                                .pressScale(srcInteraction, targetScale = 0.95f)
                                .clip(CircleShape)
                                .background(pillBg)
                                .clickable(
                                    interactionSource = srcInteraction,
                                    indication = null
                                ) { viewModel.onSourceChange(src) }
                                .padding(horizontal = 12.dp, vertical = 5.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = src.label,
                                style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.SemiBold),
                                color = pillText
                            )
                        }
                    }
                }
            }

            Spacer(modifier = Modifier.height(12.dp))

            OutlinedTextField(
                value = state.query,
                onValueChange = viewModel::onQueryChange,
                placeholder = {
                    Text(
                        text = "Песня, артист или ссылка",
                        color = Color.White.copy(alpha = 0.45f)
                    )
                },
                leadingIcon = {
                    Icon(
                        painter = painterResource(R.drawable.ic_mgc_search_line),
                        contentDescription = null,
                        tint = Color.White.copy(alpha = 0.55f),
                        modifier = Modifier.size(18.dp)
                    )
                },
                trailingIcon = {
                    AnimatedVisibility(
                        visible = state.query.isNotEmpty(),
                        enter = fadeIn(VasyanMotion.easeOutTween(fastDuration)) +
                            scaleIn(VasyanMotion.easeOutTween(fastDuration), initialScale = 0.85f),
                        exit = fadeOut(VasyanMotion.easeOutTween(fastDuration)) +
                            scaleOut(VasyanMotion.easeOutTween(fastDuration), targetScale = 0.85f)
                    ) {
                        IconButton(onClick = viewModel::clearQuery) {
                            Icon(
                                painter = painterResource(R.drawable.ic_mgc_close_line),
                                contentDescription = stringResource(R.string.cd_clear),
                                tint = Color.White.copy(alpha = 0.55f),
                                modifier = Modifier.size(18.dp)
                            )
                        }
                    }
                },
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = {
                    viewModel.submitSearch()
                    focusManager.clearFocus()
                }),
                singleLine = true,
                shape = VasyanShapes.Item,
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = Color.Transparent,
                    unfocusedBorderColor = Color.Transparent,
                    focusedContainerColor = Color.White.copy(alpha = 0.08f),
                    unfocusedContainerColor = Color.White.copy(alpha = 0.08f),
                    focusedTextColor = VasyanColors.TextPrimary,
                    unfocusedTextColor = VasyanColors.TextPrimary,
                    cursorColor = Color.White
                ),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
            )

            Spacer(modifier = Modifier.height(12.dp))

            LazyRow(
                contentPadding = PaddingValues(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.fillMaxWidth()
            ) {
                items(SearchFilter.entries) { filter ->
                    val isSelected = selectedFilter == filter
                    val filterInteraction = remember(filter) { MutableInteractionSource() }
                    val chipBg by animateColorAsState(
                        targetValue = if (isSelected) VasyanColors.MintAccent else Color.White.copy(alpha = 0.08f),
                        animationSpec = VasyanMotion.easeOutTween(fastDuration),
                        label = "searchFilterBg"
                    )
                    val chipText by animateColorAsState(
                        targetValue = if (isSelected) VasyanColors.AmbientBase else VasyanColors.TextPrimary,
                        animationSpec = VasyanMotion.easeOutTween(fastDuration),
                        label = "searchFilterText"
                    )
                    Box(
                        modifier = Modifier
                            .pressScale(filterInteraction, targetScale = 0.94f)
                            .clip(CircleShape)
                            .background(chipBg)
                            .clickable(
                                interactionSource = filterInteraction,
                                indication = null
                            ) { selectedFilter = filter }
                            .padding(horizontal = 14.dp, vertical = 7.dp),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = filter.label,
                            style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.SemiBold),
                            color = chipText
                        )
                    }
                }
            }
        }
    }

    if (confirmClearHistory) {
        AlertDialog(
            onDismissRequest = { confirmClearHistory = false },
            containerColor = Color(0xFF171B24),
            title = { Text("Очистить историю поиска?", color = Color.White) },
            confirmButton = {
                TextButton(onClick = {
                    confirmClearHistory = false
                    viewModel.clearHistory()
                }) {
                    Text("Очистить всё", color = Color(0xFFFF6B6B))
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmClearHistory = false }) {
                    Text("Отмена", color = VasyanColors.TextSecondary)
                }
            }
        )
    }
}

@Composable
private fun SectionChevronHeader(
    title: String,
    onClick: () -> Unit
) {
    val interaction = remember { MutableInteractionSource() }
    Row(
        modifier = Modifier
            .pressScale(interaction, targetScale = 0.97f)
            .clickable(
                interactionSource = interaction,
                indication = null,
                onClick = onClick
            )
            .padding(horizontal = 18.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
            color = VasyanColors.TextPrimary
        )
        Icon(
            imageVector = Icons.Rounded.ChevronRight,
            contentDescription = null,
            tint = Color.White.copy(alpha = 0.5f),
            modifier = Modifier.size(18.dp)
        )
    }
}

@Composable
private fun ArtistRail(
    items: List<SearchResult.ArtistItem>,
    onClick: (SearchResult.ArtistItem) -> Unit
) {
    LazyRow(
        contentPadding = PaddingValues(horizontal = 18.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        items(items, key = { "ar_${it.id}" }) { artist ->
            val interaction = remember(artist.id) { MutableInteractionSource() }
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(7.dp),
                modifier = Modifier
                    .width(106.dp)
                    .pressScale(interaction, targetScale = 0.95f)
                    .clickable(
                        interactionSource = interaction,
                        indication = null
                    ) { onClick(artist) }
            ) {
                VasyanCoverArt(
                    url = artist.cover?.url ?: artist.cover?.fallbackUrl,
                    contentDescription = artist.name,
                    size = 96.dp,
                    shape = CircleShape
                )
                Text(
                    text = artist.name,
                    style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                    color = VasyanColors.TextPrimary,
                    textAlign = TextAlign.Center,
                    softWrap = true,
                    maxLines = 2
                )
            }
        }
    }
}

@Composable
private fun ReleaseRail(
    items: List<SearchResult.AlbumItem>,
    onClick: (SearchResult.AlbumItem) -> Unit
) {
    LazyRow(
        contentPadding = PaddingValues(horizontal = 18.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        items(items, key = { "rel_${it.id}" }) { album ->
            val interaction = remember(album.id) { MutableInteractionSource() }
            Column(
                verticalArrangement = Arrangement.spacedBy(5.dp),
                modifier = Modifier
                    .width(144.dp)
                    .pressScale(interaction, targetScale = 0.96f)
                    .clickable(
                        interactionSource = interaction,
                        indication = null
                    ) { onClick(album) }
            ) {
                VasyanCoverArt(
                    url = album.cover?.url ?: album.cover?.fallbackUrl,
                    contentDescription = album.title,
                    size = 144.dp,
                    shape = RoundedCornerShape(14.dp)
                )
                Text(
                    text = album.title,
                    style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                    color = VasyanColors.TextPrimary,
                    softWrap = true,
                    maxLines = 2
                )
                album.year?.takeIf { it > 0 }?.let { year ->
                    Text(
                        text = year.toString(),
                        style = MaterialTheme.typography.labelSmall,
                        color = VasyanColors.TextSecondary,
                        maxLines = 1
                    )
                }
            }
        }
    }
}

@Composable
private fun ArtistListRow(
    item: SearchResult.ArtistItem,
    onClick: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        VasyanCoverArt(
            url = item.cover?.url ?: item.cover?.fallbackUrl,
            contentDescription = item.name,
            size = 54.dp,
            shape = CircleShape
        )
        Text(
            text = item.name,
            style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.SemiBold),
            color = VasyanColors.TextPrimary,
            modifier = Modifier.weight(1f)
        )
        Icon(
            imageVector = Icons.Rounded.ChevronRight,
            contentDescription = null,
            tint = Color.White.copy(alpha = 0.45f)
        )
    }
}

@Composable
private fun AlbumListRow(
    item: SearchResult.AlbumItem,
    onClick: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        VasyanCoverArt(
            url = item.cover?.url ?: item.cover?.fallbackUrl,
            contentDescription = item.title,
            size = 54.dp,
            shape = RoundedCornerShape(10.dp)
        )
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = item.title,
                style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.SemiBold),
                color = VasyanColors.TextPrimary,
                softWrap = true,
                maxLines = 2
            )
            val subtitle = listOfNotNull(
                item.artists.joinToString(", ") { it.name }.takeIf { it.isNotBlank() },
                item.year?.takeIf { it > 0 }?.toString()
            ).joinToString(" · ")
            if (subtitle.isNotBlank()) {
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.labelSmall,
                    color = VasyanColors.TextSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
        Icon(
            imageVector = Icons.Rounded.ChevronRight,
            contentDescription = null,
            tint = Color.White.copy(alpha = 0.45f)
        )
    }
}

@Composable
private fun CatalogPlaylistRow(
    item: SearchResult.PlaylistItem,
    onClick: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        VasyanCoverArt(
            url = item.cover?.url ?: item.cover?.fallbackUrl,
            contentDescription = item.title,
            size = 54.dp,
            shape = RoundedCornerShape(10.dp)
        )
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = item.title,
                style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.SemiBold),
                color = VasyanColors.TextPrimary,
                softWrap = true,
                maxLines = 2
            )
            val author = item.author?.takeIf { it.isNotBlank() }
            if (author != null) {
                Text(
                    text = author,
                    style = MaterialTheme.typography.labelSmall,
                    color = VasyanColors.TextSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
        Icon(
            imageVector = Icons.Rounded.ChevronRight,
            contentDescription = null,
            tint = Color.White.copy(alpha = 0.45f)
        )
    }
}
