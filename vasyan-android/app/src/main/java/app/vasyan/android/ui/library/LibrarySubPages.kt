package app.vasyan.android.ui.library

import android.net.Uri
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.LibraryAdd
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material.icons.rounded.SwapVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.vasyan.android.AppContainer
import app.vasyan.android.R
import app.vasyan.android.core.model.SearchResult
import app.vasyan.android.core.model.Track
import app.vasyan.android.core.model.UserPlaylist
import app.vasyan.android.ui.components.TrackRow
import app.vasyan.android.ui.components.VasyanCoverArt
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.VasyanShapes
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

enum class TrackOrder(val label: String) {
    ORIGINAL("Как в подборке"),
    TITLE("Название"),
    ARTIST("Артист"),
    DURATION("Длительность"),
    ADDED("Сначала новые")
}

fun sortTracks(
    tracks: List<Track>,
    order: TrackOrder,
    addedAtByTrackId: Map<String, String> = emptyMap()
): List<Track> = when (order) {
    TrackOrder.ORIGINAL -> tracks
    TrackOrder.TITLE -> tracks.sortedBy { it.title.lowercase() }
    TrackOrder.ARTIST -> tracks.sortedBy { it.artistNames.lowercase() }
    TrackOrder.DURATION -> tracks.sortedBy { it.durationMs }
    TrackOrder.ADDED -> tracks.sortedByDescending { addedAtByTrackId[it.id].orEmpty() }
}

@Composable
fun LibraryTile(
    title: String,
    icon: ImageVector,
    caption: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val interactionSource = remember { MutableInteractionSource() }
    Surface(
        onClick = onClick,
        interactionSource = interactionSource,
        shape = RoundedCornerShape(21.dp),
        color = Color.White.copy(alpha = 0.08f),
        modifier = modifier.pressScale(interactionSource)
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(5.dp)
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = Color.White,
                modifier = Modifier
                    .padding(bottom = 4.dp)
                    .size(26.dp)
            )
            Text(
                text = title,
                style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
                color = VasyanColors.TextPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                text = caption,
                style = MaterialTheme.typography.labelSmall,
                color = VasyanColors.TextSecondary,
                maxLines = 1
            )
        }
    }
}

@Composable
fun PlaylistMosaic(
    coverUrls: List<String>?,
    modifier: Modifier = Modifier,
    cornerRadius: Dp = 15.dp,
    contentDescription: String? = null
) {
    val urls = remember(coverUrls) {
        coverUrls.orEmpty().filter { it.startsWith("https://", ignoreCase = true) }.take(4)
    }
    val shape = RoundedCornerShape(cornerRadius)
    if (urls.size >= 4) {
        BoxWithConstraints(
            modifier = modifier
                .aspectRatio(1f)
                .clip(shape)
                .background(Color.White.copy(alpha = 0.07f))
        ) {
            val tileSize = maxWidth / 2f
            Column(modifier = Modifier.fillMaxSize()) {
                Row(modifier = Modifier.weight(1f).fillMaxWidth()) {
                    VasyanCoverArt(
                        url = urls[0],
                        contentDescription = null,
                        size = tileSize,
                        shape = RoundedCornerShape(0.dp),
                        modifier = Modifier.weight(1f).fillMaxHeight()
                    )
                    VasyanCoverArt(
                        url = urls[1],
                        contentDescription = null,
                        size = tileSize,
                        shape = RoundedCornerShape(0.dp),
                        modifier = Modifier.weight(1f).fillMaxHeight()
                    )
                }
                Row(modifier = Modifier.weight(1f).fillMaxWidth()) {
                    VasyanCoverArt(
                        url = urls[2],
                        contentDescription = null,
                        size = tileSize,
                        shape = RoundedCornerShape(0.dp),
                        modifier = Modifier.weight(1f).fillMaxHeight()
                    )
                    VasyanCoverArt(
                        url = urls[3],
                        contentDescription = null,
                        size = tileSize,
                        shape = RoundedCornerShape(0.dp),
                        modifier = Modifier.weight(1f).fillMaxHeight()
                    )
                }
            }
        }
    } else if (urls.isNotEmpty()) {
        BoxWithConstraints(modifier = modifier.aspectRatio(1f)) {
            VasyanCoverArt(
                url = urls.first(),
                contentDescription = contentDescription,
                size = maxWidth,
                shape = shape,
                modifier = Modifier.fillMaxSize()
            )
        }
    } else {
        Box(
            modifier = modifier
                .aspectRatio(1f)
                .clip(shape)
                .background(Color.White.copy(alpha = 0.08f)),
            contentAlignment = Alignment.Center
        ) {
            Icon(
                imageVector = Icons.AutoMirrored.Rounded.QueueMusic,
                contentDescription = contentDescription,
                tint = Color.White.copy(alpha = 0.45f),
                modifier = Modifier.size(34.dp)
            )
        }
    }
}

