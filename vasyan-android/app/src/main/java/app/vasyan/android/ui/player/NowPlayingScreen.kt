package app.vasyan.android.ui.player

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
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
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.ArrowDownward
import androidx.compose.material.icons.rounded.ArrowUpward
import androidx.compose.material.icons.rounded.Bedtime
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.Lyrics
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.Repeat
import androidx.compose.material.icons.rounded.RepeatOne
import androidx.compose.material.icons.rounded.Speaker
import androidx.compose.material.icons.rounded.Timer
import androidx.compose.material.icons.rounded.Usb
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.ContentScale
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
import androidx.compose.ui.window.Dialog
import com.wexpa.liquidglass.Glass
import com.wexpa.liquidglass.LiquidGlassTheme
import com.wexpa.liquidglass.glassEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.vasyan.android.R
import app.vasyan.android.VasyanApplication
import app.vasyan.android.core.model.Cover
import app.vasyan.android.core.model.Track
import app.vasyan.android.core.model.TrackArtist
import app.vasyan.android.core.model.WaveVibe
import app.vasyan.android.playback.PlaybackUiState
import app.vasyan.android.playback.RemotePlaybackState
import app.vasyan.android.playback.RepeatMode
import app.vasyan.android.playback.UsbUac2UiState
import app.vasyan.android.ui.components.CoverAmbientResult
import app.vasyan.android.ui.components.DownloadButton
import app.vasyan.android.ui.components.VasyanCoverArt
import app.vasyan.android.ui.components.VasyanGlassPillButton
import app.vasyan.android.ui.components.VasyanPanel
import app.vasyan.android.ui.components.formatDurationMs
import app.vasyan.android.ui.components.rememberCoverAmbient
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.VasyanShapes
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.abs
import kotlinx.coroutines.launch

