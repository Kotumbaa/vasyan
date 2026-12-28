package app.vasyan.android.ui.home

import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.zIndex
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.vasyan.android.R
import app.vasyan.android.core.model.DailyMixItem
import app.vasyan.android.core.model.Track
import app.vasyan.android.core.model.WaveVibe
import app.vasyan.android.playback.RemotePlaybackState
import app.vasyan.android.ui.components.LocalAppHazeState
import app.vasyan.android.ui.components.LocalTrackMenuOpener
import app.vasyan.android.ui.components.PlaybackSettingsDialog
import app.vasyan.android.ui.components.TrackListSkeleton
import app.vasyan.android.ui.components.VasyanCoverArt
import app.vasyan.android.ui.components.VasyanGlassPillButton
import app.vasyan.android.ui.components.VasyanPanel
import app.vasyan.android.ui.components.VasyanTopActionsCapsule
import app.vasyan.android.ui.components.VasyanWordmark
import app.vasyan.android.ui.components.rememberCoverAmbient
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.VasyanShapes
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.hazeSource
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

private enum class HomeContentPhase {
    LOADING,
    ERROR,
    EMPTY,
    CONTENT
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(
    viewModel: HomeViewModel,
    onOpenDailyMix: (DailyMixItem) -> Unit = { viewModel.playDailyMix(it) },
    onOpenLikedTracks: () -> Unit = {},
    bottomContentPadding: PaddingValues = PaddingValues(0.dp)
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val likedIds by viewModel.likedTrackIds.collectAsStateWithLifecycle()
    val playbackPrefs by viewModel.playbackPreferences.collectAsStateWithLifecycle()
    val downloadedTracks by viewModel.downloadedTracks.collectAsStateWithLifecycle()
    val session by viewModel.session.collectAsStateWithLifecycle()
    val remoteState by viewModel.remoteState.collectAsStateWithLifecycle()
    val isLocalSlave by viewModel.isLocalSlave.collectAsStateWithLifecycle()
    val activeRemote = remoteState?.takeIf { !isLocalSlave && (it.isPlaying || it.isSlave || it.track != null) }

    var isSettingsOpen by remember { mutableStateOf(false) }
    var isLanDialogOpen by remember { mutableStateOf(false) }
    var showAllPopular by remember { mutableStateOf(false) }

    val currentPlayingTrackId by remember(viewModel) {
        viewModel.playbackState.map { it.currentTrack?.id }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(initialValue = viewModel.playbackState.value.currentTrack?.id)
    val currentPlayingCoverUrl by remember(viewModel) {
        viewModel.playbackState.map { it.currentTrack?.cover?.url ?: it.currentTrack?.cover?.fallbackUrl }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(
        initialValue = viewModel.playbackState.value.currentTrack?.let { it.cover?.url ?: it.cover?.fallbackUrl }
    )
    val waveUiState by remember(viewModel) {
        viewModel.playbackState.map {
            Triple(it.isWaveActive, it.isWaveLoading, Pair(it.isPlaying, it.waveVibe))
        }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(
        initialValue = Triple(
            viewModel.playbackState.value.isWaveActive,
            viewModel.playbackState.value.isWaveLoading,
            Pair(viewModel.playbackState.value.isPlaying, viewModel.playbackState.value.waveVibe)
        )
    )
    val (isWaveActive, isWaveLoading, wavePlayAndVibe) = waveUiState
    val (isWavePlaying, activeWaveVibeId) = wavePlayAndVibe
    var selectedWaveVibe by remember(activeWaveVibeId) {
        mutableStateOf(WaveVibe.fromId(activeWaveVibeId))
    }

    val haptics = LocalHapticFeedback.current
    val listState = rememberLazyListState()
    val localFallbackHaze = remember { HazeState() }
    val appHazeState = LocalAppHazeState.current ?: localFallbackHaze
    val statusBarTop = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val reducedMotion = rememberReducedMotion()
    val pullRefreshState = rememberPullToRefreshState()
    val contentPhase = when {
        state.isLoading && state.isEmpty -> HomeContentPhase.LOADING
        state.errorMessage != null && state.isEmpty -> HomeContentPhase.ERROR
        state.isEmpty -> HomeContentPhase.EMPTY
        else -> HomeContentPhase.CONTENT
    }

    // Collect up to 5 distinct covers for the fanned Wave card stack
    val fanCoverUrls = remember(
        currentPlayingCoverUrl,
        state.recentTracks,
        state.likedTracks,
        state.dailyMixes,
        state.popularTracks
    ) {
        val urls = LinkedHashSet<String>()
        currentPlayingCoverUrl?.takeIf { it.isNotBlank() }?.let(urls::add)
        for (t in state.recentTracks) {
            (t.cover?.url ?: t.cover?.fallbackUrl)?.takeIf { it.isNotBlank() }?.let(urls::add)
            if (urls.size >= 5) break
        }
        if (urls.size < 5) {
            for (t in state.likedTracks) {
                (t.cover?.url ?: t.cover?.fallbackUrl)?.takeIf { it.isNotBlank() }?.let(urls::add)
                if (urls.size >= 5) break
            }
        }
        if (urls.size < 5) {
            for (mix in state.dailyMixes) {
                (mix.cover?.url ?: mix.cover?.fallbackUrl ?: mix.tracks.firstOrNull()?.cover?.url)
                    ?.takeIf { it.isNotBlank() }?.let(urls::add)
                if (urls.size >= 5) break
            }
        }
        if (urls.size < 5) {
            for (t in state.popularTracks) {
                (t.cover?.url ?: t.cover?.fallbackUrl)?.takeIf { it.isNotBlank() }?.let(urls::add)
                if (urls.size >= 5) break
            }
        }
        urls.toList()
    }

    val waveSubtitle = remember(state.recentTracks, state.likedTracks, state.dailyMixes, isWaveActive, selectedWaveVibe) {
        val artists = LinkedHashSet<String>()
        for (t in state.recentTracks) {
            val primary = t.artistNames.split(",", "feat.", "ft.", "&").firstOrNull()?.trim().orEmpty()
            if (primary.isNotBlank()) artists.add(primary)
            if (artists.size >= 2) break
        }
        if (artists.size < 2) {
            for (t in state.likedTracks) {
                val primary = t.artistNames.split(",", "feat.", "ft.", "&").firstOrNull()?.trim().orEmpty()
                if (primary.isNotBlank()) artists.add(primary)
                if (artists.size >= 2) break
            }
        }
        when {
            artists.size >= 2 -> "${artists.elementAt(0)}, ${artists.elementAt(1)} и другие"
            artists.size == 1 -> "${artists.elementAt(0)} и другие"
            isWaveActive -> "Настроение: ${selectedWaveVibe.label}"
            else -> "Бесконечный поток под твой вкус"
        }
    }

    val fanAmbient = rememberCoverAmbient(if (currentPlayingCoverUrl.isNullOrBlank()) fanCoverUrls.firstOrNull() else null)
    val warmFallbackTint by animateColorAsState(
        targetValue = fanAmbient?.backdropColor ?: Color.Transparent,
        animationSpec = VasyanMotion.easeOutTween(if (reducedMotion) 0 else VasyanMotion.DURATION_AMBIENT),
        label = "homeFanAmbientTint"
    )

    // Single hazeSource at the screen content root — scrolling content blurs cleanly behind the floating bottom capsules
    Box(
        modifier = Modifier
            .fillMaxSize()
            .hazeSource(state = appHazeState)
            .drawBehind {
                if (currentPlayingCoverUrl.isNullOrBlank() && warmFallbackTint.alpha > 0f) {
                    drawRect(
                        brush = Brush.radialGradient(
                            colors = listOf(
                                warmFallbackTint.copy(alpha = 0.36f),
                                warmFallbackTint.copy(alpha = 0.12f),
                                Color.Transparent
                            ),
                            center = Offset(size.width * 0.5f, size.height * 0.18f),
                            radius = size.width * 0.95f
                        )
                    )
                }
            }
    ) {
        Crossfade(
            targetState = contentPhase,
            animationSpec = VasyanMotion.easeOutTween(if (reducedMotion) 0 else VasyanMotion.DURATION_NORMAL),
            label = "homeContentPhase"
        ) { phase ->
            when (phase) {
                HomeContentPhase.LOADING -> {
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(top = statusBarTop)
                    ) {
                        TransparentHomeHeader(
                            user = session?.user,
                            connectedDeviceName = activeRemote?.deviceName,
                            onDevicesClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                isLanDialogOpen = true
                            },
                            onProfileClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                isSettingsOpen = true
                            }
                        )
                        Spacer(modifier = Modifier.height(16.dp))
                        TrackListSkeleton(count = 8)
                    }
                }

                HomeContentPhase.ERROR -> {
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(top = statusBarTop)
                    ) {
                        TransparentHomeHeader(
                            user = session?.user,
                            connectedDeviceName = activeRemote?.deviceName,
                            onDevicesClick = { isLanDialogOpen = true },
                            onProfileClick = { isSettingsOpen = true }
                        )
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .padding(horizontal = 18.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            VasyanPanel(
                                shape = VasyanShapes.Panel,
                                containerColor = Color.White.copy(alpha = 0.07f),
                                borderColor = Color.Transparent
                            ) {
                                Column(
                                    modifier = Modifier.padding(24.dp),
                                    horizontalAlignment = Alignment.CenterHorizontally
                                ) {
                                    Text(
                                        text = state.errorMessage.orEmpty(),
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = VasyanColors.TextSecondary,
                                        softWrap = true
                                    )
                                    Spacer(modifier = Modifier.height(14.dp))
                                    VasyanGlassPillButton(onClick = viewModel::refresh) {
                                        Text("Попробовать снова")
                                    }
                                }
                            }
                        }
                    }
                }

                HomeContentPhase.EMPTY -> {
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(top = statusBarTop)
                    ) {
                        TransparentHomeHeader(
                            user = session?.user,
                            connectedDeviceName = activeRemote?.deviceName,
                            onDevicesClick = { isLanDialogOpen = true },
                            onProfileClick = { isSettingsOpen = true }
                        )
                        Box(
                            modifier = Modifier.fillMaxSize(),
                            contentAlignment = Alignment.Center
                        ) {
                            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                Text(
                                    text = "Пока здесь пусто",
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = VasyanColors.TextSecondary
                                )
                                Spacer(modifier = Modifier.height(12.dp))
                                VasyanGlassPillButton(onClick = viewModel::refresh) {
                                    Text("Обновить")
                                }
                            }
                        }
                    }
                }

                HomeContentPhase.CONTENT -> {
                    val isRefreshing = state.isLoading && !state.isEmpty
                    val screenWidthDp = LocalConfiguration.current.screenWidthDp.dp
                    val recentColumnWidth = (screenWidthDp - 52.dp).coerceIn(270.dp, 340.dp)

                    PullToRefreshBox(
                        isRefreshing = isRefreshing,
                        onRefresh = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            viewModel.refresh()
                        },
                        state = pullRefreshState,
                        indicator = {
                            PullToRefreshDefaults.Indicator(
                                state = pullRefreshState,
                                isRefreshing = isRefreshing,
                                containerColor = VasyanColors.BgElevated,
                                color = Color.White,
                                modifier = Modifier
                                    .align(Alignment.TopCenter)
                                    .padding(top = statusBarTop + 56.dp)
                            )
                        },
                        modifier = Modifier.fillMaxSize()
                    ) {
                        LazyColumn(
                            state = listState,
                            modifier = Modifier.fillMaxSize(),
                            contentPadding = PaddingValues(
                                top = statusBarTop + 6.dp,
                                bottom = (bottomContentPadding.calculateBottomPadding() + 28.dp).coerceAtLeast(168.dp)
                            )
                        ) {
                            // 0. Transparent inline header (NO top bar rectangle — flows right over ambient glow)
                            item(key = "home_header") {
                                TransparentHomeHeader(
                                    user = session?.user,
                                    connectedDeviceName = activeRemote?.deviceName,
                                    onDevicesClick = {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        isLanDialogOpen = true
                                    },
                                    onProfileClick = {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        isSettingsOpen = true
                                    }
                                )
                                Spacer(modifier = Modifier.height(6.dp))
                            }

                            // 1. 5-Card Fanned Cover Stack ("Моя волна") — NO panel/box wrapper
                            item(key = "wave_hero") {
                                WaveCoverFan(
                                    coverUrls = fanCoverUrls,
                                    isPlaying = isWaveActive && isWavePlaying,
                                    selectedVibe = selectedWaveVibe,
                                    onClick = {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        viewModel.startOrToggleMyWave(selectedWaveVibe)
                                    }
                                )

                                Spacer(modifier = Modifier.height(14.dp))

                                val playInteraction = remember { MutableInteractionSource() }
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(horizontal = 18.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.SpaceBetween
                                ) {
                                    Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                                        Text(
                                            text = "Моя волна",
                                            style = MaterialTheme.typography.headlineMedium.copy(
                                                fontSize = 28.sp,
                                                fontWeight = FontWeight.Bold,
                                                letterSpacing = (-0.6).sp
                                            ),
                                            color = Color.White
                                        )
                                        Spacer(modifier = Modifier.height(2.dp))
                                        Text(
                                            text = waveSubtitle,
                                            style = MaterialTheme.typography.bodyMedium.copy(
                                                fontSize = 14.5.sp
                                            ),
                                            color = Color.White.copy(alpha = 0.56f),
                                            softWrap = true
                                        )
                                    }

                                    Surface(
                                        onClick = {
                                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                            viewModel.startOrToggleMyWave(selectedWaveVibe)
                                        },
                                        enabled = !isWaveLoading,
                                        interactionSource = playInteraction,
                                        shape = CircleShape,
                                        color = Color.White,
                                        modifier = Modifier
                                            .size(58.dp)
                                            .pressScale(playInteraction, targetScale = 0.92f)
                                    ) {
                                        Box(contentAlignment = Alignment.Center) {
                                            if (isWaveLoading) {
                                                CircularProgressIndicator(
                                                    modifier = Modifier.size(22.dp),
                                                    strokeWidth = 2.5.dp,
                                                    color = VasyanColors.AmbientBase
                                                )
                                            } else {
                                                Icon(
                                                    imageVector = if (isWaveActive && isWavePlaying) {
                                                        Icons.Rounded.Pause
                                                    } else {
                                                        Icons.Rounded.PlayArrow
                                                    },
                                                    contentDescription = if (isWaveActive && isWavePlaying) "Пауза" else "Слушать",
                                                    tint = VasyanColors.AmbientBase,
                                                    modifier = Modifier.size(32.dp)
                                                )
                                            }
                                        }
                                    }
                                }

                                Spacer(modifier = Modifier.height(14.dp))

                                WaveMoodPillsRow(
                                    selectedVibe = selectedWaveVibe,
                                    onSelectVibe = { vibe ->
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        selectedWaveVibe = vibe
                                        viewModel.selectWaveVibe(vibe)
                                    }
                                )

                                Spacer(modifier = Modifier.height(24.dp))
                            }

                            // 2. "Недавно играло >" — Multi-column 3-row carousel with peeking next column
                            if (state.recentTracks.isNotEmpty()) {
                                item(key = "recent_header") {
                                    HomeSectionHeader(
                                        title = "Недавно играло",
                                        showChevron = true
                                    )
                                }
                                item(key = "recent_columns") {
                                    val columns = state.recentTracks.take(18).chunked(3)
                                    LazyRow(
                                        contentPadding = PaddingValues(horizontal = 18.dp),
                                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                                        modifier = Modifier.fillMaxWidth()
                                    ) {
                                        itemsIndexed(
                                            items = columns,
                                            key = { colIdx, _ -> "recent_col_$colIdx" }
                                        ) { colIdx, colTracks ->
                                            Column(
                                                modifier = Modifier.width(recentColumnWidth),
                                                verticalArrangement = Arrangement.spacedBy(12.dp)
                                            ) {
                                                colTracks.forEachIndexed { rowIdx, track ->
                                                    val globalIndex = colIdx * 3 + rowIdx
                                                    IosHomeTrackRow(
                                                        track = track,
                                                        isLiked = likedIds.contains(track.id),
                                                        isPlayingCurrent = currentPlayingTrackId == track.id,
                                                        onClick = { viewModel.playRecentTrackAt(globalIndex) }
                                                    )
                                                }
                                            }
                                        }
                                    }
                                    Spacer(modifier = Modifier.height(26.dp))
                                }
                            }

                            // 3. "Ваши миксы" — Large 176.dp rounded posters
                            if (state.dailyMixes.isNotEmpty()) {
                                item(key = "mixes_header") {
                                    HomeSectionHeader(title = "Ваши миксы")
                                }
                                item(key = "mixes_row") {
                                    LazyRow(
                                        contentPadding = PaddingValues(horizontal = 18.dp),
                                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                                        modifier = Modifier.fillMaxWidth()
                                    ) {
                                        itemsIndexed(
                                            items = state.dailyMixes,
                                            key = { index, mix -> "mix_${mix.id}_$index" }
                                        ) { _, mix ->
                                            DailyMixCard(
                                                mix = mix,
                                                onClick = { onOpenDailyMix(mix) },
                                                onPlayClick = {
                                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                    viewModel.playDailyMix(mix)
                                                }
                                            )
                                        }
                                    }
                                    Spacer(modifier = Modifier.height(26.dp))
                                }
                            }

                            // 4. "Любимые треки >"
                            if (state.likedTracks.isNotEmpty()) {
                                item(key = "liked_header") {
                                    HomeSectionHeader(
                                        title = "Любимые треки",
                                        showChevron = true,
                                        onClick = onOpenLikedTracks
                                    )
                                }
                                item(key = "liked_row") {
                                    LazyRow(
                                        contentPadding = PaddingValues(horizontal = 18.dp),
                                        horizontalArrangement = Arrangement.spacedBy(13.dp),
                                        modifier = Modifier.fillMaxWidth()
                                    ) {
                                        itemsIndexed(
                                            items = state.likedTracks.take(18),
                                            key = { index, track -> "liked_${track.id}_$index" }
                                        ) { index, track ->
                                            CoverRailCard(
                                                track = track,
                                                isPlayingCurrent = currentPlayingTrackId == track.id,
                                                onClick = { viewModel.playLikedTrackAt(index) }
                                            )
                                        }
                                    }
                                    Spacer(modifier = Modifier.height(26.dp))
                                }
                            }

                            // 5. "Сейчас слушают" — Clean borderless rows directly on backdrop
                            if (state.popularTracks.isNotEmpty()) {
                                item(key = "listening_now_header") {
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(horizontal = 18.dp, vertical = 6.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.SpaceBetween
                                    ) {
                                        Text(
                                            text = "Сейчас слушают",
                                            style = MaterialTheme.typography.titleLarge.copy(
                                                fontSize = 21.sp,
                                                fontWeight = FontWeight.Bold,
                                                letterSpacing = (-0.3).sp
                                            ),
                                            color = Color.White
                                        )
                                        if (state.popularTracks.size > 6) {
                                            val toggleInteraction = remember { MutableInteractionSource() }
                                            Surface(
                                                onClick = {
                                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                    showAllPopular = !showAllPopular
                                                },
                                                interactionSource = toggleInteraction,
                                                shape = CircleShape,
                                                color = Color.White.copy(alpha = 0.09f),
                                                modifier = Modifier.pressScale(toggleInteraction, targetScale = 0.94f)
                                            ) {
                                                Text(
                                                    text = if (showAllPopular) "Свернуть" else "Все",
                                                    style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.SemiBold),
                                                    color = Color.White,
                                                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 5.dp)
                                                )
                                            }
                                        }
                                    }
                                    Spacer(modifier = Modifier.height(6.dp))
                                }
                                item(key = "listening_now_list") {
                                    val visiblePopular = state.popularTracks.take(if (showAllPopular) 16 else 6)
                                    Column(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(horizontal = 18.dp)
                                            .animateContentSize(
                                                animationSpec = if (reducedMotion) snap() else VasyanMotion.appleDefaultSpring()
                                            ),
                                        verticalArrangement = Arrangement.spacedBy(12.dp)
                                    ) {
                                        visiblePopular.forEachIndexed { index, track ->
                                            IosHomeTrackRow(
                                                track = track,
                                                isLiked = likedIds.contains(track.id),
                                                isPlayingCurrent = currentPlayingTrackId == track.id,
                                                onClick = { viewModel.playPopularTrackAt(index) }
                                            )
                                        }
                                    }
                                    Spacer(modifier = Modifier.height(26.dp))
                                }
                            }

