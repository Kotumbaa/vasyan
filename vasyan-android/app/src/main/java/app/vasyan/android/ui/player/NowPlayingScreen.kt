package app.vasyan.android.ui.player

import android.os.Build
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.util.VelocityTracker
import app.vasyan.android.ui.components.CoverAmbientResult
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion
import kotlinx.coroutines.launch
import kotlin.math.abs
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.Lyrics
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material.icons.rounded.VolumeUp
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.vasyan.android.VasyanApplication
import app.vasyan.android.R
import app.vasyan.android.core.lyrics.LyricLine
import app.vasyan.android.core.lyrics.SyncedLyrics
import app.vasyan.android.core.model.Cover
import app.vasyan.android.core.model.Track
import app.vasyan.android.core.model.TrackArtist
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.Repeat
import androidx.compose.material.icons.rounded.RepeatOne
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import app.vasyan.android.playback.PlaybackUiState
import app.vasyan.android.playback.RemotePlaybackState
import app.vasyan.android.playback.RepeatMode
import app.vasyan.android.ui.components.DownloadButton
import app.vasyan.android.ui.components.VasyanCoverArt
import app.vasyan.android.ui.components.formatDurationMs
import app.vasyan.android.ui.components.rememberCoverAmbient
import app.vasyan.android.ui.theme.VasyanColors