private val BackdropBase = VasyanColors.BgCanvas
private val IOS_SPEED_OPTIONS = listOf(0.5f, 0.75f, 0.8f, 0.9f, 1.0f, 1.15f, 1.25f, 1.35f, 1.5f, 2.0f)
private val IOS_SLEEP_MINUTES = listOf(15, 30, 45, 60)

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
    onRemoveQueueIndex: (Int) -> Unit = {},
    onMoveQueueItem: (Int, Int) -> Unit = { _, _ -> },
    onSetPlaybackSpeed: (Float) -> Unit = {},
    onSetSleepTimerMinutes: (Int) -> Unit = {},
    onSetLyricOffsetMs: (Long) -> Unit = {},
    onReloadLyrics: () -> Unit = {},
    onSavePersonalLyrics: (String) -> Boolean = { false },
    onOpenTrackMenu: (Track) -> Unit = {},
    onDragDelta: ((Float) -> Unit)? = null,
    onDragRelease: ((Float) -> Unit)? = null,
) {
    val app = LocalContext.current.applicationContext as? VasyanApplication
    val lanConnectManager = app?.container?.lanConnectManager
    val usbUac2Controller = app?.container?.usbUac2Controller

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
    val uac2State: UsbUac2UiState = if (usbUac2Controller != null) {
        usbUac2Controller.state.collectAsStateWithLifecycle().value
    } else {
        UsbUac2UiState()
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
    var showSpeedSleepDialog by remember { mutableStateOf(false) }
    var showOutputDialog by remember { mutableStateOf(false) }
    var scrubbingPositionMs by remember { mutableStateOf<Long?>(null) }

    val durationMs = rawDurationMs.coerceAtLeast(1L)
    val basePositionMs = if (isRemoteMode) (remoteState?.positionMs ?: 0L) else playbackState.positionMs
    val displayedPositionMs = scrubbingPositionMs ?: basePositionMs
    val remainingMs = (rawDurationMs - displayedPositionMs).coerceAtLeast(0L)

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

    LiquidGlassTheme(
        dark = true,
        background = VasyanColors.AmbientBase,
        glass = Glass.Regular,
        renderScale = 0.65f
    ) {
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
        // iOS Ambient blurred cover backdrop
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
                        .alpha(0.46f)
                )
            }
        }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.00f to topColor.copy(alpha = 0.56f),
                        0.45f to midColor.copy(alpha = 0.44f),
                        0.82f to BackdropBase.copy(alpha = 0.78f),
                        1.00f to BackdropBase.copy(alpha = 0.90f)
                    )
                )
        )

        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .padding(horizontal = 26.dp, vertical = 12.dp)
        ) {
            // iOS drag indicator pill
            Box(
                modifier = Modifier
                    .align(Alignment.CenterHorizontally)
                    .padding(bottom = 6.dp)
                    .size(width = 36.dp, height = 4.dp)
                    .clip(CircleShape)
                    .background(Color.White.copy(alpha = 0.28f))
            )

            // iOS Heading: chevron.down | source + album | SongMenu (...)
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
                        .size(44.dp)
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
                            isRemoteMode -> remoteState?.deviceName ?: "Компьютер"
                            playbackState.isWaveActive -> "Моя волна · ${WaveVibe.fromId(playbackState.waveVibe).label}"
                            else -> "Сейчас играет"
                        },
                        style = MaterialTheme.typography.titleSmall.copy(
                            fontSize = 14.sp,
                            fontWeight = FontWeight.Bold
                        ),
                        color = Color.White,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    val albumTitle = track?.album?.title?.takeIf { it.isNotBlank() }
                    if (albumTitle != null) {
                        Text(
                            text = albumTitle,
                            style = MaterialTheme.typography.bodySmall.copy(fontSize = 12.sp),
                            color = Color.White.copy(alpha = 0.65f),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }

                val menuInteraction = remember { MutableInteractionSource() }
                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        track?.let(onOpenTrackMenu)
                    },
                    enabled = track != null,
                    interactionSource = menuInteraction,
                    modifier = Modifier
                        .size(44.dp)
                        .pressScale(menuInteraction)
                ) {
                    Icon(
                        imageVector = Icons.Rounded.MoreHoriz,
                        contentDescription = "Действия с треком",
                        tint = Color.White,
                        modifier = Modifier.size(22.dp)
                    )
                }
            }

            Spacer(modifier = Modifier.height(10.dp))

            // Main center area: Artwork (with iOS 0.9<->1.0 spring) OR InlineLyrics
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
                            (fadeIn(VasyanMotion.iosSpring(0.34f)) +
                                scaleIn(VasyanMotion.iosSpring(0.34f), initialScale = 0.96f)) togetherWith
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
                            lyricOffsetMs = playbackState.lyricOffsetMs,
                            isLoading = effectiveIsLyricsLoading,
                            onSeekTo = effectiveSeekTo,
                            onSetOffsetMs = onSetLyricOffsetMs,
                            onReloadLyrics = onReloadLyrics,
                            onSavePersonalLyrics = onSavePersonalLyrics,
                            modifier = Modifier.fillMaxSize()
                        )
                    } else {
                        Column(
                            modifier = Modifier.fillMaxSize(),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center
                        ) {
                            val coverShape = RoundedCornerShape(22.dp)
                            val coverScale by animateFloatAsState(
                                targetValue = if (reducedMotion || effectiveIsPlaying || effectiveIsBuffering) 1.0f else 0.90f,
                                animationSpec = if (reducedMotion) snap() else VasyanMotion.iosSpring(durationSec = 0.48f),
                                label = "coverPlayPauseScale"
                            )
                            val coverShadow by animateDpAsState(
                                targetValue = if (effectiveIsPlaying || effectiveIsBuffering) 22.dp else 12.dp,
                                animationSpec = if (reducedMotion) snap() else VasyanMotion.iosSpring(durationSec = 0.48f),
                                label = "coverPlayPauseShadow"
                            )
                            val coverSwipeX = remember { Animatable(0f) }
                            val swipeScope = rememberCoroutineScope()
                            val density = LocalDensity.current
                            val swipeThresholdPx = with(density) { 54.dp.toPx() }
                            val rubberbandDimPx = with(density) { 180.dp.toPx() }
                            val currentEffectiveNext by rememberUpdatedState(effectiveNext)
                            val currentEffectivePrev by rememberUpdatedState(effectivePrevious)

                            VasyanCoverArt(
                                url = coverUrl,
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
                                        ambientColor = Color.Black.copy(alpha = 0.42f),
                                        spotColor = Color.Black.copy(alpha = 0.48f)
                                    )
                            )

                            // Stable 86.dp slot (14.dp spacer + 72.dp glass LyricPreview card) prevents cover art jumps
                            Spacer(modifier = Modifier.height(14.dp))
                            val syncedLyrics = effectiveLyrics
                            val hasSyncedPreview = syncedLyrics != null &&
                                syncedLyrics.isSynced &&
                                syncedLyrics.lines.isNotEmpty()
                            val effectiveLyricTimeMs = (displayedPositionMs + IOS_LYRIC_DISPLAY_LEAD_MS - playbackState.lyricOffsetMs)
                                .coerceAtLeast(0L)
                            val previewIndex = if (hasSyncedPreview) {
                                syncedLyrics!!.findActiveLineIndex(effectiveLyricTimeMs)
                            } else {
                                -1
                            }
                            val previewInteraction = remember { MutableInteractionSource() }
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(72.dp)
                                    .pressScale(previewInteraction, targetScale = 0.97f)
                                    .glassEffect(Glass.Regular.interactive(), RoundedCornerShape(18.dp))
                                    .clickable(
                                        interactionSource = previewInteraction,
                                        indication = null
                                    ) {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        showLyrics = true
                                    },
                                contentAlignment = Alignment.Center
                            ) {
                                AnimatedContent(
                                    targetState = if (hasSyncedPreview && previewIndex >= 0) previewIndex else -1,
                                    transitionSpec = {
                                        fadeIn(VasyanMotion.easeOutTween(if (reducedMotion) 0 else 220)) togetherWith
                                            fadeOut(VasyanMotion.easeOutTween(if (reducedMotion) 0 else 180))
                                    },
                                    contentAlignment = Alignment.Center,
                                    label = "iosLyricPreview"
                                ) { idx ->
                                    if (hasSyncedPreview && idx in syncedLyrics!!.lines.indices) {
                                        Column(
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .padding(horizontal = 16.dp, vertical = 10.dp),
                                            horizontalAlignment = Alignment.CenterHorizontally,
                                            verticalArrangement = Arrangement.Center
                                        ) {
                                            Text(
                                                text = syncedLyrics.lines[idx].text.ifBlank { "• • •" },
                                                style = MaterialTheme.typography.labelLarge.copy(
                                                    fontSize = 14.5.sp,
                                                    lineHeight = 19.sp,
                                                    fontWeight = FontWeight.Bold
                                                ),
                                                color = Color.White,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                                textAlign = TextAlign.Center
                                            )
                                            if (idx + 1 in syncedLyrics.lines.indices) {
                                                Spacer(modifier = Modifier.height(3.dp))
                                                Text(
                                                    text = syncedLyrics.lines[idx + 1].text.ifBlank { "• • •" },
                                                    style = MaterialTheme.typography.bodySmall.copy(
                                                        fontSize = 12.5.sp,
                                                        lineHeight = 16.sp
                                                    ),
                                                    color = Color.White.copy(alpha = 0.65f),
                                                    maxLines = 1,
                                                    overflow = TextOverflow.Ellipsis,
                                                    textAlign = TextAlign.Center
                                                )
                                            }
                                        }
                                    } else {
                                        Row(
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                                        ) {
                                            Icon(
                                                imageVector = Icons.Rounded.Lyrics,
                                                contentDescription = null,
                                                tint = Color.White.copy(alpha = 0.72f),
                                                modifier = Modifier.size(16.dp)
                                            )
                                            Text(
                                                text = "Текст песни",
                                                style = MaterialTheme.typography.bodySmall.copy(
                                                    fontSize = 13.5.sp,
                                                    fontWeight = FontWeight.Medium
                                                ),
                                                color = Color.White.copy(alpha = 0.78f)
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Spacer(modifier = Modifier.height(16.dp))

            // iOS Metadata: Title (tap -> album) + ArtistLinks (per-artist clickable) | 44dp Glass Heart
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .animateContentSize(
                        animationSpec = if (reducedMotion) snap() else VasyanMotion.iosSpring(0.32f)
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
                                fontSize = 20.sp,
                                lineHeight = 25.sp,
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
                            }).playerMarquee(reducedMotion = reducedMotion, velocity = 36.dp, spacing = 36.dp)
                        )
                        Spacer(modifier = Modifier.height(2.dp))
                        ArtistLinks(
                            artists = track?.artists.orEmpty(),
                            fallbackText = displayArtistNames?.ifBlank { "Неизвестный артист" } ?: "",
                            textStyle = MaterialTheme.typography.bodyMedium.copy(
                                fontSize = 15.5.sp,
                                lineHeight = 20.sp,
                                fontWeight = FontWeight.Medium
                            ),
                            color = Color.White.copy(alpha = 0.75f),
                            onOpenArtist = onOpenArtist,
                            maxLines = 2
                        )
                    }
                }

                if (track != null) {
                    Spacer(modifier = Modifier.width(10.dp))
                    val heartScale = remember(track.id) { Animatable(1f) }
                    var previousLiked by remember(track.id) { mutableStateOf(isLiked) }
                    val heartTint by animateColorAsState(
                        targetValue = if (isLiked) Color.White else Color.White.copy(alpha = 0.80f),
                        animationSpec = VasyanMotion.easeOutTween(fastDuration),
                        label = "nowPlayingHeartTint"
                    )
                    val likeInteraction = remember { MutableInteractionSource() }
                    LaunchedEffect(track.id, isLiked, reducedMotion) {
                        if (isLiked && !previousLiked && !reducedMotion) {
                            heartScale.animateTo(1.24f, tween(90, easing = VasyanMotion.EaseOut))
                            heartScale.animateTo(1f, VasyanMotion.iosSpring(durationSec = 0.28f, bounce = 0.35f))
                        } else if (!isLiked || reducedMotion) {
                            heartScale.snapTo(1f)
                        }
                        previousLiked = isLiked
                    }
                    Box(
                        modifier = Modifier
                            .size(44.dp)
                            .pressScale(likeInteraction, targetScale = 0.92f)
                            .glassEffect(Glass.Regular.interactive(), CircleShape)
                            .clickable(
                                interactionSource = likeInteraction,
                                indication = null
                            ) {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onToggleLike()
                            },
                        contentAlignment = Alignment.Center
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
                                .size(22.dp)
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
                            color = Color.White.copy(alpha = 0.85f),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }
            }

            Spacer(modifier = Modifier.height(10.dp))

            // iOS Scrubber (6dp -> 11dp spring) + elapsed / minus remaining
            val progressFraction = (displayedPositionMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f)
            MinimalScrubber(
                progress = progressFraction,
                durationMs = durationMs,
                idleHeight = 6.dp,
                dragHeight = 11.dp,
                trackAlpha = 0.24f,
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
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Medium,
                        fontFeatureSettings = "tnum"
                    ),
                    color = Color.White.copy(alpha = 0.72f)
                )
                Text(
                    text = if (rawDurationMs > 0L) "−${formatDurationMs(remainingMs)}" else "–:––",
                    style = MaterialTheme.typography.labelSmall.copy(
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Medium,
                        fontFeatureSettings = "tnum"
                    ),
                    color = Color.White.copy(alpha = 0.72f)
                )
            }

            Spacer(modifier = Modifier.height(12.dp))

            // iOS 5-Slot Transport: Shuffle | Prev | Play 64dp | Next | Repeat (Mint accents!)
            val shuffleInteraction = remember { MutableInteractionSource() }
            val prevInteraction = remember { MutableInteractionSource() }
            val nextInteraction = remember { MutableInteractionSource() }
            val repeatInteraction = remember { MutableInteractionSource() }
            val shuffleTint by animateColorAsState(
                targetValue = if (playbackState.shuffleEnabled) VasyanColors.MintAccent else Color.White.copy(alpha = 0.65f),
                animationSpec = VasyanMotion.easeOutTween(fastDuration),
                label = "shuffleIconTint"
            )
            val repeatTint by animateColorAsState(
                targetValue = if (playbackState.repeatMode != RepeatMode.OFF) VasyanColors.MintAccent else Color.White.copy(alpha = 0.65f),
                animationSpec = VasyanMotion.easeOutTween(fastDuration),
                label = "repeatIconTint"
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
                    Icon(
                        painter = painterResource(R.drawable.ic_solar_shuffle),
                        contentDescription = stringResource(R.string.cd_shuffle),
                        tint = shuffleTint,
                        modifier = Modifier.size(21.dp)
                    )
                }

                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        effectivePrevious()
                    },
                    interactionSource = prevInteraction,
                    modifier = Modifier
                        .size(52.dp, 48.dp)
                        .pressScale(prevInteraction, targetScale = 0.92f)
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_solar_skip_prev),
                        contentDescription = stringResource(R.string.cd_previous),
                        tint = Color.White,
                        modifier = Modifier.size(30.dp)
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
                        contentColor = VasyanColors.AmbientBase
                    ),
                    modifier = Modifier
                        .size(64.dp)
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
                                modifier = Modifier.size(26.dp),
                                strokeWidth = 2.5.dp,
                                color = VasyanColors.AmbientBase
                            )
                            1 -> Icon(
                                painter = painterResource(R.drawable.ic_solar_pause),
                                contentDescription = stringResource(R.string.cd_pause),
                                modifier = Modifier.size(28.dp)
                            )
                            else -> Icon(
                                painter = painterResource(R.drawable.ic_solar_play),
                                contentDescription = stringResource(R.string.cd_play),
                                modifier = Modifier.size(28.dp)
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
                        .size(52.dp, 48.dp)
                        .pressScale(nextInteraction, targetScale = 0.92f)
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_solar_skip_next),
                        contentDescription = stringResource(R.string.cd_next),
                        tint = Color.White,
                        modifier = Modifier.size(30.dp)
                    )
                }

                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        onCycleRepeat()
                    },
                    interactionSource = repeatInteraction,
                    modifier = Modifier
                        .size(44.dp)
                        .pressScale(repeatInteraction, targetScale = 0.92f)
                ) {
                    Icon(
                        imageVector = if (playbackState.repeatMode == RepeatMode.ONE) {
                            Icons.Rounded.RepeatOne
                        } else {
                            Icons.Rounded.Repeat
                        },
                        contentDescription = "Повтор",
                        tint = repeatTint,
                        modifier = Modifier.size(22.dp)
                    )
                }
            }

            Spacer(modifier = Modifier.height(10.dp))

            // iOS SystemVolume slider (live-synced with LAN Remote / UAC2 DAC / Android STREAM_MUSIC)
            ActiveOutputVolumeRow(
                isRemoteMode = isRemoteMode,
                remoteVolume = remoteState?.volume,
                onSetRemoteVolume = { vol -> lanConnectManager?.setRemoteVolume(vol) },
                isUac2Active = uac2State.isActive,
                uac2Volume = uac2State.volume,
                onSetUac2Volume = { vol -> usbUac2Controller?.setVolume(vol) }
            )

            Spacer(modifier = Modifier.height(12.dp))

            // iOS PlayerTools bottom glass capsule (Output | Lyrics | Download | Speed & Sleep | Queue)
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .glassEffect(Glass.Toolbar, RoundedCornerShape(26.dp))
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 8.dp, vertical = 4.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    val outputInteraction = remember { MutableInteractionSource() }
                    val outputActive = uac2State.isActive || isRemoteMode || lanConnected
                    IconButton(
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            showOutputDialog = true
                        },
                        interactionSource = outputInteraction,
                        modifier = Modifier
                            .size(44.dp)
                            .pressScale(outputInteraction, targetScale = 0.92f)
                    ) {
                        Icon(
                            imageVector = when {
                                uac2State.isActive -> Icons.Rounded.Usb
                                isRemoteMode || lanConnected -> Icons.Rounded.Computer
                                else -> Icons.Rounded.Speaker
                            },
                            contentDescription = "Вывод звука",
                            tint = if (outputActive) VasyanColors.MintAccent else Color.White,
                            modifier = Modifier.size(20.dp)
                        )
                    }

                    val lyricsInteraction = remember { MutableInteractionSource() }
                    val lyricsBg by animateColorAsState(
                        targetValue = if (showLyrics) Color.White.copy(alpha = 0.16f) else Color.Transparent,
                        animationSpec = VasyanMotion.easeOutTween(fastDuration),
                        label = "playerToolsLyricsBg"
                    )
                    IconButton(
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            showLyrics = !showLyrics
                        },
                        interactionSource = lyricsInteraction,
                        modifier = Modifier
                            .size(44.dp)
                            .clip(CircleShape)
                            .background(lyricsBg)
                            .pressScale(lyricsInteraction, targetScale = 0.92f)
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Lyrics,
                            contentDescription = if (showLyrics) "Обложка" else "Текст",
                            tint = if (showLyrics) Color.White else Color.White.copy(alpha = 0.90f),
                            modifier = Modifier.size(20.dp)
                        )
                    }

                    if (track != null) {
                        DownloadButton(
                            track = track,
                            iconSize = 20.dp,
                            buttonSize = 44.dp
                        )
                    } else {
                        Spacer(modifier = Modifier.size(44.dp))
                    }

                    val timerInteraction = remember { MutableInteractionSource() }
                    val timerOrSpeedActive = playbackState.sleepTimerEndMs != null || playbackState.playbackSpeed != 1.0f
                    IconButton(
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            showSpeedSleepDialog = true
                        },
                        interactionSource = timerInteraction,
                        modifier = Modifier
                            .size(44.dp)
                            .pressScale(timerInteraction, targetScale = 0.92f)
                    ) {
                        Icon(
                            imageVector = if (playbackState.sleepTimerEndMs != null) {
                                Icons.Rounded.Bedtime
                            } else {
                                Icons.Rounded.Timer
                            },
                            contentDescription = "Скорость и таймер сна",
                            tint = if (timerOrSpeedActive) VasyanColors.MintAccent else Color.White,
                            modifier = Modifier.size(20.dp)
                        )
                    }

                    val queueInteraction = remember { MutableInteractionSource() }
                    IconButton(
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            showQueueSheet = true
                        },
                        interactionSource = queueInteraction,
                        modifier = Modifier
                            .size(44.dp)
                            .pressScale(queueInteraction, targetScale = 0.92f)
                    ) {
                        Icon(
                            imageVector = Icons.AutoMirrored.Rounded.QueueMusic,
                            contentDescription = "Очередь",
                            tint = Color.White,
                            modifier = Modifier.size(21.dp)
                        )
                    }
                }
            }

            playbackState.sleepTimerEndMs?.let { endMs ->
                val formatted = remember(endMs) {
                    SimpleDateFormat("HH:mm", Locale.getDefault()).format(Date(endMs))
                }
                Spacer(modifier = Modifier.height(6.dp))
                Text(
                    text = "Пауза в $formatted",
                    style = MaterialTheme.typography.bodySmall,
                    color = VasyanColors.MintAccent,
                    modifier = Modifier.align(Alignment.CenterHorizontally)
                )
            }
        }
    } // end LiquidGlassTheme Box
    } // end LiquidGlassTheme

        if (showOutputDialog) {
            OutputDeviceDialog(
                uac2State = uac2State,
                isRemoteMode = isRemoteMode,
                lanConnected = lanConnected,
                remoteDeviceName = remoteState?.deviceName,
                canHandoffToRemote = !isRemoteMode && track != null && lanConnected,
                onHandoffToPhone = {
                    lanConnectManager?.handoffToPhone()
                    showOutputDialog = false
                },
                onHandoffToRemote = {
                    lanConnectManager?.handoffToRemote()
                    showOutputDialog = false
                },
                onDismiss = { showOutputDialog = false }
            )
        }

        if (showSpeedSleepDialog) {
            SpeedAndSleepDialog(
                currentSpeed = playbackState.playbackSpeed,
                isUac2Active = uac2State.isActive,
                sleepTimerEndMs = playbackState.sleepTimerEndMs,
                onSelectSpeed = { speed ->
                    onSetPlaybackSpeed(speed)
                },
                onSelectSleepMinutes = { mins ->
                    onSetSleepTimerMinutes(mins)
                },
                onDismiss = { showSpeedSleepDialog = false }
            )
        }

        if (showQueueSheet) {
            UpNextQueueSheet(
                queue = playbackState.queue,
                currentIndex = playbackState.currentIndex,
                reducedMotion = reducedMotion,
                onPlayIndex = onPlayQueueIndex,
                onRemoveIndex = onRemoveQueueIndex,
                onMoveItem = onMoveQueueItem,
                onDismiss = { showQueueSheet = false }
            )
        }
}