                            // 6. "Чаще всего слушаете"
                            if (state.mostPlayedTracks.isNotEmpty()) {
                                item(key = "most_played_header") {
                                    HomeSectionHeader(title = "Чаще всего слушаете")
                                }
                                item(key = "most_played_row") {
                                    LazyRow(
                                        contentPadding = PaddingValues(horizontal = 18.dp),
                                        horizontalArrangement = Arrangement.spacedBy(13.dp),
                                        modifier = Modifier.fillMaxWidth()
                                    ) {
                                        itemsIndexed(
                                            items = state.mostPlayedTracks.take(18),
                                            key = { index, track -> "most_played_${track.id}_$index" }
                                        ) { index, track ->
                                            CoverRailCard(
                                                track = track,
                                                isPlayingCurrent = currentPlayingTrackId == track.id,
                                                onClick = { viewModel.playMostPlayedTrackAt(index) }
                                            )
                                        }
                                    }
                                    Spacer(modifier = Modifier.height(16.dp))
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if (isLanDialogOpen) {
        LanStatusDialog(
            remote = activeRemote,
            onHandoffToPhone = {
                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                viewModel.handoffToPhone()
                isLanDialogOpen = false
            },
            onDismiss = { isLanDialogOpen = false }
        )
    }

    if (isSettingsOpen) {
        PlaybackSettingsDialog(
            preferences = playbackPrefs,
            downloadedCount = downloadedTracks.size,
            onTogglePriority = viewModel::setHasPlatformPriority,
            onSelectPlatform = viewModel::setPreferredPlatform,
            onRedownloadAndClearCache = {
                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                viewModel.redownloadAllAndClearCache()
                isSettingsOpen = false
            },
            onDismiss = { isSettingsOpen = false }
        )
    }
}

@Composable
private fun TransparentHomeHeader(
    user: app.vasyan.android.core.model.AuthUser?,
    connectedDeviceName: String?,
    onDevicesClick: () -> Unit,
    onProfileClick: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 18.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        VasyanWordmark()
        VasyanTopActionsCapsule(
            user = user,
            connectedDeviceName = connectedDeviceName,
            onDevicesClick = onDevicesClick,
            onProfileClick = onProfileClick
        )
    }
}

@Composable
private fun WaveCoverFan(
    coverUrls: List<String>,
    isPlaying: Boolean,
    selectedVibe: WaveVibe,
    onClick: () -> Unit
) {
    val reducedMotion = rememberReducedMotion()
    val interactionSource = remember { MutableInteractionSource() }
    val spreadFactor by animateFloatAsState(
        targetValue = if (isPlaying) 1.04f else 1.0f,
        animationSpec = if (reducedMotion) snap() else VasyanMotion.appleDefaultSpring(),
        label = "waveFanSpread"
    )
    val centerScale by animateFloatAsState(
        targetValue = if (isPlaying) 1.025f else 1.0f,
        animationSpec = if (reducedMotion) snap() else VasyanMotion.appleDefaultSpring(),
        label = "waveFanCenterScale"
    )
    val vibeShiftDp by animateDpAsState(
        targetValue = if (WaveVibe.entries.indexOf(selectedVibe) % 2 == 0) 0.dp else 2.dp,
        animationSpec = if (reducedMotion) snap() else VasyanMotion.appleDefaultSpring(),
        label = "waveFanVibeShift"
    )

    // Slot ordering: far-left (-2), far-right (+2), mid-left (-1), mid-right (+1), center (0)
    fun urlAt(slot: Int): String? = when {
        coverUrls.isEmpty() -> null
        slot == 0 -> coverUrls[0]
        slot == -1 -> coverUrls.getOrNull(1) ?: coverUrls[0]
        slot == 1 -> coverUrls.getOrNull(2) ?: coverUrls.getOrNull(1) ?: coverUrls[0]
        slot == -2 -> coverUrls.getOrNull(3) ?: coverUrls.getOrNull(1) ?: coverUrls[0]
        else -> coverUrls.getOrNull(4) ?: coverUrls.getOrNull(2) ?: coverUrls[0]
    }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(206.dp)
            .pressScale(interactionSource, targetScale = 0.97f)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        // Far-left (-2)
        FanCard(
            url = urlAt(-2),
            size = 116.dp,
            cornerRadius = 16.dp,
            translationX = (-118f * spreadFactor).dp,
            translationY = 14.dp + vibeShiftDp,
            rotationZ = -17f * spreadFactor,
            alpha = 0.70f,
            shadowElevation = 4.dp,
            zIndex = 1f
        )
        // Far-right (+2)
        FanCard(
            url = urlAt(2),
            size = 116.dp,
            cornerRadius = 16.dp,
            translationX = (118f * spreadFactor).dp,
            translationY = 14.dp - vibeShiftDp,
            rotationZ = 17f * spreadFactor,
            alpha = 0.70f,
            shadowElevation = 4.dp,
            zIndex = 1f
        )
        // Mid-left (-1)
        FanCard(
            url = urlAt(-1),
            size = 142.dp,
            cornerRadius = 18.dp,
            translationX = (-66f * spreadFactor).dp,
            translationY = 6.dp,
            rotationZ = -9f * spreadFactor,
            alpha = 0.92f,
            shadowElevation = 10.dp,
            zIndex = 2f
        )
        // Mid-right (+1)
        FanCard(
            url = urlAt(1),
            size = 142.dp,
            cornerRadius = 18.dp,
            translationX = (66f * spreadFactor).dp,
            translationY = 6.dp,
            rotationZ = 9f * spreadFactor,
            alpha = 0.92f,
            shadowElevation = 10.dp,
            zIndex = 2f
        )
        // Center (0)
        FanCard(
            url = urlAt(0),
            size = 166.dp,
            cornerRadius = 20.dp,
            translationX = 0.dp,
            translationY = 0.dp,
            rotationZ = 0f,
            alpha = 1f,
            scale = centerScale,
            shadowElevation = 18.dp,
            zIndex = 3f
        )
    }
}