@Composable
fun LibraryCoverRail(
    title: String,
    tracks: List<Track>,
    currentTrackId: String?,
    onHeaderClick: (() -> Unit)? = null,
    onTrackClick: (Int) -> Unit,
    modifier: Modifier = Modifier
) {
    if (tracks.isEmpty()) return
    val visibleTracks = remember(tracks) { tracks.take(12) }
    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        val headerInteraction = remember { MutableInteractionSource() }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .then(
                    if (onHeaderClick != null) {
                        Modifier
                            .pressScale(headerInteraction, targetScale = 0.98f)
                            .clickable(
                                interactionSource = headerInteraction,
                                indication = null,
                                onClick = onHeaderClick
                            )
                    } else {
                        Modifier
                    }
                )
                .padding(horizontal = 18.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Text(
                text = title,
                style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                color = VasyanColors.TextPrimary
            )
            if (onHeaderClick != null) {
                Icon(
                    imageVector = Icons.Rounded.ChevronRight,
                    contentDescription = null,
                    tint = Color.White.copy(alpha = 0.45f),
                    modifier = Modifier.size(18.dp)
                )
            }
        }

        LazyRow(
            contentPadding = PaddingValues(horizontal = 18.dp),
            horizontalArrangement = Arrangement.spacedBy(13.dp),
            modifier = Modifier.fillMaxWidth()
        ) {
            itemsIndexed(
                items = visibleTracks,
                key = { index, track -> "rail_${title}_${index}_${track.id}" }
            ) { index, track ->
                val interactionSource = remember(track.id) { MutableInteractionSource() }
                val isPlayingCurrent = currentTrackId == track.id
                Column(
                    modifier = Modifier
                        .width(147.dp)
                        .pressScale(interactionSource, targetScale = 0.96f)
                        .clickable(
                            interactionSource = interactionSource,
                            indication = null
                        ) { onTrackClick(index) }
                ) {
                    Box(modifier = Modifier.size(147.dp)) {
                        VasyanCoverArt(
                            url = track.cover?.url ?: track.cover?.fallbackUrl,
                            contentDescription = track.title,
                            size = 147.dp,
                            shape = RoundedCornerShape(13.dp)
                        )
                        if (isPlayingCurrent) {
                            Box(
                                modifier = Modifier
                                    .align(Alignment.BottomEnd)
                                    .padding(8.dp)
                                    .size(30.dp)
                                    .clip(CircleShape)
                                    .background(Color(0xCC14171F)),
                                contentAlignment = Alignment.Center
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.GraphicEq,
                                    contentDescription = null,
                                    tint = VasyanColors.MintAccent,
                                    modifier = Modifier.size(16.dp)
                                )
                            }
                        }
                    }
                    Spacer(modifier = Modifier.height(6.dp))
                    Text(
                        text = track.title,
                        style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                        color = if (isPlayingCurrent) VasyanColors.MintAccent else VasyanColors.TextPrimary,
                        softWrap = true,
                        maxLines = 2
                    )
                    Text(
                        text = track.artistNames.ifBlank { "Неизвестный артист" },
                        style = MaterialTheme.typography.labelSmall,
                        color = VasyanColors.TextSecondary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
        }
    }
}

@Composable
fun TrackSortMenuButton(
    order: TrackOrder,
    includeAdded: Boolean,
    onSelect: (TrackOrder) -> Unit,
    modifier: Modifier = Modifier
) {
    var expanded by remember { mutableStateOf(false) }
    val interactionSource = remember { MutableInteractionSource() }
    val options = remember(includeAdded) {
        TrackOrder.entries.filter { it != TrackOrder.ADDED || includeAdded }
    }
    Box(modifier = modifier) {
        Surface(
            onClick = { expanded = true },
            interactionSource = interactionSource,
            shape = CircleShape,
            color = Color.White.copy(alpha = 0.09f),
            modifier = Modifier.pressScale(interactionSource)
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Icon(
                    imageVector = Icons.Rounded.SwapVert,
                    contentDescription = null,
                    tint = VasyanColors.TextPrimary,
                    modifier = Modifier.size(17.dp)
                )
                Text(
                    text = order.label,
                    style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.Medium),
                    color = VasyanColors.TextPrimary,
                    maxLines = 1
                )
            }
        }

        DropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
            containerColor = Color(0xFF1A1E28)
        ) {
            options.forEach { item ->
                DropdownMenuItem(
                    text = {
                        Text(
                            text = item.label,
                            color = if (item == order) VasyanColors.MintAccent else VasyanColors.TextPrimary,
                            fontWeight = if (item == order) FontWeight.SemiBold else FontWeight.Normal
                        )
                    },
                    onClick = {
                        expanded = false
                        onSelect(item)
                    }
                )
            }
        }
    }
}