@Composable
private fun OutputDeviceDialog(
    uac2State: UsbUac2UiState,
    isRemoteMode: Boolean,
    lanConnected: Boolean,
    remoteDeviceName: String?,
    canHandoffToRemote: Boolean,
    onHandoffToPhone: () -> Unit,
    onHandoffToRemote: () -> Unit,
    onDismiss: () -> Unit,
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
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                Text(
                    text = "Вывод звука",
                    style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                    color = Color.White
                )

                val summary = when {
                    uac2State.isActive -> uac2State.statusSummary
                    isRemoteMode -> "Воспроизведение на: ${remoteDeviceName ?: "ПК"}"
                    else -> "Динамик / Bluetooth / Android Audio"
                }
                Text(
                    text = summary,
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (uac2State.isActive || isRemoteMode) VasyanColors.MintAccent else VasyanColors.TextSecondary,
                    softWrap = true
                )

                if (isRemoteMode) {
                    VasyanGlassPillButton(
                        onClick = onHandoffToPhone,
                        containerColor = Color.White,
                        contentColor = VasyanColors.AmbientBase,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text("Продолжить на телефоне")
                    }
                } else if (canHandoffToRemote) {
                    VasyanGlassPillButton(
                        onClick = onHandoffToRemote,
                        containerColor = VasyanColors.MintAccent.copy(alpha = 0.20f),
                        contentColor = VasyanColors.MintAccent,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text("Слушать на ${remoteDeviceName ?: "ПК"}")
                    }
                } else if (!lanConnected && !uac2State.isActive) {
                    Text(
                        text = "Для LAN-управления откройте vasyan на ПК в той же Wi-Fi сети.",
                        style = MaterialTheme.typography.bodySmall,
                        color = VasyanColors.TextTertiary,
                        softWrap = true
                    )
                }

                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    VasyanGlassPillButton(onClick = onDismiss, containerColor = VasyanColors.Fill) {
                        Text("Закрыть")
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SpeedAndSleepDialog(
    currentSpeed: Float,
    isUac2Active: Boolean,
    sleepTimerEndMs: Long?,
    onSelectSpeed: (Float) -> Unit,
    onSelectSleepMinutes: (Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val haptics = LocalHapticFeedback.current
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
                Text(
                    text = "Скорость и таймер сна",
                    style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                    color = Color.White
                )

                Text(
                    text = if (isUac2Active) "Скорость (недоступна в bit-perfect UAC2)" else "Скорость · ${formatSpeed(currentSpeed)}",
                    style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold),
                    color = VasyanColors.TextSecondary
                )
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    IOS_SPEED_OPTIONS.forEach { speed ->
                        val selected = abs(currentSpeed - speed) < 0.01f
                        val interaction = remember(speed) { MutableInteractionSource() }
                        Surface(
                            onClick = {
                                if (!isUac2Active) {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    onSelectSpeed(speed)
                                }
                            },
                            enabled = !isUac2Active,
                            interactionSource = interaction,
                            shape = CircleShape,
                            color = if (selected) VasyanColors.MintAccent else VasyanColors.Fill,
                            modifier = Modifier.pressScale(interaction, targetScale = 0.94f)
                        ) {
                            Text(
                                text = formatSpeed(speed),
                                style = MaterialTheme.typography.labelMedium.copy(
                                    fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium
                                ),
                                color = if (selected) VasyanColors.AmbientBase else Color.White,
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp)
                            )
                        }
                    }
                }

                Text(
                    text = "Таймер сна",
                    style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold),
                    color = VasyanColors.TextSecondary
                )
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    IOS_SLEEP_MINUTES.forEach { minutes ->
                        val interaction = remember(minutes) { MutableInteractionSource() }
                        Surface(
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onSelectSleepMinutes(minutes)
                                onDismiss()
                            },
                            interactionSource = interaction,
                            shape = CircleShape,
                            color = VasyanColors.Fill,
                            modifier = Modifier.pressScale(interaction, targetScale = 0.94f)
                        ) {
                            Text(
                                text = "$minutes мин",
                                style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.Medium),
                                color = Color.White,
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp)
                            )
                        }
                    }
                    if (sleepTimerEndMs != null) {
                        val offInteraction = remember { MutableInteractionSource() }
                        Surface(
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onSelectSleepMinutes(0)
                                onDismiss()
                            },
                            interactionSource = offInteraction,
                            shape = CircleShape,
                            color = VasyanColors.MintAccent.copy(alpha = 0.18f),
                            modifier = Modifier.pressScale(offInteraction, targetScale = 0.94f)
                        ) {
                            Text(
                                text = "Выключить",
                                style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.SemiBold),
                                color = VasyanColors.MintAccent,
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp)
                            )
                        }
                    }
                }

                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    VasyanGlassPillButton(onClick = onDismiss, containerColor = VasyanColors.Fill) {
                        Text("Готово")
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun UpNextQueueSheet(
    queue: List<Track>,
    currentIndex: Int,
    reducedMotion: Boolean,
    onPlayIndex: (Int) -> Unit,
    onRemoveIndex: (Int) -> Unit,
    onMoveItem: (Int, Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val queueSheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val queueScope = rememberCoroutineScope()
    val queueListState = rememberLazyListState()
    val haptics = LocalHapticFeedback.current
    var isEditing by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        if (currentIndex in queue.indices) {
            queueListState.scrollToItem((currentIndex - 1).coerceAtLeast(0))
        }
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = queueSheetState,
        containerColor = VasyanColors.BgElevated,
        contentColor = Color.White,
        dragHandle = {
            Box(
                modifier = Modifier
                    .padding(top = 10.dp, bottom = 6.dp)
                    .size(width = 36.dp, height = 4.dp)
                    .clip(CircleShape)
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
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(
                    text = "Очередь (${queue.size})",
                    style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
                    color = Color.White
                )
                if (queue.size > 1) {
                    VasyanGlassPillButton(
                        onClick = { isEditing = !isEditing },
                        containerColor = if (isEditing) Color.White else VasyanColors.Fill,
                        contentColor = if (isEditing) VasyanColors.AmbientBase else Color.White
                    ) {
                        Text(if (isEditing) "Готово" else "Изменить")
                    }
                }
            }

            if (queue.isEmpty()) {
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
                        .height(400.dp)
                ) {
                    itemsIndexed(
                        items = queue,
                        key = { idx, qTrack -> "${idx}_${qTrack.id}" }
                    ) { idx, qTrack ->
                        val isCurrent = idx == currentIndex
                        val rowInteraction = remember { MutableInteractionSource() }
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .pressScale(rowInteraction, targetScale = 0.98f)
                                .background(if (isCurrent) VasyanColors.MintAccent.copy(alpha = 0.10f) else Color.Transparent)
                                .clickable(
                                    interactionSource = rowInteraction,
                                    indication = null,
                                    enabled = !isEditing
                                ) {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    onPlayIndex(idx)
                                    if (reducedMotion) {
                                        onDismiss()
                                    } else {
                                        queueScope.launch {
                                            runCatching { queueSheetState.hide() }
                                            onDismiss()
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
                                        fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.Normal
                                    ),
                                    color = if (isCurrent) VasyanColors.MintAccent else Color.White,
                                    maxLines = 2,
                                    softWrap = true
                                )
                                Text(
                                    text = qTrack.artistNames.ifBlank { "Неизвестный артист" },
                                    style = MaterialTheme.typography.bodySmall,
                                    color = if (isCurrent) VasyanColors.MintAccent.copy(alpha = 0.78f) else VasyanColors.TextSecondary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                            }
                            if (isEditing) {
                                IconButton(
                                    onClick = { onMoveItem(idx, idx - 1) },
                                    enabled = idx > 0,
                                    modifier = Modifier.size(32.dp)
                                ) {
                                    Icon(
                                        imageVector = Icons.Rounded.ArrowUpward,
                                        contentDescription = "Вверх",
                                        tint = if (idx > 0) Color.White else Color.White.copy(alpha = 0.25f),
                                        modifier = Modifier.size(18.dp)
                                    )
                                }
                                IconButton(
                                    onClick = { onMoveItem(idx, idx + 1) },
                                    enabled = idx < queue.lastIndex,
                                    modifier = Modifier.size(32.dp)
                                ) {
                                    Icon(
                                        imageVector = Icons.Rounded.ArrowDownward,
                                        contentDescription = "Вниз",
                                        tint = if (idx < queue.lastIndex) Color.White else Color.White.copy(alpha = 0.25f),
                                        modifier = Modifier.size(18.dp)
                                    )
                                }
                                IconButton(
                                    onClick = { onRemoveIndex(idx) },
                                    enabled = !isCurrent,
                                    modifier = Modifier.size(32.dp)
                                ) {
                                    Icon(
                                        imageVector = Icons.Rounded.Close,
                                        contentDescription = "Удалить",
                                        tint = if (!isCurrent) Color.White.copy(alpha = 0.75f) else Color.White.copy(alpha = 0.2f),
                                        modifier = Modifier.size(18.dp)
                                    )
                                }
                            } else if (isCurrent) {
                                Icon(
                                    imageVector = Icons.Rounded.GraphicEq,
                                    contentDescription = null,
                                    tint = VasyanColors.MintAccent,
                                    modifier = Modifier.size(20.dp)
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

private fun formatSpeed(speed: Float): String {
    return if (speed % 1f == 0f) {
        "${speed.toInt()}×"
    } else {
        "${speed}×".replace('.', ',')
    }
}
