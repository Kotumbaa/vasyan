package app.vasyan.android.ui.player

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioManager
import android.os.Build
import androidx.compose.animation.core.snap
import androidx.compose.material.icons.rounded.VolumeOff
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withLink
import androidx.core.content.ContextCompat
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
import androidx.compose.foundation.MarqueeAnimationMode
import androidx.compose.foundation.MarqueeSpacing
import androidx.compose.foundation.background
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.clickable
import androidx.compose.ui.unit.Dp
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
import app.vasyan.android.ui.components.VasyanCoverArt
import app.vasyan.android.ui.components.formatDurationMs
import app.vasyan.android.ui.components.rememberCoverAmbient
import app.vasyan.android.ui.theme.VasyanColors


@Composable
internal fun MinimalScrubber(
    progress: Float,
    durationMs: Long,
    onScrub: (Long) -> Unit,
    onScrubEnd: (Long) -> Unit,
    onScrubCancel: () -> Unit,
    modifier: Modifier = Modifier,
    idleHeight: Dp = 6.dp,
    dragHeight: Dp = 11.dp,
    trackAlpha: Float = 0.24f,
) {
    val pillShape = RoundedCornerShape(999.dp)
    val reducedMotion = rememberReducedMotion()
    var isDragging by remember { mutableStateOf(false) }
    val trackHeightDp by animateDpAsState(
        targetValue = if (isDragging) dragHeight else idleHeight,
        animationSpec = if (reducedMotion) snap() else VasyanMotion.iosSpring(durationSec = 0.25f),
        label = "scrubberTrackHeight"
    )
    val animatedProgressState = animateFloatAsState(
        targetValue = progress.coerceIn(0f, 1f),
        animationSpec = if (isDragging || reducedMotion) {
            tween(0)
        } else {
            VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL)
        },
        label = "scrubberProgress"
    )
    val trackBgColor = Color.White.copy(alpha = trackAlpha)
    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(30.dp)
            .pointerInput(durationMs) {
                detectTapGestures { offset ->
                    val fraction = (offset.x / size.width.toFloat().coerceAtLeast(1f)).coerceIn(0f, 1f)
                    onScrubEnd((fraction * durationMs).toLong())
                }
            }
            .pointerInput(durationMs) {
                var lastScrubMs = 0L
                detectHorizontalDragGestures(
                    onDragStart = { offset ->
                        isDragging = true
                        val fraction = (offset.x / size.width.toFloat().coerceAtLeast(1f)).coerceIn(0f, 1f)
                        lastScrubMs = (fraction * durationMs).toLong()
                        onScrub(lastScrubMs)
                    },
                    onHorizontalDrag = { change, _ ->
                        change.consume()
                        val fraction = (change.position.x / size.width.toFloat().coerceAtLeast(1f)).coerceIn(0f, 1f)
                        lastScrubMs = (fraction * durationMs).toLong()
                        onScrub(lastScrubMs)
                    },
                    onDragEnd = {
                        isDragging = false
                        onScrubEnd(lastScrubMs)
                    },
                    onDragCancel = {
                        isDragging = false
                        onScrubCancel()
                    }
                )
            },
        contentAlignment = Alignment.Center
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(trackHeightDp)
                .clip(pillShape)
                .drawBehind {
                    val corner = CornerRadius(size.height / 2f, size.height / 2f)
                    drawRoundRect(color = trackBgColor, cornerRadius = corner)
                    val fillFraction = animatedProgressState.value.coerceIn(0f, 1f)
                    if (fillFraction > 0f) {
                        drawRoundRect(
                            color = Color.White,
                            size = Size(width = size.width * fillFraction, height = size.height),
                            cornerRadius = corner
                        )
                    }
                }
        )
    }
}