@Composable
private fun FanCard(
    url: String?,
    size: androidx.compose.ui.unit.Dp,
    cornerRadius: androidx.compose.ui.unit.Dp,
    translationX: androidx.compose.ui.unit.Dp,
    translationY: androidx.compose.ui.unit.Dp,
    rotationZ: Float,
    alpha: Float,
    shadowElevation: androidx.compose.ui.unit.Dp,
    zIndex: Float,
    scale: Float = 1f
) {
    val shape = RoundedCornerShape(cornerRadius)
    Box(
        modifier = Modifier
            .zIndex(zIndex)
            .size(size)
            .graphicsLayer {
                this.translationX = translationX.toPx()
                this.translationY = translationY.toPx()
                this.rotationZ = rotationZ
                this.alpha = alpha
                this.scaleX = scale
                this.scaleY = scale
                this.shadowElevation = shadowElevation.toPx()
                this.shape = shape
                this.clip = true
            }
            .background(VasyanColors.BgPanel)
    ) {
        VasyanCoverArt(
            url = url,
            contentDescription = null,
            size = size,
            shape = shape
        )
    }
}

@Composable
private fun WaveMoodPillsRow(
    selectedVibe: WaveVibe,
    onSelectVibe: (WaveVibe) -> Unit
) {
    val reducedMotion = rememberReducedMotion()
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    val moodListState = rememberLazyListState()
    val selectedIndex = WaveVibe.entries.indexOf(selectedVibe).coerceAtLeast(0)

    LaunchedEffect(selectedIndex) {
        if (reducedMotion) {
            moodListState.scrollToItem(selectedIndex)
        } else {
            moodListState.animateScrollToItem(selectedIndex)
        }
    }

    LazyRow(
        state = moodListState,
        contentPadding = PaddingValues(horizontal = 18.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        itemsIndexed(
            items = WaveVibe.entries,
            key = { _, v -> v.id }
        ) { _, vibe ->
            val isSelected = selectedVibe == vibe
            val chipInteraction = remember(vibe) { MutableInteractionSource() }
            val chipBg by animateColorAsState(
                targetValue = if (isSelected) Color.White else Color.White.copy(alpha = 0.09f),
                animationSpec = VasyanMotion.easeOutTween(fastDuration),
                label = "waveMoodPillBg"
            )
            val chipText by animateColorAsState(
                targetValue = if (isSelected) VasyanColors.AmbientBase else Color.White.copy(alpha = 0.86f),
                animationSpec = VasyanMotion.easeOutTween(fastDuration),
                label = "waveMoodPillText"
            )
            Surface(
                onClick = { onSelectVibe(vibe) },
                interactionSource = chipInteraction,
                shape = CircleShape,
                color = chipBg,
                modifier = Modifier
                    .height(38.dp)
                    .pressScale(chipInteraction, targetScale = 0.95f)
            ) {
                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier.padding(horizontal = 16.dp)
                ) {
                    Text(
                        text = vibe.label,
                        style = MaterialTheme.typography.labelLarge.copy(
                            fontSize = 14.5.sp,
                            fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium
                        ),
                        color = chipText
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun IosHomeTrackRow(
    track: Track,
    isLiked: Boolean,
    isPlayingCurrent: Boolean,
    onClick: () -> Unit
) {
    val openTrackMenu = LocalTrackMenuOpener.current
    val haptics = LocalHapticFeedback.current
    val interactionSource = remember { MutableInteractionSource() }
    val reducedMotion = rememberReducedMotion()
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    val coverShape = RoundedCornerShape(10.dp)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .combinedClickable(
                interactionSource = interactionSource,
                indication = null,
                onClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    onClick()
                },
                onLongClick = openTrackMenu?.let { opener ->
                    {
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        opener(track)
                    }
                }
            )
            .pressScale(interactionSource, targetScale = 0.98f),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(modifier = Modifier.size(52.dp), contentAlignment = Alignment.Center) {
            VasyanCoverArt(
                url = track.cover?.url ?: track.cover?.fallbackUrl,
                contentDescription = track.title,
                size = 52.dp,
                shape = coverShape
            )
            androidx.compose.animation.AnimatedVisibility(
                visible = isPlayingCurrent,
                enter = fadeIn(VasyanMotion.easeOutTween(fastDuration)),
                exit = fadeOut(VasyanMotion.easeOutTween(fastDuration))
            ) {
                Box(
                    modifier = Modifier
                        .size(52.dp)
                        .clip(coverShape)
                        .background(VasyanColors.AmbientBase.copy(alpha = 0.56f)),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        imageVector = Icons.Rounded.GraphicEq,
                        contentDescription = null,
                        tint = VasyanColors.MintAccent,
                        modifier = Modifier.size(20.dp)
                    )
                }
            }
        }

        Column(
            modifier = Modifier
                .weight(1f)
                .padding(start = 12.dp, end = 4.dp)
        ) {
            Text(
                text = track.title,
                style = MaterialTheme.typography.labelLarge.copy(
                    fontSize = 15.sp,
                    lineHeight = 19.sp,
                    fontWeight = FontWeight.SemiBold
                ),
                color = if (isPlayingCurrent) VasyanColors.MintAccent else Color.White,
                maxLines = 2,
                softWrap = true
            )
            Spacer(modifier = Modifier.height(2.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (isLiked) {
                    Icon(
                        painter = painterResource(R.drawable.ic_mgc_heart_fill),
                        contentDescription = null,
                        tint = Color.White.copy(alpha = 0.88f),
                        modifier = Modifier.size(12.dp)
                    )
                    Spacer(modifier = Modifier.width(5.dp))
                }
                Text(
                    text = track.artistNames.ifBlank { "Неизвестный артист" },
                    style = MaterialTheme.typography.bodySmall.copy(
                        fontSize = 13.5.sp
                    ),
                    color = Color.White.copy(alpha = 0.55f),
                    maxLines = 1,
                    softWrap = true
                )
            }
        }

        if (openTrackMenu != null) {
            IconButton(
                onClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    openTrackMenu(track)
                },
                modifier = Modifier.size(34.dp)
            ) {
                Icon(
                    imageVector = Icons.Rounded.MoreHoriz,
                    contentDescription = "Меню трека",
                    tint = Color.White.copy(alpha = 0.72f),
                    modifier = Modifier.size(20.dp)
                )
            }
        }
    }
}

@Composable
private fun HomeSectionHeader(
    title: String,
    showChevron: Boolean = false,
    onClick: (() -> Unit)? = null
) {
    val interactionSource = remember { MutableInteractionSource() }
    val rowModifier = if (onClick != null) {
        Modifier
            .fillMaxWidth()
            .pressScale(interactionSource, targetScale = 0.98f)
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                onClick = onClick
            )
            .padding(horizontal = 18.dp, vertical = 8.dp)
    } else {
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 18.dp, vertical = 8.dp)
    }
    Row(
        modifier = rowModifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp)
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleLarge.copy(
                fontSize = 21.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = (-0.3).sp
            ),
            color = Color.White
        )
        if (showChevron) {
            Icon(
                imageVector = Icons.Rounded.ChevronRight,
                contentDescription = null,
                tint = Color.White.copy(alpha = 0.55f),
                modifier = Modifier.size(19.dp)
            )
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun CoverRailCard(
    track: Track,
    isPlayingCurrent: Boolean,
    onClick: () -> Unit
) {
    val cardShape = RoundedCornerShape(14.dp)
    val interactionSource = remember { MutableInteractionSource() }
    val openTrackMenu = LocalTrackMenuOpener.current
    val haptics = LocalHapticFeedback.current
    val reducedMotion = rememberReducedMotion()
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST

    Column(
        modifier = Modifier
            .width(148.dp)
            .pressScale(interactionSource, targetScale = 0.96f)
            .clip(cardShape)
            .combinedClickable(
                interactionSource = interactionSource,
                indication = null,
                onClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    onClick()
                },
                onLongClick = openTrackMenu?.let { opener ->
                    {
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        opener(track)
                    }
                }
            )
            .padding(bottom = 4.dp)
    ) {
        Box(modifier = Modifier.size(148.dp)) {
            VasyanCoverArt(
                url = track.cover?.url ?: track.cover?.fallbackUrl,
                contentDescription = track.title,
                size = 148.dp,
                shape = cardShape
            )
            androidx.compose.animation.AnimatedVisibility(
                visible = isPlayingCurrent,
                enter = fadeIn(VasyanMotion.easeOutTween(fastDuration)) +
                    scaleIn(VasyanMotion.easeOutTween(fastDuration), initialScale = 0.8f),
                exit = fadeOut(VasyanMotion.easeOutTween(fastDuration)) +
                    scaleOut(VasyanMotion.easeOutTween(fastDuration), targetScale = 0.8f),
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(8.dp)
            ) {
                Box(
                    modifier = Modifier
                        .size(32.dp)
                        .clip(CircleShape)
                        .background(VasyanColors.BgElevated.copy(alpha = 0.86f)),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        imageVector = Icons.Rounded.GraphicEq,
                        contentDescription = null,
                        tint = VasyanColors.MintAccent,
                        modifier = Modifier.size(17.dp)
                    )
                }
            }
        }

        Spacer(modifier = Modifier.height(7.dp))

        Text(
            text = track.title,
            style = MaterialTheme.typography.labelLarge.copy(
                fontSize = 14.sp,
                lineHeight = 17.5.sp,
                fontWeight = if (isPlayingCurrent) FontWeight.Bold else FontWeight.SemiBold
            ),
            color = if (isPlayingCurrent) VasyanColors.MintAccent else Color.White,
            maxLines = 2,
            softWrap = true
        )
        Spacer(modifier = Modifier.height(1.dp))
        Text(
            text = track.artistNames.ifBlank { "Неизвестный артист" },
            style = MaterialTheme.typography.bodySmall.copy(
                fontSize = 12.5.sp,
                lineHeight = 15.5.sp
            ),
            color = Color.White.copy(alpha = 0.56f),
            maxLines = 2,
            softWrap = true
        )
    }
}

