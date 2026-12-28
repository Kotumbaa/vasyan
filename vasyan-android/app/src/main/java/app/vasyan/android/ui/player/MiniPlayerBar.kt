package app.vasyan.android.ui.player

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.FastForward
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.vasyan.android.R
import app.vasyan.android.playback.PlaybackUiState
import app.vasyan.android.playback.RemotePlaybackState
import app.vasyan.android.ui.components.VasyanCoverArt
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion
import com.wexpa.liquidglass.Glass
import com.wexpa.liquidglass.glassEffect
import kotlin.math.abs
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

@Composable
fun MiniPlayerBar(
    playbackStateFlow: StateFlow<PlaybackUiState>,
    isLiked: Boolean,
    onToggleLike: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    onPrevious: () -> Unit = {},
    onNext: () -> Unit = {},
    remoteState: RemotePlaybackState? = null,
    onRemoteTogglePlayPause: () -> Unit = {},
    onRemotePrevious: () -> Unit = {},
    onRemoteNext: () -> Unit = {},
    onPlayOnPhone: () -> Unit = {}
) {
    // Collect ONLY track/play/buffer changes so 200ms positionMs ticks never recompose the glass capsule
    val coreState by remember(playbackStateFlow) {
        playbackStateFlow.map { Triple(it.currentTrack, it.isPlaying, it.isBuffering) }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(
        initialValue = playbackStateFlow.value.let { Triple(it.currentTrack, it.isPlaying, it.isBuffering) }
    )
    val (localTrack, localIsPlaying, localIsBuffering) = coreState

    val activeRemote = remoteState?.takeIf { it.track != null }
    if (localTrack == null && activeRemote == null) return

    val showRemoteAsMain = activeRemote != null &&
        (localTrack == null || activeRemote.isSlave || (!localIsPlaying && activeRemote.isPlaying))

    val title: String
    val artist: String
    val coverUrl: String?
    val isPlaying: Boolean
    val isBuffering: Boolean
    val mainTogglePlayPause: () -> Unit
    val mainPrevious: () -> Unit
    val mainNext: () -> Unit

    if (showRemoteAsMain) {
        val remoteTrack = activeRemote.track!!
        title = remoteTrack.title
        val remoteArtist = remoteTrack.artist.ifBlank { "Неизвестный артист" }
        artist = "${activeRemote.deviceName} · $remoteArtist"
        coverUrl = remoteTrack.coverUrl
        isPlaying = activeRemote.isPlaying
        isBuffering = false
        mainTogglePlayPause = onRemoteTogglePlayPause
        mainPrevious = onRemotePrevious
        mainNext = onRemoteNext
    } else {
        val track = localTrack!!
        title = track.title
        artist = track.artistNames.ifBlank { "Неизвестный артист" }
        coverUrl = track.cover?.url ?: track.cover?.fallbackUrl
        isPlaying = localIsPlaying
        isBuffering = localIsBuffering
        mainTogglePlayPause = onTogglePlayPause
        mainPrevious = onPrevious
        mainNext = onNext
    }

    val reducedMotion = rememberReducedMotion()
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    val normalDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_NORMAL

    val swipeOffsetX = remember { Animatable(0f) }
    val swipeOffsetY = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    val swipeThresholdPx = with(LocalDensity.current) { 52.dp.toPx() }
    val swipeUpThresholdPx = with(LocalDensity.current) { 42.dp.toPx() }
    val rubberbandDimPx = with(LocalDensity.current) { 140.dp.toPx() }
    val rubberbandYDimPx = with(LocalDensity.current) { 80.dp.toPx() }
    val currentMainNext by rememberUpdatedState(mainNext)
    val currentMainPrevious by rememberUpdatedState(mainPrevious)
    val currentOnClick by rememberUpdatedState(onClick)

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        // Optional compact floating handoff capsule cleanly above the main MiniPlayer pill
        AnimatedVisibility(
            visible = activeRemote != null,
            enter = expandVertically(VasyanMotion.easeOutTween(fastDuration)) +
                fadeIn(VasyanMotion.easeOutTween(fastDuration)),
            exit = shrinkVertically(VasyanMotion.easeOutTween(fastDuration)) +
                fadeOut(VasyanMotion.easeOutTween(fastDuration))
        ) {
            val remote = activeRemote
            if (remote != null) {
                val handoffInteraction = remember { MutableInteractionSource() }
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .glassEffect(Glass.Regular, CircleShape)
                        .padding(start = 14.dp, end = 6.dp, top = 5.dp, bottom = 5.dp)
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.weight(1f)
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Computer,
                                contentDescription = null,
                                tint = VasyanColors.MintAccent,
                                modifier = Modifier.size(14.dp)
                            )
                            Spacer(modifier = Modifier.width(6.dp))
                            val statusLabel = if (remote.isPlaying) "Играет на" else "На паузе:"
                            Text(
                                text = "$statusLabel ${remote.deviceName}",
                                style = MaterialTheme.typography.labelSmall.copy(fontSize = 11.5.sp),
                                color = Color.White.copy(alpha = 0.86f),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                        Spacer(modifier = Modifier.width(8.dp))
                        Surface(
                            onClick = onPlayOnPhone,
                            interactionSource = handoffInteraction,
                            shape = CircleShape,
                            color = Color.White.copy(alpha = 0.16f),
                            modifier = Modifier.pressScale(handoffInteraction, targetScale = 0.94f)
                        ) {
                            Text(
                                text = "На телефон",
                                style = MaterialTheme.typography.labelSmall.copy(
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.SemiBold
                                ),
                                color = Color.White,
                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp)
                            )
                        }
                    }
                }
            }
        }

        // Main iOS 26 Liquid Glass Capsule MiniPlayer
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(56.dp)
                .graphicsLayer {
                    translationX = swipeOffsetX.value
                    translationY = swipeOffsetY.value
                }
                .shadow(12.dp, CircleShape, clip = false)
                .glassEffect(Glass.TabBar.interactive(), CircleShape)
                .pointerInput(Unit) {
                    var rawDragX = 0f
                    var rawDragY = 0f
                    var lockedAxis = 0 // 0 = undecided, 1 = horizontal, 2 = vertical
                    val velocityTracker = VelocityTracker()
                    detectDragGestures(
                        onDragStart = {
                            rawDragX = 0f
                            rawDragY = 0f
                            lockedAxis = 0
                            velocityTracker.resetTracking()
                        },
                        onDrag = { change: PointerInputChange, dragAmount: Offset ->
                            velocityTracker.addPosition(change.uptimeMillis, change.position)
                            rawDragX += dragAmount.x
                            rawDragY += dragAmount.y
                            if (lockedAxis == 0) {
                                if (abs(rawDragX) > viewConfiguration.touchSlop || abs(rawDragY) > viewConfiguration.touchSlop) {
                                    lockedAxis = if (abs(rawDragX) >= abs(rawDragY)) 1 else 2
                                }
                            }
                            when (lockedAxis) {
                                1 -> {
                                    change.consume()
                                    val rubberbanded = VasyanMotion.rubberband(rawDragX, rubberbandDimPx, 0.65f)
                                    scope.launch { swipeOffsetX.snapTo(rubberbanded) }
                                }
                                2 -> {
                                    if (rawDragY < 0f) {
                                        change.consume()
                                        val rubberbandedY = VasyanMotion.rubberband(rawDragY, rubberbandYDimPx, 0.45f)
                                            .coerceAtLeast(-22.dp.toPx())
                                        scope.launch { swipeOffsetY.snapTo(rubberbandedY) }
                                    } else {
                                        scope.launch { swipeOffsetY.snapTo(0f) }
                                    }
                                }
                            }
                        },
                        onDragEnd = {
                            val velocity = velocityTracker.calculateVelocity()
                            if (lockedAxis == 1) {
                                val projected = rawDragX + VasyanMotion.projectMomentum(velocity.x, decelerationRate = 0.985f)
                                when {
                                    projected <= -swipeThresholdPx -> {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        currentMainNext()
                                    }
                                    projected >= swipeThresholdPx -> {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        currentMainPrevious()
                                    }
                                }
                            } else if (lockedAxis == 2) {
                                val projectedY = rawDragY + VasyanMotion.projectMomentum(velocity.y, decelerationRate = 0.985f)
                                if (rawDragY <= -swipeUpThresholdPx || projectedY <= -swipeUpThresholdPx) {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    currentOnClick()
                                }
                            }
                            scope.launch {
                                if (reducedMotion) {
                                    swipeOffsetX.snapTo(0f)
                                    swipeOffsetY.snapTo(0f)
                                } else {
                                    launch {
                                        swipeOffsetX.animateTo(
                                            targetValue = 0f,
                                            animationSpec = VasyanMotion.appleMomentumSpring(),
                                            initialVelocity = velocity.x * 0.45f
                                        )
                                    }
                                    launch {
                                        swipeOffsetY.animateTo(
                                            targetValue = 0f,
                                            animationSpec = VasyanMotion.appleDefaultSpring(),
                                            initialVelocity = velocity.y * 0.35f
                                        )
                                    }
                                }
                            }
                        },
                        onDragCancel = {
                            scope.launch {
                                if (reducedMotion) {
                                    swipeOffsetX.snapTo(0f)
                                    swipeOffsetY.snapTo(0f)
                                } else {
                                    launch { swipeOffsetX.animateTo(0f, VasyanMotion.appleDefaultSpring()) }
                                    launch { swipeOffsetY.animateTo(0f, VasyanMotion.appleDefaultSpring()) }
                                }
                            }
                        }
                    )
                }
                .clickable(onClick = onClick)
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .fillMaxHeight()
                    .padding(start = 8.dp, end = 8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                VasyanCoverArt(
                    url = coverUrl,
                    contentDescription = title,
                    size = 40.dp,
                    shape = RoundedCornerShape(10.dp)
                )

                Spacer(modifier = Modifier.width(10.dp))

                AnimatedContent(
                    targetState = Pair(title, artist),
                    transitionSpec = {
                        (fadeIn(VasyanMotion.easeOutTween(normalDuration)) +
                            slideInVertically(VasyanMotion.easeOutTween(normalDuration)) { it / 5 }) togetherWith
                            (fadeOut(VasyanMotion.easeOutTween(fastDuration)) +
                                slideOutVertically(VasyanMotion.easeOutTween(fastDuration)) { -it / 5 }) using
                            SizeTransform(clip = false)
                    },
                    modifier = Modifier.weight(1f),
                    label = "miniPlayerMetadata"
                ) { (displayTitle, displayArtist) ->
                    Column(modifier = Modifier.fillMaxWidth()) {
                        Text(
                            text = displayTitle,
                            style = MaterialTheme.typography.labelLarge.copy(
                                fontSize = 14.5.sp,
                                lineHeight = 17.sp,
                                fontWeight = FontWeight.SemiBold
                            ),
                            color = Color.White,
                            maxLines = 1,
                            softWrap = false,
                            overflow = if (reducedMotion) TextOverflow.Ellipsis else TextOverflow.Clip,
                            modifier = Modifier
                                .fillMaxWidth()
                                .playerMarquee(reducedMotion = reducedMotion, velocity = 34.dp, spacing = 32.dp)
                        )
                        Text(
                            text = displayArtist,
                            style = MaterialTheme.typography.bodySmall.copy(
                                fontSize = 12.5.sp,
                                lineHeight = 15.sp
                            ),
                            color = Color.White.copy(alpha = 0.68f),
                            maxLines = 1,
                            softWrap = false,
                            overflow = if (reducedMotion) TextOverflow.Ellipsis else TextOverflow.Clip,
                            modifier = Modifier
                                .fillMaxWidth()
                                .playerMarquee(reducedMotion = reducedMotion, velocity = 30.dp, spacing = 32.dp)
                        )
                    }
                }

                val playInteraction = remember { MutableInteractionSource() }
                val playStateKey = when {
                    isBuffering -> 0
                    isPlaying -> 1
                    else -> 2
                }
                IconButton(
                    onClick = mainTogglePlayPause,
                    interactionSource = playInteraction,
                    modifier = Modifier
                        .size(38.dp)
                        .pressScale(playInteraction, targetScale = 0.90f)
                ) {
                    AnimatedContent(
                        targetState = playStateKey,
                        transitionSpec = {
                            (fadeIn(VasyanMotion.easeOutTween(fastDuration)) +
                                scaleIn(VasyanMotion.easeOutTween(fastDuration), initialScale = 0.86f)) togetherWith
                                (fadeOut(VasyanMotion.easeOutTween(fastDuration)) +
                                    scaleOut(VasyanMotion.easeOutTween(fastDuration), targetScale = 0.86f))
                        },
                        label = "miniPlayerPlayPauseIcon"
                    ) { stateKey ->
                        when (stateKey) {
                            0 -> CircularProgressIndicator(
                                modifier = Modifier.size(18.dp),
                                strokeWidth = 2.dp,
                                color = Color.White
                            )
                            1 -> Icon(
                                painter = painterResource(R.drawable.ic_solar_pause),
                                contentDescription = stringResource(R.string.cd_pause),
                                tint = Color.White,
                                modifier = Modifier.size(22.dp)
                            )
                            else -> Icon(
                                painter = painterResource(R.drawable.ic_solar_play),
                                contentDescription = stringResource(R.string.cd_play),
                                tint = Color.White,
                                modifier = Modifier.size(22.dp)
                            )
                        }
                    }
                }

                val nextInteraction = remember { MutableInteractionSource() }
                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        mainNext()
                    },
                    interactionSource = nextInteraction,
                    modifier = Modifier
                        .size(38.dp)
                        .pressScale(nextInteraction, targetScale = 0.90f)
                ) {
                    Icon(
                        imageVector = Icons.Rounded.FastForward,
                        contentDescription = "Следующий трек",
                        tint = Color.White,
                        modifier = Modifier.size(24.dp)
                    )
                }
            }

            MiniPlayerDockProgress(
                playbackStateFlow = playbackStateFlow,
                remoteState = activeRemote,
                showRemoteAsMain = showRemoteAsMain,
                reducedMotion = reducedMotion,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .padding(start = 58.dp, end = 22.dp, bottom = 2.dp)
            )
        }
    }
}

