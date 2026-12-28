package app.vasyan.android.ui.home

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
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
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.vasyan.android.core.model.DailyMixItem
import app.vasyan.android.core.model.Track
import app.vasyan.android.core.model.WaveVibe
import app.vasyan.android.playback.RemotePlaybackState
import app.vasyan.android.ui.components.LocalAppHazeState
import app.vasyan.android.ui.components.LocalTrackMenuOpener
import app.vasyan.android.ui.components.PlaybackSettingsDialog
import app.vasyan.android.ui.components.TrackListSkeleton
import app.vasyan.android.ui.components.TrackRow
import app.vasyan.android.ui.components.VasyanCoverArt
import app.vasyan.android.ui.components.VasyanGlassPillButton
import app.vasyan.android.ui.components.VasyanPanel
import app.vasyan.android.ui.components.VasyanTopActionsCapsule
import app.vasyan.android.ui.components.VasyanWordmark
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.VasyanShapes
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.HazeStyle
import dev.chrisbanes.haze.HazeTint
import dev.chrisbanes.haze.hazeEffect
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
    val headerHazeState = LocalAppHazeState.current ?: localFallbackHaze
    val statusBarTop = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val headerOverlayHeight = statusBarTop + 62.dp
    val reducedMotion = rememberReducedMotion()
    val pullRefreshState = rememberPullToRefreshState()
    val contentPhase = when {
        state.isLoading && state.isEmpty -> HomeContentPhase.LOADING
        state.errorMessage != null && state.isEmpty -> HomeContentPhase.ERROR
        state.isEmpty -> HomeContentPhase.EMPTY
        else -> HomeContentPhase.CONTENT
    }

    Box(modifier = Modifier.fillMaxSize()) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .hazeSource(state = headerHazeState)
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
                                .padding(top = headerOverlayHeight + 8.dp)
                        ) {
                            TrackListSkeleton(count = 8)
                        }
                    }

                    HomeContentPhase.ERROR -> {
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

                    HomeContentPhase.EMPTY -> {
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

                    HomeContentPhase.CONTENT -> {
                        val isRefreshing = state.isLoading && !state.isEmpty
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
                                    color = VasyanColors.TextPrimary,
                                    modifier = Modifier
                                        .align(Alignment.TopCenter)
                                        .padding(top = headerOverlayHeight + 6.dp)
                                )
                            },
                            modifier = Modifier.fillMaxSize()
                        ) {
                            LazyColumn(
                                state = listState,
                                modifier = Modifier.fillMaxSize(),
                                contentPadding = PaddingValues(
                                    top = headerOverlayHeight + 8.dp,
                                    bottom = (bottomContentPadding.calculateBottomPadding() + 24.dp).coerceAtLeast(148.dp)
                                )
                            ) {
                                // 1. iOS WaveCard ("Моя волна")
                                item(key = "my_wave_card") {
                                    MyWaveCard(
                                        selectedVibe = selectedWaveVibe,
                                        isActive = isWaveActive,
                                        isPlaying = isWaveActive && isWavePlaying,
                                        isLoading = isWaveLoading,
                                        onPlayToggle = {
                                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                            viewModel.startOrToggleMyWave(selectedWaveVibe)
                                        },
                                        onSelectVibe = { vibe ->
                                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                            selectedWaveVibe = vibe
                                            viewModel.selectWaveVibe(vibe)
                                        },
                                        modifier = Modifier.padding(horizontal = 16.dp)
                                    )
                                    Spacer(modifier = Modifier.height(22.dp))
                                }

                                // 2. iOS DailyMixes ("Ваши миксы")
                                if (state.dailyMixes.isNotEmpty()) {
                                    item(key = "mixes_header") {
                                        HomeSectionHeader(title = "Ваши миксы")
                                    }
                                    item(key = "mixes_row") {
                                        LazyRow(
                                            contentPadding = PaddingValues(horizontal = 16.dp),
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
                                        Spacer(modifier = Modifier.height(22.dp))
                                    }
                                }

                                // 3. iOS CoverRail ("Недавно играло")
                                if (state.recentTracks.isNotEmpty()) {
                                    item(key = "recent_header") {
                                        HomeSectionHeader(title = "Недавно играло")
                                    }
                                    item(key = "recent_row") {
                                        LazyRow(
                                            contentPadding = PaddingValues(horizontal = 16.dp),
                                            horizontalArrangement = Arrangement.spacedBy(13.dp),
                                            modifier = Modifier.fillMaxWidth()
                                        ) {
                                            itemsIndexed(
                                                items = state.recentTracks.take(18),
                                                key = { index, track -> "recent_${track.id}_$index" }
                                            ) { index, track ->
                                                CoverRailCard(
                                                    track = track,
                                                    isPlayingCurrent = currentPlayingTrackId == track.id,
                                                    onClick = { viewModel.playRecentTrackAt(index) }
                                                )
                                            }
                                        }
                                        Spacer(modifier = Modifier.height(22.dp))
                                    }
                                }

                                // 4. iOS CoverRail ("Любимые треки")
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
                                            contentPadding = PaddingValues(horizontal = 16.dp),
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
                                        Spacer(modifier = Modifier.height(22.dp))
                                    }
                                }

                                // 5. iOS "Сейчас слушают" (compact vertical list in borderless glass panel)
                                if (state.popularTracks.isNotEmpty()) {
                                    item(key = "listening_now_header") {
                                        Row(
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .padding(horizontal = 16.dp, vertical = 6.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.SpaceBetween
                                        ) {
                                            Text(
                                                text = "Сейчас слушают",
                                                style = MaterialTheme.typography.titleLarge.copy(
                                                    fontSize = 22.sp,
                                                    fontWeight = FontWeight.Bold,
                                                    letterSpacing = (-0.3).sp
                                                ),
                                                color = VasyanColors.TextPrimary
                                            )
                                            if (state.popularTracks.size > 6) {
                                                val toggleInteraction = remember { MutableInteractionSource() }
                                                Surface(
                                                    onClick = {
                                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                        showAllPopular = !showAllPopular
                                                    },
                                                    interactionSource = toggleInteraction,
                                                    shape = VasyanShapes.Pill,
                                                    color = Color.White.copy(alpha = 0.08f),
                                                    modifier = Modifier.pressScale(toggleInteraction, targetScale = 0.94f)
                                                ) {
                                                    Text(
                                                        text = if (showAllPopular) "Свернуть" else "Все",
                                                        style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.SemiBold),
                                                        color = VasyanColors.TextPrimary,
                                                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 5.dp)
                                                    )
                                                }
                                            }
                                        }
                                        Spacer(modifier = Modifier.height(4.dp))
                                    }
                                    item(key = "listening_now_panel") {
                                        val visiblePopular = state.popularTracks.take(if (showAllPopular) 16 else 6)
                                        VasyanPanel(
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .padding(horizontal = 16.dp)
                                                .animateContentSize(
                                                    animationSpec = if (reducedMotion) snap() else VasyanMotion.appleDefaultSpring()
                                                ),
                                            shape = RoundedCornerShape(18.dp),
                                            containerColor = VasyanColors.FillSubtle,
                                            borderColor = Color.Transparent
                                        ) {
                                            Column(
                                                modifier = Modifier
                                                    .fillMaxWidth()
                                                    .padding(vertical = 6.dp)
                                            ) {
                                                visiblePopular.forEachIndexed { index, track ->
                                                    TrackRow(
                                                        track = track,
                                                        isLiked = likedIds.contains(track.id),
                                                        isPlayingCurrent = currentPlayingTrackId == track.id,
                                                        onClick = { viewModel.playPopularTrackAt(index) },
                                                        onToggleLike = { viewModel.toggleLike(track) }
                                                    )
                                                }
                                            }
                                        }
                                        Spacer(modifier = Modifier.height(22.dp))
                                    }
                                }

                                // 6. "Чаще всего слушаете" rail
                                if (state.mostPlayedTracks.isNotEmpty()) {
                                    item(key = "most_played_header") {
                                        HomeSectionHeader(title = "Чаще всего слушаете")
                                    }
                                    item(key = "most_played_row") {
                                        LazyRow(
                                            contentPadding = PaddingValues(horizontal = 16.dp),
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

        // Frosted-glass top bar with iOS 1.0.0 Wordmark & TopActionsCapsule
        Box(
            modifier = Modifier
                .align(Alignment.TopCenter)
                .fillMaxWidth()
                .hazeEffect(
                    state = headerHazeState,
                    style = HazeStyle(
                        backgroundColor = Color(0xFF14171F),
                        tint = HazeTint(Color(0xFF14171F).copy(alpha = 0.28f)),
                        blurRadius = 24.dp
                    )
                )
                .background(
                    Brush.verticalGradient(
                        0.0f to Color.White.copy(alpha = 0.04f),
                        0.96f to Color.Transparent,
                        1.0f to Color.White.copy(alpha = 0.05f)
                    )
                )
                .statusBarsPadding()
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(58.dp)
                    .padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                VasyanWordmark()

                VasyanTopActionsCapsule(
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
            .padding(horizontal = 16.dp, vertical = 8.dp)
    } else {
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 8.dp)
    }
    Row(
        modifier = rowModifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleLarge.copy(
                fontSize = 22.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = (-0.3).sp
            ),
            color = VasyanColors.TextPrimary
        )
        if (showChevron) {
            Icon(
                imageVector = Icons.Rounded.ChevronRight,
                contentDescription = null,
                tint = VasyanColors.TextSecondary,
                modifier = Modifier.size(20.dp)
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
    val cardShape = RoundedCornerShape(13.dp)
    val interactionSource = remember { MutableInteractionSource() }
    val openTrackMenu = LocalTrackMenuOpener.current
    val haptics = LocalHapticFeedback.current
    val reducedMotion = rememberReducedMotion()
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST

    Column(
        modifier = Modifier
            .width(144.dp)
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
        Box(modifier = Modifier.size(144.dp)) {
            VasyanCoverArt(
                url = track.cover?.url ?: track.cover?.fallbackUrl,
                contentDescription = track.title,
                size = 144.dp,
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
                fontSize = 13.5.sp,
                lineHeight = 17.sp,
                fontWeight = if (isPlayingCurrent) FontWeight.Bold else FontWeight.SemiBold
            ),
            color = if (isPlayingCurrent) VasyanColors.MintAccent else VasyanColors.TextPrimary,
            maxLines = 2,
            softWrap = true
        )
        Spacer(modifier = Modifier.height(1.dp))
        Text(
            text = track.artistNames.ifBlank { "Неизвестный артист" },
            style = MaterialTheme.typography.bodySmall.copy(
                fontSize = 12.sp,
                lineHeight = 15.sp
            ),
            color = VasyanColors.TextSecondary,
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
    val cardShape = RoundedCornerShape(14.dp)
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
            .width(164.dp)
            .pressScale(cardInteraction, targetScale = 0.97f)
            .clip(cardShape)
            .clickable(interactionSource = cardInteraction, indication = null, onClick = onClick)
            .padding(bottom = 4.dp)
    ) {
        Box(modifier = Modifier.size(164.dp)) {
            VasyanCoverArt(
                url = coverUrl,
                contentDescription = mix.title,
                size = 164.dp,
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
                        .padding(8.dp)
                        .size(36.dp)
                        .pressScale(playInteraction, targetScale = 0.90f)
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Icon(
                            imageVector = Icons.Rounded.PlayArrow,
                            contentDescription = "Слушать ${mix.title}",
                            tint = VasyanColors.AmbientBase,
                            modifier = Modifier.size(21.dp)
                        )
                    }
                }
            }
        }

        Spacer(modifier = Modifier.height(8.dp))

        Text(
            text = mix.title,
            style = MaterialTheme.typography.labelLarge.copy(
                fontSize = 14.sp,
                lineHeight = 17.5.sp,
                fontWeight = FontWeight.Bold
            ),
            color = VasyanColors.TextPrimary,
            maxLines = 2,
            softWrap = true
        )
        if (subtitle.isNotBlank()) {
            Spacer(modifier = Modifier.height(2.dp))
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodySmall.copy(
                    fontSize = 12.sp,
                    lineHeight = 15.sp
                ),
                color = VasyanColors.TextSecondary,
                maxLines = 2,
                softWrap = true
            )
        }
    }
}

@Composable
private fun MyWaveCard(
    selectedVibe: WaveVibe,
    isActive: Boolean,
    isPlaying: Boolean,
    isLoading: Boolean,
    onPlayToggle: () -> Unit,
    onSelectVibe: (WaveVibe) -> Unit,
    modifier: Modifier = Modifier
) {
    val reducedMotion = rememberReducedMotion()
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    val playInteraction = remember { MutableInteractionSource() }
    val moodListState = rememberLazyListState()
    val selectedIndex = WaveVibe.entries.indexOf(selectedVibe).coerceAtLeast(0)

    LaunchedEffect(selectedIndex) {
        if (reducedMotion) {
            moodListState.scrollToItem(selectedIndex)
        } else {
            moodListState.animateScrollToItem(selectedIndex)
        }
    }

    VasyanPanel(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(26.dp),
        containerColor = VasyanColors.HeroGlass,
        borderColor = Color.Transparent
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .background(
                    Brush.linearGradient(
                        colors = listOf(
                            Color.White.copy(alpha = if (isActive) 0.12f else 0.06f),
                            Color.Transparent
                        )
                    )
                )
                .padding(top = 18.dp, bottom = 14.dp)
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 18.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier.weight(1f)
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.GraphicEq,
                            contentDescription = null,
                            tint = if (isActive) VasyanColors.MintAccent else VasyanColors.TextPrimary,
                            modifier = Modifier.size(22.dp)
                        )
                        Text(
                            text = "Моя волна",
                            style = MaterialTheme.typography.titleLarge.copy(
                                fontSize = 22.sp,
                                fontWeight = FontWeight.Bold,
                                letterSpacing = (-0.5).sp
                            ),
                            color = VasyanColors.TextPrimary
                        )
                    }

                    Spacer(modifier = Modifier.width(10.dp))

                    Surface(
                        onClick = onPlayToggle,
                        enabled = !isLoading,
                        interactionSource = playInteraction,
                        shape = CircleShape,
                        color = VasyanColors.BtnPrimaryBg,
                        modifier = Modifier
                            .height(42.dp)
                            .pressScale(playInteraction, targetScale = 0.95f)
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 16.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            if (isLoading) {
                                CircularProgressIndicator(
                                    modifier = Modifier.size(16.dp),
                                    strokeWidth = 2.dp,
                                    color = VasyanColors.BtnPrimaryText
                                )
                            } else {
                                Icon(
                                    imageVector = if (isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                                    contentDescription = null,
                                    tint = VasyanColors.BtnPrimaryText,
                                    modifier = Modifier.size(18.dp)
                                )
                            }
                            Text(
                                text = if (isPlaying) "Пауза" else "Слушать",
                                style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.Bold),
                                color = VasyanColors.BtnPrimaryText
                            )
                        }
                    }
                }

                Text(
                    text = if (isActive) {
                        "Настроение: ${selectedVibe.label}"
                    } else {
                        "Бесконечный поток музыки под твой вкус"
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    color = VasyanColors.TextSecondary,
                    softWrap = true,
                    modifier = Modifier.padding(horizontal = 18.dp)
                )

                LazyRow(
                    state = moodListState,
                    contentPadding = PaddingValues(horizontal = 18.dp),
                    horizontalArrangement = Arrangement.spacedBy(7.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    itemsIndexed(
                        items = WaveVibe.entries,
                        key = { _, v -> v.id }
                    ) { _, vibe ->
                        val isSelected = selectedVibe == vibe
                        val chipInteraction = remember(vibe) { MutableInteractionSource() }
                        val chipBg by animateColorAsState(
                            targetValue = if (isSelected) Color.White.copy(alpha = 0.20f) else Color.White.copy(alpha = 0.065f),
                            animationSpec = VasyanMotion.easeOutTween(fastDuration),
                            label = "waveVibeChipBg"
                        )
                        val chipText by animateColorAsState(
                            targetValue = if (isSelected) Color.White else VasyanColors.TextSecondary,
                            animationSpec = VasyanMotion.easeOutTween(fastDuration),
                            label = "waveVibeChipText"
                        )
                        Surface(
                            onClick = { onSelectVibe(vibe) },
                            interactionSource = chipInteraction,
                            shape = CircleShape,
                            color = chipBg,
                            modifier = Modifier
                                .heightIn(min = 38.dp)
                                .pressScale(chipInteraction, targetScale = 0.95f)
                        ) {
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp)
                            ) {
                                Text(
                                    text = vibe.label,
                                    style = MaterialTheme.typography.labelLarge.copy(
                                        fontSize = 13.5.sp,
                                        fontWeight = if (isSelected) FontWeight.Bold else FontWeight.SemiBold
                                    ),
                                    color = chipText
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