@Composable
internal fun ArtistLinks(
    artists: List<TrackArtist>,
    fallbackText: String,
    textStyle: TextStyle,
    color: Color,
    onOpenArtist: (String) -> Unit,
    modifier: Modifier = Modifier,
    maxLines: Int = 2,
) {
    val haptics = LocalHapticFeedback.current
    val nonEmptyArtists = remember(artists) { artists.filter { it.name.isNotBlank() } }
    if (nonEmptyArtists.isEmpty()) {
        Text(
            text = fallbackText,
            style = textStyle,
            color = color,
            maxLines = maxLines,
            softWrap = true,
            modifier = modifier
        )
        return
    }
    val annotated = remember(nonEmptyArtists, color, onOpenArtist) {
        buildAnnotatedString {
            nonEmptyArtists.forEachIndexed { index, artist ->
                if (index > 0) append(", ")
                val targetId = artist.id.takeIf { it.isNotBlank() && it != "unknown" }
                    ?: "name:${artist.name}"
                withLink(
                    LinkAnnotation.Clickable(
                        tag = targetId,
                        styles = TextLinkStyles(style = SpanStyle(color = color)),
                        linkInteractionListener = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            onOpenArtist(targetId)
                        }
                    )
                ) {
                    append(artist.name)
                }
            }
        }
    }
    Text(
        text = annotated,
        style = textStyle.copy(color = color),
        maxLines = maxLines,
        softWrap = true,
        modifier = modifier
    )
}

@Composable
internal fun ActiveOutputVolumeRow(
    isRemoteMode: Boolean,
    remoteVolume: Float?,
    onSetRemoteVolume: (Float) -> Unit,
    isUac2Active: Boolean,
    uac2Volume: Float,
    onSetUac2Volume: (Float) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val audioManager = remember(context) {
        context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
    }
    var systemVolume by remember {
        mutableFloatStateOf(
            if (audioManager != null) {
                val max = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
                (audioManager.getStreamVolume(AudioManager.STREAM_MUSIC).toFloat() / max).coerceIn(0f, 1f)
            } else {
                1f
            }
        )
    }
    var scrubbingVolume by remember { mutableStateOf<Float?>(null) }
    var lastSentAt by remember { mutableLongStateOf(0L) }

    DisposableEffect(context, audioManager, isRemoteMode, isUac2Active) {
        if (isRemoteMode || isUac2Active || audioManager == null) {
            return@DisposableEffect onDispose {}
        }
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(ctx: Context?, intent: Intent?) {
                val max = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
                val current = audioManager.getStreamVolume(AudioManager.STREAM_MUSIC)
                systemVolume = (current.toFloat() / max).coerceIn(0f, 1f)
            }
        }
        val filter = IntentFilter("android.media.VOLUME_CHANGED_ACTION")
        runCatching {
            ContextCompat.registerReceiver(context, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        }
        onDispose {
            runCatching { context.unregisterReceiver(receiver) }
        }
    }

    val liveVolume = when {
        isRemoteMode -> (remoteVolume ?: 1f).coerceIn(0f, 1f)
        isUac2Active -> uac2Volume.coerceIn(0f, 1f)
        else -> systemVolume
    }

    fun applyVolume(vol: Float, force: Boolean) {
        val clamped = vol.coerceIn(0f, 1f)
        val now = System.currentTimeMillis()
        if (!force && now - lastSentAt < 45L) return
        lastSentAt = now
        when {
            isRemoteMode -> onSetRemoteVolume(clamped)
            isUac2Active -> onSetUac2Volume(clamped)
            audioManager != null -> {
                val max = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
                val targetStep = (clamped * max).toInt().coerceIn(0, max)
                runCatching { audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, targetStep, 0) }
                systemVolume = clamped
            }
        }
    }

    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Icon(
            imageVector = Icons.Rounded.VolumeOff,
            contentDescription = null,
            tint = Color.White.copy(alpha = 0.70f),
            modifier = Modifier.size(17.dp)
        )
        MinimalScrubber(
            progress = scrubbingVolume ?: liveVolume,
            durationMs = 1000L,
            idleHeight = 4.dp,
            dragHeight = 8.dp,
            trackAlpha = 0.22f,
            onScrub = { v ->
                val vol = (v / 1000f).coerceIn(0f, 1f)
                scrubbingVolume = vol
                applyVolume(vol, force = false)
            },
            onScrubEnd = { v ->
                val vol = (v / 1000f).coerceIn(0f, 1f)
                applyVolume(vol, force = true)
                scrubbingVolume = null
            },
            onScrubCancel = { scrubbingVolume = null },
            modifier = Modifier.weight(1f)
        )
        Icon(
            imageVector = Icons.Rounded.VolumeUp,
            contentDescription = null,
            tint = Color.White.copy(alpha = 0.70f),
            modifier = Modifier.size(17.dp)
        )
    }
}