@Composable
private fun SubPageBackHeader(
    title: String,
    onBack: () -> Unit,
    trailing: (@Composable () -> Unit)? = null
) {
    val haptics = LocalHapticFeedback.current
    val backInteraction = remember { MutableInteractionSource() }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .statusBarsPadding()
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Surface(
            onClick = {
                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                onBack()
            },
            interactionSource = backInteraction,
            shape = CircleShape,
            color = Color.White.copy(alpha = 0.12f),
            modifier = Modifier
                .size(38.dp)
                .pressScale(backInteraction)
        ) {
            Box(contentAlignment = Alignment.Center) {
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.ArrowBack,
                    contentDescription = "Назад",
                    tint = Color.White,
                    modifier = Modifier.size(20.dp)
                )
            }
        }
        Text(
            text = title,
            style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
            color = VasyanColors.TextPrimary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f)
        )
        trailing?.invoke()
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HistoryScreen(
    container: AppContainer,
    onBack: () -> Unit,
    bottomContentPadding: PaddingValues = PaddingValues(0.dp)
) {
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    val likedIds by container.likedTrackIds.collectAsStateWithLifecycle()
    val currentTrackId by remember(container) {
        container.playerController.state.map { it.currentTrack?.id }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(initialValue = container.playerController.state.value.currentTrack?.id)

    var tracks by remember { mutableStateOf<List<Track>>(emptyList()) }
    var nextCursor by remember { mutableStateOf<String?>(null) }
    var isLoading by remember { mutableStateOf(false) }
    var errorMessage by remember { mutableStateOf<String?>(null) }

    fun load(cursor: String? = null) {
        if (isLoading) return
        isLoading = true
        errorMessage = null
        scope.launch {
            runCatching {
                withContext(Dispatchers.IO) {
                    container.apiClient.getHistory(cursor = cursor, limit = 30)
                }
            }.onSuccess { page ->
                val loaded = page.items.map { it.track }
                tracks = if (cursor == null) loaded else tracks + loaded
                nextCursor = page.nextCursor?.takeIf { it.isNotBlank() }
                container.seedLikedTrackIds(loaded)
                isLoading = false
            }.onFailure { err ->
                errorMessage = err.message ?: "Не удалось загрузить историю"
                isLoading = false
            }
        }
    }

    LaunchedEffect(Unit) { load(null) }

    val pullRefreshState = rememberPullToRefreshState()
    Column(modifier = Modifier.fillMaxSize()) {
        SubPageBackHeader(title = "История", onBack = onBack)
        PullToRefreshBox(
            isRefreshing = isLoading && tracks.isNotEmpty(),
            onRefresh = {
                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                load(null)
            },
            state = pullRefreshState,
            indicator = {
                PullToRefreshDefaults.Indicator(
                    state = pullRefreshState,
                    isRefreshing = isLoading && tracks.isNotEmpty(),
                    containerColor = VasyanColors.BgElevated,
                    color = VasyanColors.TextPrimary,
                    modifier = Modifier.align(Alignment.TopCenter)
                )
            },
            modifier = Modifier.fillMaxSize()
        ) {
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(
                    start = 16.dp,
                    end = 16.dp,
                    top = 4.dp,
                    bottom = (bottomContentPadding.calculateBottomPadding() + 24.dp).coerceAtLeast(148.dp)
                ),
                verticalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                item(key = "history_caption") {
                    Text(
                        text = "Общая история аккаунта.",
                        style = MaterialTheme.typography.bodySmall,
                        color = VasyanColors.TextSecondary,
                        modifier = Modifier.padding(bottom = 8.dp)
                    )
                }
                if (errorMessage != null && tracks.isEmpty()) {
                    item(key = "history_error") {
                        Text(
                            text = errorMessage.orEmpty(),
                            style = MaterialTheme.typography.bodyMedium,
                            color = VasyanColors.TextSecondary,
                            modifier = Modifier.padding(vertical = 16.dp)
                        )
                    }
                }
                itemsIndexed(
                    items = tracks,
                    key = { index, track -> "hist_${index}_${track.id}" }
                ) { index, track ->
                    TrackRow(
                        track = track,
                        isLiked = likedIds.contains(track.id),
                        isPlayingCurrent = currentTrackId == track.id,
                        onClick = {
                            container.playerController.playQueue(tracks, startIndex = index, shuffle = false)
                        },
                        onToggleLike = { container.toggleLike(track) }
                    )
                }
                if (isLoading && tracks.isEmpty()) {
                    item(key = "history_loading") {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(vertical = 28.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            CircularProgressIndicator(
                                color = Color.White,
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(24.dp)
                            )
                        }
                    }
                } else if (nextCursor != null) {
                    item(key = "history_more") {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(vertical = 14.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            Surface(
                                onClick = { load(nextCursor) },
                                shape = CircleShape,
                                color = Color.White.copy(alpha = 0.09f)
                            ) {
                                Text(
                                    text = if (isLoading) "Загрузка…" else "Загрузить ещё",
                                    style = MaterialTheme.typography.labelLarge,
                                    color = VasyanColors.TextPrimary,
                                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 10.dp)
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun DeviceTracksScreen(
    container: AppContainer,
    onBack: () -> Unit,
    bottomContentPadding: PaddingValues = PaddingValues(0.dp)
) {
    val tracks by container.downloadManager.downloadedTracks.collectAsStateWithLifecycle()
    LocalTrackPage(
        title = "На устройстве",
        tracks = tracks,
        container = container,
        onBack = onBack,
        bottomContentPadding = bottomContentPadding
    )
}

@Composable
fun OfflineMixScreen(
    container: AppContainer,
    onBack: () -> Unit,
    bottomContentPadding: PaddingValues = PaddingValues(0.dp)
) {
    val downloaded by container.downloadManager.downloadedTracks.collectAsStateWithLifecycle()
    val liked by container.cachedLikedTracks.collectAsStateWithLifecycle()
    val downloadedIds = remember(downloaded) { downloaded.map { it.id }.toSet() }
    val mixTracks = remember(downloaded, liked) {
        (downloaded + liked.filter { downloadedIds.contains(it.id) }).distinctBy { it.id }
    }
    LocalTrackPage(
        title = "Офлайн-микс",
        tracks = mixTracks,
        container = container,
        onBack = onBack,
        bottomContentPadding = bottomContentPadding
    )
}

@Composable
private fun LocalTrackPage(
    title: String,
    tracks: List<Track>,
    container: AppContainer,
    onBack: () -> Unit,
    bottomContentPadding: PaddingValues
) {
    val likedIds by container.likedTrackIds.collectAsStateWithLifecycle()
    val currentTrackId by remember(container) {
        container.playerController.state.map { it.currentTrack?.id }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(initialValue = container.playerController.state.value.currentTrack?.id)

    var query by rememberSaveable { mutableStateOf("") }
    var order by rememberSaveable { mutableStateOf(TrackOrder.ORIGINAL) }

    val filtered = remember(tracks, query, order) {
        val trimmed = query.trim()
        val matched = if (trimmed.isEmpty()) {
            tracks
        } else {
            tracks.filter {
                it.title.contains(trimmed, ignoreCase = true) ||
                    it.artistNames.contains(trimmed, ignoreCase = true)
            }
        }
        sortTracks(matched, order)
    }

    val playInteraction = remember { MutableInteractionSource() }
    val shuffleInteraction = remember { MutableInteractionSource() }

    Column(modifier = Modifier.fillMaxSize()) {
        SubPageBackHeader(title = title, onBack = onBack)
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                start = 16.dp,
                end = 16.dp,
                top = 4.dp,
                bottom = (bottomContentPadding.calculateBottomPadding() + 24.dp).coerceAtLeast(148.dp)
            ),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            item(key = "local_search") {
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it },
                    placeholder = {
                        Text("В этой подборке", color = Color.White.copy(alpha = 0.45f))
                    },
                    leadingIcon = {
                        Icon(
                            imageVector = Icons.Rounded.Search,
                            contentDescription = null,
                            tint = Color.White.copy(alpha = 0.55f),
                            modifier = Modifier.size(18.dp)
                        )
                    },
                    trailingIcon = {
                        if (query.isNotEmpty()) {
                            IconButton(onClick = { query = "" }) {
                                Icon(
                                    imageVector = Icons.Rounded.Close,
                                    contentDescription = "Очистить",
                                    tint = Color.White.copy(alpha = 0.55f),
                                    modifier = Modifier.size(18.dp)
                                )
                            }
                        }
                    },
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
                    modifier = Modifier.fillMaxWidth()
                )
            }

            item(key = "local_controls") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    TrackSortMenuButton(
                        order = order,
                        includeAdded = false,
                        onSelect = { order = it }
                    )
                    if (filtered.isNotEmpty()) {
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Surface(
                                onClick = {
                                    container.playerController.playQueue(filtered, startIndex = 0, shuffle = false)
                                },
                                interactionSource = playInteraction,
                                shape = CircleShape,
                                color = VasyanColors.MintAccent,
                                modifier = Modifier.pressScale(playInteraction)
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                                ) {
                                    Icon(
                                        imageVector = Icons.Rounded.PlayArrow,
                                        contentDescription = null,
                                        tint = VasyanColors.AmbientBase,
                                        modifier = Modifier.size(18.dp)
                                    )
                                    Text(
                                        text = "Слушать",
                                        style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold),
                                        color = VasyanColors.AmbientBase
                                    )
                                }
                            }
                            Surface(
                                onClick = {
                                    val idx = filtered.indices.random()
                                    container.playerController.playQueue(filtered, startIndex = idx, shuffle = true)
                                },
                                interactionSource = shuffleInteraction,
                                shape = CircleShape,
                                color = Color.White.copy(alpha = 0.09f),
                                modifier = Modifier.pressScale(shuffleInteraction)
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                                ) {
                                    Icon(
                                        imageVector = Icons.Rounded.Shuffle,
                                        contentDescription = null,
                                        tint = Color.White,
                                        modifier = Modifier.size(17.dp)
                                    )
                                    Text(
                                        text = "Перемешать",
                                        style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold),
                                        color = Color.White
                                    )
                                }
                            }
                        }
                        Text(
                            text = "Треков · ${filtered.size}",
                            style = MaterialTheme.typography.labelSmall,
                            color = VasyanColors.TextSecondary
                        )
                    }
                }
            }

            if (tracks.isEmpty()) {
                item(key = "local_empty") {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 48.dp),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = "Здесь пока пусто",
                            style = MaterialTheme.typography.bodyMedium,
                            color = VasyanColors.TextSecondary
                        )
                    }
                }
            } else if (filtered.isEmpty()) {
                item(key = "local_no_match") {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 48.dp),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = "Ничего не найдено",
                            style = MaterialTheme.typography.bodyMedium,
                            color = VasyanColors.TextSecondary
                        )
                    }
                }
            } else {
                itemsIndexed(
                    items = filtered,
                    key = { index, track -> "local_${index}_${track.id}" }
                ) { index, track ->
                    TrackRow(
                        track = track,
                        isLiked = likedIds.contains(track.id),
                        isPlayingCurrent = currentTrackId == track.id,
                        onClick = {
                            container.playerController.playQueue(filtered, startIndex = index, shuffle = false)
                        },
                        onToggleLike = { container.toggleLike(track) }
                    )
                }
            }
        }
    }
}