@Composable
private fun DailyMixCard(
    mix: DailyMixItem,
    onClick: () -> Unit,
    onPlayClick: () -> Unit
) {
    val cardShape = RoundedCornerShape(18.dp)
    val coverUrl = mix.cover?.url
        ?: mix.cover?.fallbackUrl
        ?: mix.tracks.firstOrNull()?.cover?.url
        ?: mix.tracks.firstOrNull()?.cover?.fallbackUrl
    val subtitle = mix.clusterArtists
        .takeIf { it.isNotEmpty() }
        ?.joinToString(", ")
        ?: mix.tracks.take(3).map { it.artistNames }.filter { it.isNotBlank() }.distinct().joinToString(", ")
            .ifBlank { mix.description }

    val cardInteraction = remember { MutableInteractionSource() }
    val playInteraction = remember { MutableInteractionSource() }

    Column(
        modifier = Modifier
            .width(176.dp)
            .pressScale(cardInteraction, targetScale = 0.97f)
            .clip(cardShape)
            .clickable(interactionSource = cardInteraction, indication = null, onClick = onClick)
            .padding(bottom = 4.dp)
    ) {
        Box(modifier = Modifier.size(176.dp)) {
            VasyanCoverArt(
                url = coverUrl,
                contentDescription = mix.title,
                size = 176.dp,
                shape = cardShape
            )
            if (mix.tracks.isNotEmpty()) {
                Surface(
                    onClick = onPlayClick,
                    interactionSource = playInteraction,
                    shape = CircleShape,
                    color = Color.White,
                    shadowElevation = 4.dp,
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(10.dp)
                        .size(38.dp)
                        .pressScale(playInteraction, targetScale = 0.90f)
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Icon(
                            imageVector = Icons.Rounded.PlayArrow,
                            contentDescription = "Слушать ${mix.title}",
                            tint = VasyanColors.AmbientBase,
                            modifier = Modifier.size(22.dp)
                        )
                    }
                }
            }
        }

        Spacer(modifier = Modifier.height(8.dp))

        Text(
            text = mix.title,
            style = MaterialTheme.typography.labelLarge.copy(
                fontSize = 14.5.sp,
                lineHeight = 18.sp,
                fontWeight = FontWeight.Bold
            ),
            color = Color.White,
            maxLines = 2,
            softWrap = true
        )
        if (subtitle.isNotBlank()) {
            Spacer(modifier = Modifier.height(2.dp))
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodySmall.copy(
                    fontSize = 12.5.sp,
                    lineHeight = 15.5.sp
                ),
                color = Color.White.copy(alpha = 0.56f),
                maxLines = 2,
                softWrap = true
            )
        }
    }
}