@Composable
internal fun LanConnectPill(
    deviceName: String,
    actionLabel: String?,
    onAction: () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(999.dp),
        color = Color.White.copy(alpha = 0.08f)
    ) {
        Row(
            modifier = Modifier.padding(
                start = 12.dp,
                end = if (actionLabel != null) 6.dp else 12.dp,
                top = 5.dp,
                bottom = 5.dp
            ),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Icon(
                imageVector = Icons.Rounded.Computer,
                contentDescription = null,
                tint = Color.White.copy(alpha = 0.80f),
                modifier = Modifier.size(14.dp)
            )
            Text(
                text = deviceName,
                style = MaterialTheme.typography.bodySmall,
                color = Color.White.copy(alpha = 0.72f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            if (actionLabel != null) {
                Surface(
                    shape = RoundedCornerShape(999.dp),
                    color = Color.White.copy(alpha = 0.14f),
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .clickable(onClick = onAction)
                ) {
                    Text(
                        text = actionLabel,
                        style = MaterialTheme.typography.labelSmall,
                        color = Color.White,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp)
                    )
                }
            }
        }
    }
}

internal fun Modifier.sheetDismissDrag(
    enabled: Boolean,
    dismissThresholdPx: Float,
    haptics: HapticFeedback,
    onCollapse: () -> Unit,
    onDragDelta: ((Float) -> Unit)?,
    onDragRelease: ((Float) -> Unit)?,
): Modifier = composed {
    var coords by remember { mutableStateOf<LayoutCoordinates?>(null) }
    this
        .onGloballyPositioned { coords = it }
        .pointerInput(enabled, onCollapse, onDragDelta, onDragRelease) {
            if (!enabled) return@pointerInput
            var dragY = 0f
            var lastWindowY = 0f
            val velocityTracker = VelocityTracker()
            detectVerticalDragGestures(
                onDragStart = { startOffset ->
                    dragY = 0f
                    lastWindowY = coords?.localToWindow(startOffset)?.y ?: startOffset.y
                    velocityTracker.resetTracking()
                },
                onVerticalDrag = { change, _ ->
                    val currentWindowY = coords?.localToWindow(change.position)?.y ?: change.position.y
                    val windowDeltaY = currentWindowY - lastWindowY
                    lastWindowY = currentWindowY
                    velocityTracker.addPosition(change.uptimeMillis, Offset(0f, currentWindowY))
                    dragY = (dragY + windowDeltaY).coerceAtLeast(0f)
                    if (dragY > 0f || windowDeltaY > 0f) {
                        change.consume()
                        onDragDelta?.invoke(windowDeltaY)
                    }
                },
                onDragEnd = {
                    val vy = velocityTracker.calculateVelocity().y
                    if (onDragRelease != null) {
                        if (dragY > 12f || vy >= 650f) {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        }
                        onDragRelease.invoke(vy)
                    } else if (dragY >= dismissThresholdPx || vy >= 650f) {
                        onCollapse()
                    }
                    dragY = 0f
                },
                onDragCancel = {
                    onDragRelease?.invoke(0f)
                    dragY = 0f
                }
            )
        }
}

/**
 * Smooth continuous circular marquee for long track titles and artist names in mini and full player.
 * Scrolls seamlessly only when text overflows its container, with soft right-edge fade and reduced-motion support.
 */
internal fun Modifier.playerMarquee(
    reducedMotion: Boolean,
    velocity: Dp = 36.dp,
    spacing: Dp = 36.dp,
    edgeFadeWidth: Dp = 14.dp,
): Modifier = if (reducedMotion) {
    this
} else {
    this
        .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
        .drawWithContent {
            drawContent()
            val fadePx = edgeFadeWidth.toPx().coerceAtMost(size.width * 0.25f)
            if (fadePx > 1f && size.width > fadePx * 2f) {
                drawRect(
                    brush = Brush.horizontalGradient(
                        colors = listOf(Color.Black, Color.Transparent),
                        startX = size.width - fadePx,
                        endX = size.width,
                    ),
                    blendMode = BlendMode.DstIn,
                )
            }
        }
        .basicMarquee(
            iterations = Int.MAX_VALUE,
            animationMode = MarqueeAnimationMode.Immediately,
            repeatDelayMillis = 1400,
            initialDelayMillis = 1200,
            spacing = MarqueeSpacing(spacing),
            velocity = velocity,
        )
}