@Composable
fun ImportPlaylistScreen(
    container: AppContainer,
    onBack: () -> Unit,
    bottomContentPadding: PaddingValues = PaddingValues(0.dp)
) {
    val scope = rememberCoroutineScope()
    val focusManager = LocalFocusManager.current
    val reducedMotion = rememberReducedMotion()

    var rawText by rememberSaveable { mutableStateOf("") }
    var resolvedTitle by remember { mutableStateOf("") }
    var resolvedTracks by remember { mutableStateOf<List<Track>>(emptyList()) }
    var statusText by remember { mutableStateOf("") }
    var resolveJob by remember { mutableStateOf<Job?>(null) }
    var isImportingLikes by remember { mutableStateOf(false) }
    var confirmFavorites by remember { mutableStateOf(false) }
    var showSaveDialog by remember { mutableStateOf(false) }

    fun startResolve() {
        focusManager.clearFocus()
        val trimmed = rawText.trim()
        if (trimmed.isEmpty()) return
        resolvedTracks = emptyList()
        resolvedTitle = ""
        statusText = ""

        resolveJob?.cancel()
        resolveJob = scope.launch {
            try {
                val spotifyUrl = trimmed.takeIf { isSpotifyPlaylistUrl(it) }
                val ytPlaylistId = if (spotifyUrl == null) extractYoutubePlaylistId(trimmed) else null

                if (spotifyUrl != null) {
                    statusText = "Загружаем плейлист Spotify…"
                    val spotify = withContext(Dispatchers.IO) { container.apiClient.importSpotify(spotifyUrl) }
                    resolvedTitle = spotify.title
                    val found = mutableListOf<Track>()
                    val seen = mutableSetOf<String>()
                    spotify.tracks.forEachIndexed { i, sp ->
                        statusText = "Ищем · ${i + 1} из ${spotify.tracks.size}"
                        val q = listOf(sp.artist, sp.title).filter { it.isNotBlank() }.joinToString(" - ")
                        val match = withContext(Dispatchers.IO) {
                            runCatching {
                                container.apiClient.search(q, type = "track").items
                                    .filterIsInstance<SearchResult.TrackItem>()
                                    .firstOrNull()
                                    ?.toTrack()
                            }.getOrNull()
                        }
                        if (match != null && seen.add(match.id)) {
                            found.add(match)
                        }
                    }
                    resolvedTracks = found
                    statusText = "Получено из каталога · ${found.size}"
                } else if (ytPlaylistId != null) {
                    statusText = "Загружаем плейлист…"
                    val playlist = withContext(Dispatchers.IO) { container.apiClient.getCatalogPlaylist(ytPlaylistId) }
                    resolvedTitle = playlist.title
                    resolvedTracks = playlist.tracks.distinctBy { it.id }
                    statusText = "Получено из каталога · ${resolvedTracks.size}"
                } else {
                    val queries = trimmed.lines().map { it.trim() }.filter { it.isNotEmpty() }
                    if (queries.isEmpty() || queries.size > 50 || queries.any { it.contains("://") || it.length > 180 }) {
                        statusText = "Вставьте ссылку на публичный плейлист или список до 50 песен."
                        return@launch
                    }
                    val found = mutableListOf<Track>()
                    val seen = mutableSetOf<String>()
                    queries.forEachIndexed { i, q ->
                        statusText = "Ищем · ${i + 1} из ${queries.size}"
                        val match = withContext(Dispatchers.IO) {
                            runCatching {
                                container.apiClient.search(q, type = "track").items
                                    .filterIsInstance<SearchResult.TrackItem>()
                                    .firstOrNull()
                                    ?.toTrack()
                            }.getOrNull()
                        }
                        if (match != null && seen.add(match.id)) {
                            found.add(match)
                        }
                    }
                    resolvedTracks = found
                    statusText = "Совпадений без повторов · ${found.size} из ${queries.size}"
                }
            } catch (_: CancellationException) {
                statusText = "Поиск остановлен"
            } catch (t: Throwable) {
                statusText = t.message ?: "Ошибка поиска треков"
            } finally {
                resolveJob = null
            }
        }
    }

    fun importToFavorites() {
        val list = resolvedTracks
        if (list.isEmpty() || isImportingLikes) return
        isImportingLikes = true
        scope.launch {
            try {
                val added = withContext(Dispatchers.IO) {
                    val existing = container.likedTrackIds.value
                    var count = 0
                    for (track in list) {
                        if (!existing.contains(track.id)) {
                            runCatching {
                                container.apiClient.likeTrack(track.id, trackSnapshot = track)
                                container.markTrackLiked(track.id, true)
                                count += 1
                            }
                        }
                    }
                    count
                }
                statusText = if (added == 0) "Все треки уже в избранном" else "Добавлено в избранное · $added"
            } catch (t: Throwable) {
                statusText = t.message ?: "Ошибка сохранения"
            } finally {
                isImportingLikes = false
            }
        }
    }

    val isResolving = resolveJob != null

    Column(modifier = Modifier.fillMaxSize()) {
        SubPageBackHeader(title = "Импорт", onBack = {
            resolveJob?.cancel()
            onBack()
        })
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                start = 16.dp,
                end = 16.dp,
                top = 6.dp,
                bottom = (bottomContentPadding.calculateBottomPadding() + 24.dp).coerceAtLeast(148.dp)
            ),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            item(key = "import_input") {
                Surface(
                    shape = RoundedCornerShape(21.dp),
                    color = Color.White.copy(alpha = 0.07f),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(
                        modifier = Modifier
                            .padding(16.dp)
                            .animateContentSize(if (reducedMotion) tween(0) else VasyanMotion.appleDefaultSpring()),
                        verticalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        OutlinedTextField(
                            value = rawText,
                            onValueChange = { rawText = it },
                            enabled = !isResolving && !isImportingLikes,
                            placeholder = {
                                Text("Ссылка или список треков", color = Color.White.copy(alpha = 0.45f))
                            },
                            minLines = 3,
                            maxLines = 7,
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
                            modifier = Modifier.fillMaxWidth()
                        )
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            if (isResolving) {
                                Button(
                                    onClick = { resolveJob?.cancel() },
                                    shape = CircleShape,
                                    colors = ButtonDefaults.buttonColors(
                                        containerColor = Color.White.copy(alpha = 0.14f),
                                        contentColor = Color.White
                                    )
                                ) {
                                    Text("Остановить")
                                }
                            } else {
                                Button(
                                    onClick = ::startResolve,
                                    enabled = rawText.isNotBlank() && !isImportingLikes,
                                    shape = CircleShape,
                                    colors = ButtonDefaults.buttonColors(
                                        containerColor = VasyanColors.MintAccent,
                                        contentColor = VasyanColors.AmbientBase
                                    )
                                ) {
                                    Text("Найти треки", fontWeight = FontWeight.SemiBold)
                                }
                            }
                            if (isResolving) {
                                CircularProgressIndicator(
                                    color = VasyanColors.MintAccent,
                                    strokeWidth = 2.dp,
                                    modifier = Modifier.size(18.dp)
                                )
                            }
                        }
                        Text(
                            text = "Публичный плейлист Spotify или YouTube Music. Можно вставить список «Артист — песня» по строке на трек.",
                            style = MaterialTheme.typography.bodySmall,
                            color = VasyanColors.TextSecondary
                        )
                    }
                }
            }

            if (statusText.isNotEmpty()) {
                item(key = "import_status") {
                    Text(
                        text = statusText,
                        style = MaterialTheme.typography.bodySmall,
                        color = VasyanColors.TextSecondary,
                        modifier = Modifier.padding(horizontal = 4.dp)
                    )
                }
            }

            if (resolvedTracks.isNotEmpty() && !isResolving) {
                item(key = "import_actions") {
                    Surface(
                        shape = RoundedCornerShape(21.dp),
                        color = Color.White.copy(alpha = 0.07f),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Column(
                            modifier = Modifier.padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(12.dp))
                                    .clickable(enabled = !isImportingLikes) { showSaveDialog = true }
                                    .padding(horizontal = 8.dp, vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp)
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.LibraryAdd,
                                    contentDescription = null,
                                    tint = VasyanColors.MintAccent,
                                    modifier = Modifier.size(22.dp)
                                )
                                Text(
                                    text = "Сохранить в плейлист · ${resolvedTracks.size}",
                                    style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Medium),
                                    color = VasyanColors.TextPrimary
                                )
                            }
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(0.5.dp)
                                    .background(Color.White.copy(alpha = 0.08f))
                            )
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(12.dp))
                                    .clickable(enabled = !isImportingLikes) { confirmFavorites = true }
                                    .padding(horizontal = 8.dp, vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp)
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.FavoriteBorder,
                                    contentDescription = null,
                                    tint = Color.White,
                                    modifier = Modifier.size(22.dp)
                                )
                                Text(
                                    text = if (isImportingLikes) "Сохраняем…" else "Добавить в избранное",
                                    style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Medium),
                                    color = VasyanColors.TextPrimary
                                )
                            }
                            Text(
                                text = "Проверьте найденные версии. Нажмите ×, чтобы исключить трек.",
                                style = MaterialTheme.typography.labelSmall,
                                color = VasyanColors.TextSecondary,
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp)
                            )
                        }
                    }
                }

                itemsIndexed(
                    items = resolvedTracks,
                    key = { index, track -> "imp_${index}_${track.id}" }
                ) { index, track ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(Color.White.copy(alpha = 0.05f))
                            .padding(horizontal = 10.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        VasyanCoverArt(
                            url = track.cover?.url ?: track.cover?.fallbackUrl,
                            contentDescription = track.title,
                            size = 44.dp,
                            shape = RoundedCornerShape(9.dp)
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = track.title,
                                style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                                color = VasyanColors.TextPrimary,
                                softWrap = true,
                                maxLines = 2
                            )
                            Text(
                                text = track.artistNames.ifBlank { "Неизвестный артист" },
                                style = MaterialTheme.typography.labelSmall,
                                color = VasyanColors.TextSecondary,
                                softWrap = true,
                                maxLines = 2
                            )
                        }
                        IconButton(
                            onClick = {
                                resolvedTracks = resolvedTracks.toMutableList().also { it.removeAt(index) }
                            }
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Close,
                                contentDescription = "Убрать",
                                tint = Color.White.copy(alpha = 0.6f),
                                modifier = Modifier.size(18.dp)
                            )
                        }
                    }
                }
            }
        }
    }

    if (confirmFavorites) {
        AlertDialog(
            onDismissRequest = { confirmFavorites = false },
            containerColor = Color(0xFF171B24),
            title = { Text("Добавить треки в избранное?", color = Color.White) },
            text = {
                Text(
                    "Порядок сохранится. Уже добавленные песни останутся на своих местах.",
                    color = VasyanColors.TextSecondary
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    confirmFavorites = false
                    importToFavorites()
                }) {
                    Text("Добавить новые треки", color = VasyanColors.MintAccent)
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmFavorites = false }) {
                    Text("Отмена", color = VasyanColors.TextSecondary)
                }
            }
        )
    }

    if (showSaveDialog) {
        SaveToPlaylistDialog(
            tracks = resolvedTracks,
            initialTitle = resolvedTitle,
            container = container,
            onDismiss = { showSaveDialog = false },
            onSaved = { msg ->
                showSaveDialog = false
                statusText = msg
            }
        )
    }
}

