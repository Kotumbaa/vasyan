package app.vasyan.android.ui.player

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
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
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.input.pointer.util.VelocityTracker
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion
import kotlin.math.abs
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material.icons.rounded.Smartphone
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
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import kotlinx.coroutines.launch
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.vasyan.android.R
import app.vasyan.android.playback.PlaybackUiState
import app.vasyan.android.playback.RemotePlaybackState
import app.vasyan.android.ui.components.VasyanCoverArt
import app.vasyan.android.ui.components.rememberCoverAmbient
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanShapes

private val MiniPlayerShape = VasyanShapes.Floating
private val MiniPlayerBaseBg = Color(0xD914161C)

@Composable
fun MiniPlayerBar(
    playbackState: PlaybackUiState,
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
    val activeRemote = remoteState?.takeIf { it.track != null }
    val localTrack = playbackState.currentTrack
    if (localTrack == null && activeRemote == null) return

    val showRemoteAsMain = activeRemote != null &&
        (localTrack == null || activeRemote.isSlave || (!playbackState.isPlaying && activeRemote.isPlaying))

    val title: String
    val artist: String
    val coverUrl: String?
    val isPlaying: Boolean
    val isBuffering: Boolean
    val progress: Float
    val mainTogglePlayPause: () -> Unit
    val mainPrevious: () -> Unit
    val mainNext: () -> Unit

    if (showRemoteAsMain && activeRemote != null) {
        val remoteTrack = activeRemote.track!!
        title = remoteTrack.title
        artist = remoteTrack.artist.ifBlank { "Неизвестный артист" }
        coverUrl = remoteTrack.coverUrl
        isPlaying = activeRemote.isPlaying
        isBuffering = false
        progress = if (activeRemote.durationMs > 0L) {
            (activeRemote.positionMs.toFloat() / activeRemote.durationMs.toFloat()).coerceIn(0f, 1f)
        } else {
            0f
        }
        mainTogglePlayPause = onRemoteTogglePlayPause
        mainPrevious = onRemotePrevious
        mainNext = onRemoteNext
    } else {
        val track = localTrack!!
        title = track.title
        artist = track.artistNames.ifBlank { "Неизвестный артист" }
        coverUrl = track.cover?.url ?: track.cover?.fallbackUrl
        isPlaying = playbackState.isPlaying
        isBuffering = playbackState.isBuffering
        progress = if (playbackState.durationMs > 0L) {
            (playbackState.positionMs.toFloat() / playbackState.durationMs.toFloat()).coerceIn(0f, 1f)
        } else {
            0f
        }
        mainTogglePlayPause = onTogglePlayPause
        mainPrevious = onPrevious
        mainNext = onNext
    }

    val reducedMotion = rememberReducedMotion()
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    val normalDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_NORMAL
    val ambientDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_AMBIENT
    val coverAmbient = rememberCoverAmbient(coverUrl)
    val baseGlassColor by animateColorAsState(
        targetValue = lerp(
            MiniPlayerBaseBg,
            coverAmbient?.backdropColor ?: VasyanColors.AmbientBlue,
            0.34f
        ).copy(alpha = 0.88f),
        animationSpec = VasyanMotion.easeOutTween(ambientDuration),
        label = "miniPlayerBg"
    )
    val progressFillColor by animateColorAsState(
        targetValue = lerp(
            Color.White.copy(alpha = 0.14f),
            (coverAmbient?.accentColor ?: Color.White).copy(alpha = 0.22f),
            0.45f
        ),
        animationSpec = VasyanMotion.easeOutTween(ambientDuration),
        label = "miniPlayerProgressFill"
    )
    val animatedProgressState = animateFloatAsState(
        targetValue = progress,
        animationSpec = VasyanMotion.easeOutTween(normalDuration),
        label = "miniPlayerProgress"
    )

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

    Surface(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp, vertical = 4.dp)
            .graphicsLayer {
                val offsetX = swipeOffsetX.value
                val offsetY = swipeOffsetY.value
                translationX = offsetX
                translationY = offsetY
                alpha = (1f - (abs(offsetX) / (swipeThresholdPx * 3.0f))).coerceIn(0.68f, 1f)
            }
            .clip(MiniPlayerShape)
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
            .clickable(onClick = onClick),
        shape = MiniPlayerShape,
        color = baseGlassColor
    ) {
        Column(
            modifier = Modifier.fillMaxWidth()
        ) {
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
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(Color.White.copy(alpha = 0.05f))
                            .padding(start = 12.dp, end = 8.dp, top = 5.dp, bottom = 5.dp),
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
                                tint = Color.White.copy(alpha = 0.70f),
                                modifier = Modifier.size(12.dp)
                            )
                            Spacer(modifier = Modifier.width(6.dp))
                            val statusLabel = if (remote.isPlaying) "Играет на" else "На паузе:"
                            Text(
                                text = "$statusLabel ${remote.deviceName}",
                                style = MaterialTheme.typography.labelSmall.copy(fontSize = 11.sp),
                                color = Color.White.copy(alpha = 0.72f),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                        Spacer(modifier = Modifier.width(8.dp))
                        Surface(
                            onClick = onPlayOnPhone,
                            interactionSource = handoffInteraction,
                            shape = CircleShape,
                            color = Color.White.copy(alpha = 0.12f),
                            modifier = Modifier.pressScale(handoffInteraction, targetScale = 0.95f)
                        ) {
                            Text(
                                text = "На телефон",
                                style = MaterialTheme.typography.labelSmall.copy(
                                    fontSize = 10.5.sp,
                                    fontWeight = FontWeight.SemiBold
                                ),
                                color = Color.White.copy(alpha = 0.92f),
                                modifier = Modifier.padding(horizontal = 9.dp, vertical = 3.dp)
                            )
                        }
                    }
                }
            }

            Box(modifier = Modifier.fillMaxWidth()) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = 10.dp, end = 4.dp, top = 8.dp, bottom = 10.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    VasyanCoverArt(
                        url = coverUrl,
                        contentDescription = title,
                        size = 40.dp,
                        shape = RoundedCornerShape(8.dp)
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
                                    fontSize = 13.5.sp,
                                    fontWeight = FontWeight.SemiBold
                                ),
                                color = VasyanColors.TextPrimary,
                                maxLines = 1,
                                softWrap = false,
                                overflow = if (reducedMotion) TextOverflow.Ellipsis else TextOverflow.Clip,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .playerMarquee(reducedMotion = reducedMotion, velocity = 34.dp, spacing = 32.dp)
                            )
                            Text(
                                text = displayArtist,
                                style = MaterialTheme.typography.bodySmall.copy(fontSize = 12.sp),
                                color = Color.White.copy(alpha = 0.58f),
                                maxLines = 1,
                                softWrap = false,
                                overflow = if (reducedMotion) TextOverflow.Ellipsis else TextOverflow.Clip,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .playerMarquee(reducedMotion = reducedMotion, velocity = 30.dp, spacing = 32.dp)
                            )
                        }
                    }

                    AnimatedVisibility(
                        visible = !showRemoteAsMain,
                        enter = fadeIn(VasyanMotion.easeOutTween(fastDuration)),
                        exit = fadeOut(VasyanMotion.easeOutTween(fastDuration))
                    ) {
                        val heartScale = remember(localTrack?.id) { Animatable(1f) }
                        var previousLiked by remember(localTrack?.id) { mutableStateOf(isLiked) }
                        val heartTint by animateColorAsState(
                            targetValue = if (isLiked) VasyanColors.TextPrimary else Color.White.copy(alpha = 0.52f),
                            animationSpec = VasyanMotion.easeOutTween(fastDuration),
                            label = "miniPlayerHeartTint"
                        )
                        val likeInteraction = remember { MutableInteractionSource() }
                        LaunchedEffect(localTrack?.id, isLiked, reducedMotion) {
                            if (isLiked && !previousLiked && !reducedMotion) {
                                heartScale.animateTo(1.22f, tween(90, easing = VasyanMotion.EaseOut))
                                heartScale.animateTo(1f, VasyanMotion.bounceSpring())
                            } else if (!isLiked || reducedMotion) {
                                heartScale.snapTo(1f)
                            }
                            previousLiked = isLiked
                        }
                        IconButton(
                            onClick = onToggleLike,
                            interactionSource = likeInteraction,
                            modifier = Modifier
                                .size(34.dp)
                                .pressScale(likeInteraction, targetScale = 0.92f)
                        ) {
                            Icon(
                                painter = painterResource(
                                    if (isLiked) R.drawable.ic_mgc_heart_fill else R.drawable.ic_mgc_heart_line
                                ),
                                contentDescription = stringResource(if (isLiked) R.string.cd_unlike else R.string.cd_like),
                                tint = heartTint,
                                modifier = Modifier
                                    .size(18.dp)
                                    .graphicsLayer {
                                        scaleX = heartScale.value
                                        scaleY = heartScale.value
                                    }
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
                            .size(36.dp)
                            .pressScale(playInteraction, targetScale = 0.92f)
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
                                    modifier = Modifier.size(17.dp),
                                    strokeWidth = 2.dp,
                                    color = VasyanColors.TextPrimary
                                )
                                1 -> Icon(
                                    painter = painterResource(R.drawable.ic_solar_pause),
                                    contentDescription = stringResource(R.string.cd_pause),
                                    tint = VasyanColors.TextPrimary,
                                    modifier = Modifier.size(20.dp)
                                )
                                else -> Icon(
                                    painter = painterResource(R.drawable.ic_solar_play),
                                    contentDescription = stringResource(R.string.cd_play),
                                    tint = VasyanColors.TextPrimary,
                                    modifier = Modifier.size(20.dp)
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
                            .size(36.dp)
                            .pressScale(nextInteraction, targetScale = 0.92f)
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.ic_solar_skip_next),
                            contentDescription = "Следующий трек",
                            tint = VasyanColors.TextPrimary,
                            modifier = Modifier.size(20.dp)
                        )
                    }
                }

                // iOS 1.0.0 DockProgress capsule pinned cleanly at the bottom
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .padding(start = 60.dp, end = 12.dp, bottom = 5.dp)
                        .height(2.dp)
                        .clip(CircleShape)
                        .background(Color.White.copy(alpha = 0.16f))
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxHeight()
                            .fillMaxWidth(animatedProgressState.value.coerceIn(0f, 1f))
                            .clip(CircleShape)
                            .background(Color.White.copy(alpha = 0.86f))
                    )
                }
            }
        }
    }
}