@Composable
private fun LanStatusDialog(
    remote: RemotePlaybackState?,
    onHandoffToPhone: () -> Unit,
    onDismiss: () -> Unit
) {
    Dialog(onDismissRequest = onDismiss) {
        VasyanPanel(
            shape = VasyanShapes.Panel,
            containerColor = VasyanColors.BgPanel,
            borderColor = Color.Transparent,
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp)
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Icon(
                        imageVector = if (remote != null) Icons.Rounded.Computer else Icons.Rounded.Devices,
                        contentDescription = null,
                        tint = if (remote != null) VasyanColors.MintAccent else VasyanColors.TextSecondary,
                        modifier = Modifier.size(22.dp)
                    )
                    Text(
                        text = "Устройства рядом",
                        style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                        color = VasyanColors.TextPrimary
                    )
                }

                if (remote != null) {
                    Surface(
                        shape = RoundedCornerShape(16.dp),
                        color = VasyanColors.Fill,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Column(
                            modifier = Modifier.padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            Text(
                                text = remote.deviceName,
                                style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.SemiBold),
                                color = VasyanColors.TextPrimary,
                                softWrap = true
                            )
                            remote.track?.let { remoteTrack ->
                                val statusPrefix = if (remote.isPlaying) "Играет:" else "На паузе:"
                                Text(
                                    text = "$statusPrefix ${remoteTrack.title}" +
                                        if (remoteTrack.artist.isNotBlank()) " — ${remoteTrack.artist}" else "",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = VasyanColors.TextSecondary,
                                    softWrap = true
                                )
                            }
                        }
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.End
                    ) {
                        VasyanGlassPillButton(
                            onClick = onDismiss,
                            containerColor = VasyanColors.Fill
                        ) {
                            Text("Закрыть")
                        }
                        Spacer(modifier = Modifier.width(8.dp))
                        VasyanGlassPillButton(
                            onClick = onHandoffToPhone,
                            containerColor = VasyanColors.BtnPrimaryBg,
                            contentColor = VasyanColors.BtnPrimaryText
                        ) {
                            Text("Перенести на телефон")
                        }
                    }
                } else {
                    Text(
                        text = "Устройства рядом не найдены — откройте vasyan на ПК в той же Wi-Fi сети.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = VasyanColors.TextSecondary,
                        softWrap = true
                    )
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.End
                    ) {
                        VasyanGlassPillButton(
                            onClick = onDismiss,
                            containerColor = VasyanColors.Fill
                        ) {
                            Text("Понятно")
                        }
                    }
                }
            }
        }
    }
}