private val BackdropBase = VasyanColors.BgCanvas

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NowPlayingScreen(
    playbackState: PlaybackUiState,
    isLiked: Boolean,
    onCollapse: () -> Unit,
    onToggleLike: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onNext: () -> Unit,
    onPrevious: () -> Unit,
    onToggleShuffle: () -> Unit,
    onSeekTo: (Long) -> Unit,
    onOpenArtist: (String) -> Unit = {},
    onOpenAlbum: (String) -> Unit = {},
    onCycleRepeat: () -> Unit = {},
    onPlayQueueIndex: (Int) -> Unit = {},
    onOpenTrackMenu: (Track) -> Unit = {},
    onDragDelta: ((Float) -> Unit)? = null,
    onDragRelease: ((Float) -> Unit)? = null,
) {
    val app = LocalContext.current.applicationContext as? VasyanApplication
    val lanConnectManager = app?.container?.lanConnectManager
    val remoteState: RemotePlaybackState? = if (lanConnectManager != null) {
        lanConnectManager.remoteState.collectAsStateWithLifecycle().value
    } else {
        null
    }
    val lanConnected: Boolean = if (lanConnectManager != null) {
        lanConnectManager.isConnected.collectAsStateWithLifecycle().value
    } else {
        false
    }

    val isLocalSlave = if (lanConnectManager != null) {
        lanConnectManager.isLocalSlave.collectAsStateWithLifecycle().value
    } else {
        false
    }

    val isRemoteMode = remoteState?.track != null && !isLocalSlave &&
        (remoteState.isSlave || playbackState.currentTrack == null || (!playbackState.isPlaying && !playbackState.isBuffering && remoteState.isPlaying))

    val track: Track? = if (isRemoteMode) {
        remoteState?.track?.let { rt ->
            Track(
                id = rt.id,
                title = rt.title,
                artists = if (rt.artist.isBlank()) emptyList() else listOf(TrackArtist(id = "", name = rt.artist)),
                durationMs = rt.durationMs,
                cover = rt.coverUrl?.takeIf { it.isNotBlank() }?.let { Cover(url = it, width = 0, height = 0) }
            )
        }
    } else {
        playbackState.currentTrack
    }

    val effectiveIsPlaying = if (isRemoteMode) (remoteState?.isPlaying == true) else playbackState.isPlaying
    val effectiveIsBuffering = if (isRemoteMode) false else playbackState.isBuffering
    val effectiveLyrics = if (isRemoteMode) null else playbackState.lyrics
    val effectiveIsLyricsLoading = if (isRemoteMode) false else playbackState.isLyricsLoading
    val rawDurationMs = if (isRemoteMode) {
        (remoteState?.durationMs ?: 0L).coerceAtLeast(track?.durationMs ?: 0L)
    } else {
        playbackState.durationMs
    }
    var showLyrics by remember { mutableStateOf(false) }
    var showQueueSheet by remember { mutableStateOf(false) }
    var scrubbingPositionMs by remember { mutableStateOf<Long?>(null) }

    val durationMs = rawDurationMs.coerceAtLeast(1L)
    val basePositionMs = if (isRemoteMode) (remoteState?.positionMs ?: 0L) else playbackState.positionMs
    val displayedPositionMs = scrubbingPositionMs ?: basePositionMs

    val effectiveTogglePlayPause: () -> Unit = if (isRemoteMode) {
        { lanConnectManager?.sendCommand("toggle") }
    } else {
        onTogglePlayPause
    }
    val effectiveNext: () -> Unit = if (isRemoteMode) {
        { lanConnectManager?.sendCommand("next") }
    } else {
        onNext
    }
    val effectivePrevious: () -> Unit = if (isRemoteMode) {
        { lanConnectManager?.sendCommand("prev") }
    } else {
        onPrevious
    }
    val effectiveSeekTo: (Long) -> Unit = if (isRemoteMode) {
        { ms -> lanConnectManager?.sendCommand("seek", positionMs = ms) }
    } else {
        onSeekTo
    }

    val coverUrl = track?.cover?.url ?: track?.cover?.fallbackUrl
    val coverAmbient = rememberCoverAmbient(coverUrl)
    var retainedAmbient by remember { mutableStateOf<CoverAmbientResult?>(null) }
    if (coverAmbient != null) {
        retainedAmbient = coverAmbient
    } else if (coverUrl.isNullOrBlank()) {
        retainedAmbient = null
    }
    val effectiveAmbient = coverAmbient ?: retainedAmbient
    val targetTopColor = effectiveAmbient?.backdropColor ?: VasyanColors.AmbientBlue
    val targetMidColor = effectiveAmbient?.backdropColor?.copy(alpha = 0.72f) ?: VasyanColors.AmbientBlue.copy(alpha = 0.72f)
    val reducedMotion = rememberReducedMotion()
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    val normalDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_NORMAL
    val lyricsDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_LYRICS
    val ambientDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_AMBIENT
    val topColor by animateColorAsState(
        targetValue = targetTopColor,
        animationSpec = VasyanMotion.easeOutTween(ambientDuration),
        label = "nowPlayingTopColor"
    )
    val midColor by animateColorAsState(
        targetValue = targetMidColor,
        animationSpec = VasyanMotion.easeOutTween(ambientDuration),
        label = "nowPlayingMidColor"
    )

    val haptics = LocalHapticFeedback.current
    val dismissThresholdPx = with(LocalDensity.current) { 110.dp.toPx() }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(BackdropBase)
            .sheetDismissDrag(
                enabled = !showLyrics,
                dismissThresholdPx = dismissThresholdPx,
                haptics = haptics,
                onCollapse = onCollapse,
                onDragDelta = onDragDelta,
                onDragRelease = onDragRelease
            )
    ) {
        // Blurred cover-art ambient layer behind the gradient (matching desktop FullscreenPlayer)
        val blurredBitmap = effectiveAmbient?.blurredBitmap
        Crossfade(
            targetState = blurredBitmap,
            animationSpec = VasyanMotion.easeOutTween(ambientDuration),
            label = "nowPlayingCoverBlur"
        ) { bitmap ->
            if (bitmap != null) {
                Image(
                    bitmap = bitmap,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    filterQuality = FilterQuality.High,
                    modifier = Modifier
                        .fillMaxSize()
                        .alpha(0.38f)
                )
            }
        }

        // Full-screen ambient gradient matching desktop Kawarp / PageCoverBackdrop depth
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to topColor.copy(alpha = 0.86f),
                        0.40f to midColor.copy(alpha = 0.70f),
                        0.76f to BackdropBase.copy(alpha = 0.82f),
                        1.0f to BackdropBase.copy(alpha = 0.94f)
                    )
                )
        )

        // Full-screen subtle radial aura
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.radialGradient(
                        colors = listOf(
                            topColor.copy(alpha = 0.32f),
                            midColor.copy(alpha = 0.14f),
                            Color.Transparent
                        ),
                        radius = 1400f
                    )
                )
        )

        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .padding(horizontal = 24.dp, vertical = 12.dp)
        ) {
            // Spotify-style top bar: Chevron down | Centered source/album | Download
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .sheetDismissDrag(
                        enabled = true,
                        dismissThresholdPx = dismissThresholdPx,
                        haptics = haptics,
                        onCollapse = onCollapse,
                        onDragDelta = onDragDelta,
                        onDragRelease = onDragRelease
                    ),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                val collapseInteraction = remember { MutableInteractionSource() }
                IconButton(
                    onClick = onCollapse,
                    interactionSource = collapseInteraction,
                    modifier = Modifier
                        .size(40.dp)
                        .pressScale(collapseInteraction)
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_mgc_down_line),
                        contentDescription = stringResource(R.string.cd_back),
                        tint = Color.White,
                        modifier = Modifier.size(24.dp)
                    )
                }

                Column(
                    modifier = Modifier.weight(1f).padding(horizontal = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Text(
                        text = when {
                            isRemoteMode -> stringResource(R.string.now_playing_remote_header)
                            playbackState.isWaveActive -> "МОЯ ВОЛНА"
                            else -> stringResource(R.string.now_playing_header)
                        },
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontSize = 10.sp,
                            letterSpacing = 0.8.sp,
                            fontWeight = FontWeight.Medium
                        ),
                        color = Color.White.copy(alpha = 0.65f),
                        maxLines = 1
                    )
                    Text(
                        text = when {
                            isRemoteMode -> remoteState?.deviceName ?: "ПК"
                            playbackState.isWaveActive ->
                                playbackState.waveSeedLabel.ifBlank { "Персональный поток" }
                            else -> track?.album?.title?.takeIf { it.isNotBlank() } ?: "vasyan"
                        },
                        style = MaterialTheme.typography.bodySmall.copy(
                            fontSize = 12.5.sp,
                            fontWeight = FontWeight.Bold
                        ),
                        color = Color.White,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }

                if (track != null) {
                    DownloadButton(
                        track = track,
                        iconSize = 22.dp,
                        buttonSize = 40.dp
                    )
                } else {
                    Spacer(modifier = Modifier.size(40.dp))
                }
            }

            // Compact LAN Connect indicator / handoff pill when a desktop peer is active
            val showLanPill = lanConnectManager != null && (lanConnected || remoteState != null)
            AnimatedVisibility(
                visible = showLanPill,
                enter = expandVertically(VasyanMotion.easeOutTween(fastDuration)) +
                    fadeIn(VasyanMotion.easeOutTween(fastDuration)),
                exit = shrinkVertically(VasyanMotion.easeOutTween(fastDuration)) +
                    fadeOut(VasyanMotion.easeOutTween(fastDuration))
            ) {
                Column(modifier = Modifier.fillMaxWidth()) {
                    Spacer(modifier = Modifier.height(10.dp))
                    Box(
                        modifier = Modifier.fillMaxWidth(),
                        contentAlignment = Alignment.Center
                    ) {
                        LanConnectPill(
                            deviceName = remoteState?.deviceName ?: "ПК",
                            actionLabel = if (isRemoteMode) "На телефон" else if (track != null) "На ПК" else null,
                            onAction = {
                                if (isRemoteMode) {
                                    lanConnectManager?.handoffToPhone()
                                } else {
                                    lanConnectManager?.handoffToRemote()
                                }
                            }
                        )
                    }
                }
            }

            Spacer(modifier = Modifier.height(16.dp))

            // Main center area: Artwork or Borderless Lyrics with vertical fade mask
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f),
                contentAlignment = Alignment.Center
            ) {
                AnimatedContent(
                    targetState = showLyrics,
                    transitionSpec = {
                        if (reducedMotion) {
                            fadeIn(tween(0)) togetherWith fadeOut(tween(0))
                        } else {
                            (fadeIn(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL)) +
                                scaleIn(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL), initialScale = 0.96f)) togetherWith
                                (fadeOut(VasyanMotion.easeOutTween(160)) +
                                    scaleOut(VasyanMotion.easeOutTween(160), targetScale = 0.98f))
                        }
                    },
                    label = "now_playing_center"
                ) { lyricsVisible ->
                    if (lyricsVisible) {
                        NowPlayingLyricsView(
                            lyrics = effectiveLyrics,
                            trackId = track?.id,
                            positionMs = displayedPositionMs,
                            isLoading = effectiveIsLyricsLoading,
                            onSeekTo = effectiveSeekTo,
                            modifier = Modifier.fillMaxSize()
                        )
                    } else {
                        Column(
                            modifier = Modifier.fillMaxSize(),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center
                        ) {
                            val coverShape = RoundedCornerShape(12.dp)
                            val coverScale by animateFloatAsState(
                                targetValue = if (effectiveIsPlaying || reducedMotion) 1f else 0.93f,
                                animationSpec = if (reducedMotion) tween(0) else VasyanMotion.appleDefaultSpring(),
                                label = "coverPlayPauseScale"
                            )
                            val coverShadow by animateDpAsState(
                                targetValue = if (effectiveIsPlaying) 28.dp else 14.dp,
                                animationSpec = if (reducedMotion) tween(0) else VasyanMotion.appleDefaultSpring(),
                                label = "coverPlayPauseShadow"
                            )
                            val coverSwipeX = remember { Animatable(0f) }
                            val swipeScope = rememberCoroutineScope()
                            val density = LocalDensity.current
                            val swipeThresholdPx = with(density) { 64.dp.toPx() }
                            val rubberbandDimPx = with(density) { 180.dp.toPx() }
                            val currentEffectiveNext by rememberUpdatedState(effectiveNext)
                            val currentEffectivePrev by rememberUpdatedState(effectivePrevious)

                            VasyanCoverArt(
                                url = track?.cover?.url ?: track?.cover?.fallbackUrl,
                                contentDescription = track?.title,
                                size = 320.dp,
                                shape = coverShape,
                                modifier = Modifier
                                    .weight(1f, fill = false)
                                    .aspectRatio(1f)
                                    .graphicsLayer {
                                        val offset = coverSwipeX.value
                                        scaleX = coverScale
                                        scaleY = coverScale
                                        translationX = offset
                                        alpha = (1f - (abs(offset) / (swipeThresholdPx * 3.2f))).coerceIn(0.72f, 1f)
                                    }
                                    .pointerInput(Unit) {
                                        var rawDrag = 0f
                                        val velocityTracker = VelocityTracker()
                                        detectHorizontalDragGestures(
                                            onDragStart = {
                                                rawDrag = 0f
                                                velocityTracker.resetTracking()
                                            },
                                            onHorizontalDrag = { change, dragAmount ->
                                                change.consume()
                                                velocityTracker.addPosition(change.uptimeMillis, change.position)
                                                rawDrag += dragAmount
                                                val rubberbanded = VasyanMotion.rubberband(rawDrag, rubberbandDimPx, 0.55f)
                                                swipeScope.launch { coverSwipeX.snapTo(rubberbanded) }
                                            },
                                            onDragEnd = {
                                                val vx = velocityTracker.calculateVelocity().x
                                                val projected = rawDrag + VasyanMotion.projectMomentum(vx, decelerationRate = 0.985f)
                                                if (projected <= -swipeThresholdPx) {
                                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                    currentEffectiveNext()
                                                } else if (projected >= swipeThresholdPx) {
                                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                    currentEffectivePrev()
                                                }
                                                swipeScope.launch {
                                                    if (reducedMotion) {
                                                        coverSwipeX.snapTo(0f)
                                                    } else {
                                                        coverSwipeX.animateTo(
                                                            targetValue = 0f,
                                                            animationSpec = VasyanMotion.appleMomentumSpring(),
                                                            initialVelocity = vx * 0.45f
                                                        )
                                                    }
                                                }
                                            },
                                            onDragCancel = {
                                                swipeScope.launch {
                                                    if (reducedMotion) {
                                                        coverSwipeX.snapTo(0f)
                                                    } else {
                                                        coverSwipeX.animateTo(0f, VasyanMotion.appleDefaultSpring())
                                                    }
                                                }
                                            }
                                        )
                                    }
                                    .shadow(
                                        elevation = coverShadow,
                                        shape = coverShape,
                                        clip = false,
                                        ambientColor = Color.Black.copy(alpha = 0.55f),
                                        spotColor = Color.Black.copy(alpha = 0.65f)
                                    )
                            )

                            // Stable 86.dp slot (14.dp spacer + 72.dp container) prevents cover art from
                            // jumping vertically when async lyrics arrive or clear on track switch
                            Spacer(modifier = Modifier.height(14.dp))
                            val syncedLyrics = effectiveLyrics
                            val hasSyncedPreview = syncedLyrics != null &&
                                syncedLyrics.isSynced &&
                                syncedLyrics.lines.isNotEmpty()
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(72.dp)
                            ) {
                                androidx.compose.animation.AnimatedVisibility(
                                    visible = hasSyncedPreview,
                                    enter = fadeIn(VasyanMotion.easeOutTween(normalDuration)),
                                    exit = fadeOut(VasyanMotion.easeOutTween(fastDuration))
                                ) {
                                    val previewLyrics = syncedLyrics
                                    if (previewLyrics != null && previewLyrics.isSynced && previewLyrics.lines.isNotEmpty()) {
                                        val activeIndex = previewLyrics.findActiveLineIndex(displayedPositionMs)
                                        val previewListState = remember(track?.id) { LazyListState() }

                                        LaunchedEffect(track?.id, activeIndex, reducedMotion) {
                                            if (activeIndex >= 0 && activeIndex < previewLyrics.lines.size) {
                                                if (reducedMotion) {
                                                    previewListState.scrollToItem(activeIndex)
                                                } else {
                                                    previewListState.animateScrollToItem(activeIndex)
                                                }
                                            }
                                        }

                                        LazyColumn(
                                            state = previewListState,
                                            userScrollEnabled = false,
                                            modifier = Modifier
                                                .fillMaxSize()
                                                .clip(RoundedCornerShape(8.dp))
                                                .clickable {
                                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                    showLyrics = true
                                                }
                                                .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                                                .drawWithContent {
                                                    drawContent()
                                                    drawRect(
                                                        brush = Brush.verticalGradient(
                                                            0.0f to Color.Transparent,
                                                            0.10f to Color.Black,
                                                            0.72f to Color.Black,
                                                            1.0f to Color.Transparent
                                                        ),
                                                        blendMode = BlendMode.DstIn
                                                    )
                                                },
                                            contentPadding = PaddingValues(top = 4.dp, bottom = 24.dp),
                                            verticalArrangement = Arrangement.spacedBy(8.dp)
                                        ) {
                                            itemsIndexed(
                                                items = previewLyrics.lines,
                                                key = { index, line -> "preview_${index}_${line.startMs}" }
                                            ) { index, line ->
                                                val isActive = index == activeIndex
                                                val lineColor by animateColorAsState(
                                                    targetValue = if (isActive) Color.White else Color.White.copy(alpha = 0.28f),
                                                    animationSpec = VasyanMotion.easeOutTween(lyricsDuration),
                                                    label = "previewLyricColor"
                                                )
                                                val lineText = if (line.isInstrumental && line.text.isBlank()) {
                                                    "• • •"
                                                } else {
                                                    line.text
                                                }
                                                Text(
                                                    text = lineText,
                                                    style = MaterialTheme.typography.titleMedium.copy(
                                                        fontSize = 16.sp,
                                                        lineHeight = 22.sp,
                                                        fontWeight = FontWeight.SemiBold
                                                    ),
                                                    color = lineColor,
                                                    textAlign = TextAlign.Start,
                                                    softWrap = true,
                                                    modifier = Modifier.fillMaxWidth()
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Spacer(modifier = Modifier.height(20.dp))

            // Track metadata + monochrome white heart button
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .animateContentSize(
                        animationSpec = if (reducedMotion) tween(0) else VasyanMotion.appleDefaultSpring()
                    ),
                verticalAlignment = Alignment.CenterVertically
            ) {
                AnimatedContent(
                    targetState = Triple(track?.id, track?.title, track?.artistNames),
                    transitionSpec = {
                        (fadeIn(VasyanMotion.easeOutTween(normalDuration)) +
                            slideInVertically(VasyanMotion.easeOutTween(normalDuration)) { it / 5 }) togetherWith
                            (fadeOut(VasyanMotion.easeOutTween(fastDuration)) +
                                slideOutVertically(VasyanMotion.easeOutTween(fastDuration)) { -it / 5 }) using
                            SizeTransform(clip = false)
                    },
                    modifier = Modifier.weight(1f),
                    label = "nowPlayingMetadata"
                ) { (_, displayTitle, displayArtistNames) ->
                    Column(modifier = Modifier.fillMaxWidth()) {
                        val albumId = track?.album?.id?.takeIf { it.isNotBlank() }
                        Text(
                            text = displayTitle ?: "Ничего не играет",
                            style = MaterialTheme.typography.titleLarge.copy(
                                fontSize = 21.sp,
                                lineHeight = 26.sp,
                                fontWeight = FontWeight.Bold
                            ),
                            color = Color.White,
                            maxLines = 1,
                            softWrap = false,
                            overflow = if (reducedMotion) TextOverflow.Ellipsis else TextOverflow.Clip,
                            modifier = (if (albumId != null) {
                                Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(6.dp))
                                    .clickable {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        onOpenAlbum(albumId)
                                    }
                                    .padding(vertical = 2.dp)
                            } else {
                                Modifier.fillMaxWidth()
                            }).playerMarquee(reducedMotion = reducedMotion, velocity = 38.dp, spacing = 40.dp)
                        )
                        Spacer(modifier = Modifier.height(2.dp))
                        val primaryArtist = track?.artists?.firstOrNull()
                        val artistDisplayText = displayArtistNames?.ifBlank { "Неизвестный артист" } ?: ""
                        val artistTargetId = when {
                            primaryArtist != null && primaryArtist.id.isNotBlank() && primaryArtist.id != "unknown" ->
                                primaryArtist.id
                            primaryArtist != null && primaryArtist.name.isNotBlank() ->
                                "name:${primaryArtist.name}"
                            artistDisplayText.isNotBlank() && artistDisplayText != "Неизвестный артист" ->
                                "name:${artistDisplayText.split(",").first().trim()}"
                            else -> null
                        }
                        Text(
                            text = artistDisplayText,
                            style = MaterialTheme.typography.bodyMedium.copy(
                                fontSize = 15.sp,
                                lineHeight = 20.sp
                            ),
                            color = Color.White.copy(alpha = 0.72f),
                            maxLines = 1,
                            softWrap = false,
                            overflow = if (reducedMotion) TextOverflow.Ellipsis else TextOverflow.Clip,
                            modifier = (if (artistTargetId != null) {
                                Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(6.dp))
                                    .clickable {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        onOpenArtist(artistTargetId)
                                    }
                                    .padding(vertical = 2.dp)
                            } else {
                                Modifier.fillMaxWidth()
                            }).playerMarquee(reducedMotion = reducedMotion, velocity = 34.dp, spacing = 40.dp)
                        )
                    }
                }

                if (track != null) {
                    Spacer(modifier = Modifier.width(8.dp))
                    val heartScale = remember(track.id) { Animatable(1f) }
                    var previousLiked by remember(track.id) { mutableStateOf(isLiked) }
                    val heartTint by animateColorAsState(
                        targetValue = if (isLiked) VasyanColors.TextPrimary else Color.White.copy(alpha = 0.55f),
                        animationSpec = VasyanMotion.easeOutTween(fastDuration),
                        label = "nowPlayingHeartTint"
                    )
                    val likeInteraction = remember { MutableInteractionSource() }
                    LaunchedEffect(track.id, isLiked, reducedMotion) {
                        if (isLiked && !previousLiked && !reducedMotion) {
                            heartScale.animateTo(1.22f, tween(90, easing = VasyanMotion.EaseOut))
                            heartScale.animateTo(1f, VasyanMotion.bounceSpring())
                        } else if (!isLiked || reducedMotion) {
                            heartScale.snapTo(1f)
                        }
                        previousLiked = isLiked
                    }
                    IconButton(
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            onToggleLike()
                        },
                        interactionSource = likeInteraction,
                        modifier = Modifier
                            .size(40.dp)
                            .pressScale(likeInteraction, targetScale = 0.92f)
                    ) {
                        Icon(
                            painter = painterResource(
                                if (isLiked) R.drawable.ic_mgc_heart_fill else R.drawable.ic_mgc_heart_line
                            ),
                            contentDescription = stringResource(
                                if (isLiked) R.string.cd_unlike else R.string.cd_like
                            ),
                            tint = heartTint,
                            modifier = Modifier
                                .size(26.dp)
                                .graphicsLayer {
                                    scaleX = heartScale.value
                                    scaleY = heartScale.value
                                }
                        )
                    }
                }
            }

            AnimatedVisibility(
                visible = !playbackState.errorMessage.isNullOrBlank(),
                enter = expandVertically(VasyanMotion.easeOutTween(fastDuration)) +
                    fadeIn(VasyanMotion.easeOutTween(fastDuration)),
                exit = shrinkVertically(VasyanMotion.easeOutTween(fastDuration)) +
                    fadeOut(VasyanMotion.easeOutTween(fastDuration))
            ) {
                val rawErr = playbackState.errorMessage.orEmpty()
                val friendlyErr = when {
                    rawErr.contains("Unable to resolve host", ignoreCase = true) ||
                        rawErr.contains("No address", ignoreCase = true) ||
                        rawErr.contains("timed out", ignoreCase = true) ||
                        rawErr.contains("unreachable", ignoreCase = true) ->
                        "Нет сети — нажмите ▶ для повтора"
                    rawErr.contains("HTTP 5", ignoreCase = true) ->
                        "Сервер временно недоступен — нажмите ▶"
                    else -> "Ошибка воспроизведения — нажмите ▶"
                }
                Column {
                    Spacer(modifier = Modifier.height(8.dp))
                    Box(
                        modifier = Modifier
                            .clip(CircleShape)
                            .background(Color.White.copy(alpha = 0.10f))
                            .padding(horizontal = 12.dp, vertical = 5.dp)
                    ) {
                        Text(
                            text = friendlyErr,
                            style = MaterialTheme.typography.labelSmall,
                            color = Color.White.copy(alpha = 0.82f),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }
            }

            Spacer(modifier = Modifier.height(14.dp))

            // Minimalist 4.dp scrubber (no thumb bar, no end dot)
            val progressFraction = (displayedPositionMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f)
            MinimalScrubber(
                progress = progressFraction,
                durationMs = durationMs,
                onScrub = { scrubbingPositionMs = it },
                onScrubEnd = { finalMs ->
                    effectiveSeekTo(finalMs)
                    scrubbingPositionMs = null
                },
                onScrubCancel = { scrubbingPositionMs = null }
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(
                    text = formatDurationMs(displayedPositionMs),
                    style = MaterialTheme.typography.labelSmall.copy(
                        fontSize = 11.sp,
                        fontFeatureSettings = "tnum"
                    ),
                    color = Color.White.copy(alpha = 0.55f)
                )
                Text(
                    text = formatDurationMs(rawDurationMs),
                    style = MaterialTheme.typography.labelSmall.copy(
                        fontSize = 11.sp,
                        fontFeatureSettings = "tnum"
                    ),
                    color = Color.White.copy(alpha = 0.55f)
                )
            }

            Spacer(modifier = Modifier.height(14.dp))

            // Balanced 5-slot monochrome transport controls: Shuffle | Prev | Play 56dp | Next | Lyrics
            val shuffleInteraction = remember { MutableInteractionSource() }
            val prevInteraction = remember { MutableInteractionSource() }
            val nextInteraction = remember { MutableInteractionSource() }
            val lyricsInteraction = remember { MutableInteractionSource() }
            val shuffleDotAlpha by animateFloatAsState(
                targetValue = if (playbackState.shuffleEnabled) 1f else 0f,
                animationSpec = VasyanMotion.easeOutTween(fastDuration),
                label = "shuffleDotAlpha"
            )
            val lyricsDotAlpha by animateFloatAsState(
                targetValue = if (showLyrics) 1f else 0f,
                animationSpec = VasyanMotion.easeOutTween(fastDuration),
                label = "lyricsDotAlpha"
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        onToggleShuffle()
                    },
                    interactionSource = shuffleInteraction,
                    modifier = Modifier
                        .size(44.dp)
                        .pressScale(shuffleInteraction, targetScale = 0.92f)
                ) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        val shuffleTint by animateColorAsState(
                            targetValue = if (playbackState.shuffleEnabled) {
                                VasyanColors.TextPrimary
                            } else {
                                Color.White.copy(alpha = 0.50f)
                            },
                            animationSpec = VasyanMotion.easeOutTween(fastDuration),
                            label = "shuffleIconTint"
                        )
                        Icon(
                            painter = painterResource(R.drawable.ic_solar_shuffle),
                            contentDescription = stringResource(R.string.cd_shuffle),
                            tint = shuffleTint,
                            modifier = Modifier.size(21.dp)
                        )
                        Spacer(modifier = Modifier.height(3.dp))
                        Box(
                            modifier = Modifier
                                .size(4.dp)
                                .graphicsLayer {
                                    alpha = shuffleDotAlpha
                                    scaleX = shuffleDotAlpha
                                    scaleY = shuffleDotAlpha
                                }
                                .clip(CircleShape)
                                .background(VasyanColors.TextPrimary)
                        )
                    }
                }

                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        effectivePrevious()
                    },
                    interactionSource = prevInteraction,
                    modifier = Modifier
                        .size(46.dp)
                        .pressScale(prevInteraction, targetScale = 0.92f)
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_solar_skip_prev),
                        contentDescription = stringResource(R.string.cd_previous),
                        tint = VasyanColors.TextPrimary,
                        modifier = Modifier.size(28.dp)
                    )
                }

                val playInteraction = remember { MutableInteractionSource() }
                val playStateKey = when {
                    effectiveIsBuffering -> 0
                    effectiveIsPlaying -> 1
                    else -> 2
                }
                FilledIconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        effectiveTogglePlayPause()
                    },
                    interactionSource = playInteraction,
                    shape = CircleShape,
                    colors = IconButtonDefaults.filledIconButtonColors(
                        containerColor = Color.White,
                        contentColor = BackdropBase
                    ),
                    modifier = Modifier
                        .size(56.dp)
                        .pressScale(playInteraction, targetScale = 0.94f)
                ) {
                    AnimatedContent(
                        targetState = playStateKey,
                        transitionSpec = {
                            (fadeIn(VasyanMotion.easeOutTween(fastDuration)) +
                                scaleIn(VasyanMotion.easeOutTween(fastDuration), initialScale = 0.86f)) togetherWith
                                (fadeOut(VasyanMotion.easeOutTween(fastDuration)) +
                                    scaleOut(VasyanMotion.easeOutTween(fastDuration), targetScale = 0.86f))
                        },
                        label = "nowPlayingPlayPauseIcon"
                    ) { stateKey ->
                        when (stateKey) {
                            0 -> CircularProgressIndicator(
                                modifier = Modifier.size(24.dp),
                                strokeWidth = 2.5.dp,
                                color = BackdropBase
                            )
                            1 -> Icon(
                                painter = painterResource(R.drawable.ic_solar_pause),
                                contentDescription = stringResource(R.string.cd_pause),
                                modifier = Modifier.size(24.dp)
                            )
                            else -> Icon(
                                painter = painterResource(R.drawable.ic_solar_play),
                                contentDescription = stringResource(R.string.cd_play),
                                modifier = Modifier.size(24.dp)
                            )
                        }
                    }
                }

                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        effectiveNext()
                    },
                    interactionSource = nextInteraction,
                    modifier = Modifier
                        .size(46.dp)
                        .pressScale(nextInteraction, targetScale = 0.92f)
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_solar_skip_next),
                        contentDescription = stringResource(R.string.cd_next),
                        tint = VasyanColors.TextPrimary,
                        modifier = Modifier.size(28.dp)
                    )
                }

                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        showLyrics = !showLyrics
                    },
                    interactionSource = lyricsInteraction,
                    modifier = Modifier
                        .size(44.dp)
                        .pressScale(lyricsInteraction, targetScale = 0.92f)
                ) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        val lyricsTint by animateColorAsState(
                            targetValue = if (showLyrics) VasyanColors.TextPrimary else Color.White.copy(alpha = 0.50f),
                            animationSpec = VasyanMotion.easeOutTween(fastDuration),
                            label = "lyricsIconTint"
                        )
                        Icon(
                            imageVector = Icons.Rounded.Lyrics,
                            contentDescription = stringResource(R.string.cd_lyrics),
                            tint = lyricsTint,
                            modifier = Modifier.size(21.dp)
                        )
                        Spacer(modifier = Modifier.height(3.dp))
                        Box(
                            modifier = Modifier
                                .size(4.dp)
                                .graphicsLayer {
                                    alpha = lyricsDotAlpha
                                    scaleX = lyricsDotAlpha
                                    scaleY = lyricsDotAlpha
                                }
                                .clip(CircleShape)
                                .background(VasyanColors.TextPrimary)
                        )
                    }
                }
            }

            if (isRemoteMode && lanConnectManager != null && remoteState != null) {
                var scrubbingVolume by remember { mutableStateOf<Float?>(null) }
                var lastVolumeSentAt by remember { mutableLongStateOf(0L) }
                Spacer(modifier = Modifier.height(10.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Icon(
                        imageVector = Icons.Rounded.VolumeUp,
                        contentDescription = null,
                        tint = Color.White.copy(alpha = 0.60f),
                        modifier = Modifier.size(17.dp)
                    )
                    MinimalScrubber(
                        progress = scrubbingVolume ?: remoteState.volume.coerceIn(0f, 1f),
                        durationMs = 1000L,
                        onScrub = { v ->
                            val vol = (v / 1000f).coerceIn(0f, 1f)
                            scrubbingVolume = vol
                            val now = System.currentTimeMillis()
                            if (now - lastVolumeSentAt >= 60L) {
                                lastVolumeSentAt = now
                                lanConnectManager.setRemoteVolume(vol)
                            }
                        },
                        onScrubEnd = { v ->
                            val vol = (v / 1000f).coerceIn(0f, 1f)
                            lastVolumeSentAt = System.currentTimeMillis()
                            lanConnectManager.setRemoteVolume(vol)
                            scrubbingVolume = null
                        },
                        onScrubCancel = { scrubbingVolume = null },
                        modifier = Modifier.weight(1f)
                    )
                }
            }

            Spacer(modifier = Modifier.height(10.dp))

            // Secondary bottom actions: Repeat | Queue | Track Menu
            val repeatInteraction = remember { MutableInteractionSource() }
            val queueInteraction = remember { MutableInteractionSource() }
            val menuInteraction = remember { MutableInteractionSource() }
            val repeatDotAlpha by animateFloatAsState(
                targetValue = if (playbackState.repeatMode != RepeatMode.OFF) 1f else 0f,
                animationSpec = VasyanMotion.easeOutTween(fastDuration),
                label = "repeatDotAlpha"
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceEvenly,
                verticalAlignment = Alignment.CenterVertically
            ) {
                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        onCycleRepeat()
                    },
                    interactionSource = repeatInteraction,
                    modifier = Modifier
                        .size(42.dp)
                        .pressScale(repeatInteraction, targetScale = 0.92f)
                ) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        val repeatTint by animateColorAsState(
                            targetValue = if (playbackState.repeatMode != RepeatMode.OFF) {
                                VasyanColors.TextPrimary
                            } else {
                                Color.White.copy(alpha = 0.46f)
                            },
                            animationSpec = VasyanMotion.easeOutTween(fastDuration),
                            label = "repeatIconTint"
                        )
                        Icon(
                            imageVector = if (playbackState.repeatMode == RepeatMode.ONE) {
                                Icons.Rounded.RepeatOne
                            } else {
                                Icons.Rounded.Repeat
                            },
                            contentDescription = "Повтор",
                            tint = repeatTint,
                            modifier = Modifier.size(20.dp)
                        )
                        Spacer(modifier = Modifier.height(2.dp))
                        Box(
                            modifier = Modifier
                                .size(3.5.dp)
                                .graphicsLayer {
                                    alpha = repeatDotAlpha
                                    scaleX = repeatDotAlpha
                                    scaleY = repeatDotAlpha
                                }
                                .clip(CircleShape)
                                .background(VasyanColors.TextPrimary)
                        )
                    }
                }

                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        showQueueSheet = true
                    },
                    interactionSource = queueInteraction,
                    modifier = Modifier
                        .size(42.dp)
                        .pressScale(queueInteraction, targetScale = 0.92f)
                ) {
                    Icon(
                        imageVector = Icons.AutoMirrored.Rounded.QueueMusic,
                        contentDescription = "Очередь",
                        tint = Color.White.copy(alpha = 0.70f),
                        modifier = Modifier.size(22.dp)
                    )
                }

                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        track?.let(onOpenTrackMenu)
                    },
                    enabled = track != null,
                    interactionSource = menuInteraction,
                    modifier = Modifier
                        .size(42.dp)
                        .pressScale(menuInteraction, targetScale = 0.92f)
                ) {
                    Icon(
                        imageVector = Icons.Rounded.MoreHoriz,
                        contentDescription = "Действия",
                        tint = Color.White.copy(alpha = 0.70f),
                        modifier = Modifier.size(22.dp)
                    )
                }
            }

            Spacer(modifier = Modifier.height(6.dp))
        }

        if (showQueueSheet) {
            val queueSheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
            val queueScope = rememberCoroutineScope()
            val queueListState = rememberLazyListState()
            LaunchedEffect(Unit) {
                if (playbackState.currentIndex in playbackState.queue.indices) {
                    queueListState.scrollToItem((playbackState.currentIndex - 1).coerceAtLeast(0))
                }
            }
            ModalBottomSheet(
                onDismissRequest = { showQueueSheet = false },
                sheetState = queueSheetState,
                containerColor = VasyanColors.BgElevated,
                contentColor = Color.White,
                dragHandle = {
                    Box(
                        modifier = Modifier
                            .padding(top = 10.dp, bottom = 6.dp)
                            .size(width = 36.dp, height = 4.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(Color.White.copy(alpha = 0.22f))
                    )
                }
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .navigationBarsPadding()
                        .padding(bottom = 16.dp)
                ) {
                    Text(
                        text = "Очередь (${playbackState.queue.size})",
                        style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
                        color = VasyanColors.TextPrimary,
                        modifier = Modifier.padding(horizontal = 20.dp, vertical = 10.dp)
                    )
                    if (playbackState.queue.isEmpty()) {
                        Text(
                            text = "Очередь пуста",
                            style = MaterialTheme.typography.bodyMedium,
                            color = VasyanColors.TextTertiary,
                            modifier = Modifier.padding(horizontal = 20.dp, vertical = 16.dp)
                        )
                    } else {
                        LazyColumn(
                            state = queueListState,
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(380.dp)
                        ) {
                            itemsIndexed(
                                items = playbackState.queue,
                                key = { idx, qTrack -> "${idx}_${qTrack.id}" }
                            ) { idx, qTrack ->
                                val isCurrent = idx == playbackState.currentIndex
                                val rowInteraction = remember { MutableInteractionSource() }
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .pressScale(rowInteraction, targetScale = 0.98f)
                                        .background(if (isCurrent) Color.White.copy(alpha = 0.08f) else Color.Transparent)
                                        .clickable(
                                            interactionSource = rowInteraction,
                                            indication = null
                                        ) {
                                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                            onPlayQueueIndex(idx)
                                            if (reducedMotion) {
                                                showQueueSheet = false
                                            } else {
                                                queueScope.launch {
                                                    runCatching { queueSheetState.hide() }
                                                    showQueueSheet = false
                                                }
                                            }
                                        }
                                        .padding(horizontal = 20.dp, vertical = 10.dp),
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    VasyanCoverArt(
                                        url = qTrack.cover?.url ?: qTrack.cover?.fallbackUrl,
                                        contentDescription = qTrack.title,
                                        size = 42.dp,
                                        shape = RoundedCornerShape(8.dp)
                                    )
                                    Spacer(modifier = Modifier.width(12.dp))
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            text = qTrack.title,
                                            style = MaterialTheme.typography.bodyMedium.copy(
                                                fontWeight = if (isCurrent) FontWeight.SemiBold else FontWeight.Normal
                                            ),
                                            color = VasyanColors.TextPrimary,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis
                                        )
                                        Text(
                                            text = qTrack.artistNames.ifBlank { "Неизвестный артист" },
                                            style = MaterialTheme.typography.bodySmall,
                                            color = VasyanColors.TextSecondary,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