@Composable
private fun SaveToPlaylistDialog(
    tracks: List<Track>,
    initialTitle: String,
    container: AppContainer,
    onDismiss: () -> Unit,
    onSaved: (String) -> Unit
) {
    val scope = rememberCoroutineScope()
    var playlists by remember { mutableStateOf<List<UserPlaylist>>(emptyList()) }
    var newTitle by remember { mutableStateOf(initialTitle) }
    var isBusy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(Unit) {
        runCatching {
            withContext(Dispatchers.IO) { container.apiClient.listPlaylists() }
        }.onSuccess { playlists = it }
    }

    fun saveInto(existing: UserPlaylist?) {
        if (isBusy) return
        val title = newTitle.trim()
        if (existing == null && title.isEmpty()) return
        isBusy = true
        error = null
        scope.launch {
            runCatching {
                withContext(Dispatchers.IO) {
                    val target = existing ?: container.apiClient.createPlaylist(title = title)
                    tracks.forEach { track ->
                        runCatching {
                            container.apiClient.addPlaylistTrack(target.id, track.id, trackSnapshot = track)
                        }
                    }
                    target
                }
            }.onSuccess { target ->
                container.bumpPlaylistVersion()
                onSaved("Сохранено в «${target.title}» · ${tracks.size}")
            }.onFailure { err ->
                error = err.message ?: "Не удалось сохранить плейлист"
                isBusy = false
            }
        }
    }

    Dialog(onDismissRequest = { if (!isBusy) onDismiss() }) {
        Surface(
            shape = VasyanShapes.Panel,
            color = Color(0xFF14161C),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                Text(
                    text = "Добавить · ${tracks.size}",
                    style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                    color = VasyanColors.TextPrimary
                )
                OutlinedTextField(
                    value = newTitle,
                    onValueChange = { newTitle = it },
                    enabled = !isBusy,
                    placeholder = { Text("Новый плейлист", color = Color.White.copy(alpha = 0.45f)) },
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
                    modifier = Modifier.fillMaxWidth()
                )
                Button(
                    onClick = { saveInto(null) },
                    enabled = newTitle.isNotBlank() && !isBusy,
                    shape = CircleShape,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = VasyanColors.MintAccent,
                        contentColor = VasyanColors.AmbientBase
                    ),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(if (isBusy) "Сохраняем…" else "Создать и добавить", fontWeight = FontWeight.SemiBold)
                }
                if (error != null) {
                    Text(text = error.orEmpty(), style = MaterialTheme.typography.bodySmall, color = VasyanColors.AccentWarning)
                }
                if (playlists.isNotEmpty()) {
                    Text(
                        text = "Или в существующий",
                        style = MaterialTheme.typography.labelMedium,
                        color = VasyanColors.TextSecondary
                    )
                    Column(
                        modifier = Modifier.fillMaxWidth(),
                        verticalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        playlists.take(6).forEach { playlist ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .clickable(enabled = !isBusy) { saveInto(playlist) }
                                    .padding(horizontal = 8.dp, vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp)
                            ) {
                                PlaylistMosaic(
                                    coverUrls = playlist.coverUrls,
                                    cornerRadius = 8.dp,
                                    modifier = Modifier.size(36.dp)
                                )
                                Text(
                                    text = playlist.title,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = VasyanColors.TextPrimary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                            }
                        }
                    }
                }
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    TextButton(onClick = onDismiss, enabled = !isBusy) {
                        Text("Закрыть", color = VasyanColors.TextSecondary)
                    }
                }
            }
        }
    }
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