@Composable
private fun MiniPlayerDockProgress(
    playbackStateFlow: StateFlow<PlaybackUiState>,
    remoteState: RemotePlaybackState?,
    showRemoteAsMain: Boolean,
    reducedMotion: Boolean,
    modifier: Modifier = Modifier,
) {
    val progressPair by remember(playbackStateFlow) {
        playbackStateFlow.map { it.positionMs to it.durationMs }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(
        initialValue = playbackStateFlow.value.let { it.positionMs to it.durationMs }
    )
    val progress = if (showRemoteAsMain && remoteState != null) {
        if (remoteState.durationMs > 0L) {
            (remoteState.positionMs.toFloat() / remoteState.durationMs.toFloat()).coerceIn(0f, 1f)
        } else {
            0f
        }
    } else {
        val (pos, dur) = progressPair
        if (dur > 0L) (pos.toFloat() / dur.toFloat()).coerceIn(0f, 1f) else 0f
    }
    val normalDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_NORMAL
    val animatedProgress by animateFloatAsState(
        targetValue = progress,
        animationSpec = VasyanMotion.easeOutTween(normalDuration),
        label = "miniPlayerProgress"
    )
    Box(
        modifier = modifier
            .height(2.dp)
            .clip(CircleShape)
            .background(Color.White.copy(alpha = 0.16f))
    ) {
        Box(
            modifier = Modifier
                .fillMaxHeight()
                .fillMaxWidth(animatedProgress.coerceIn(0f, 1f))
                .clip(CircleShape)
                .background(Color.White.copy(alpha = 0.86f))
        )
    }
}
