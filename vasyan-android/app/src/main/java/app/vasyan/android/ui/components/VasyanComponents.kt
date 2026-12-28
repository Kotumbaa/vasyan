package app.vasyan.android.ui.components

import android.os.Build
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import coil3.request.ImageRequest
import coil3.request.crossfade
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.HazeStyle
import dev.chrisbanes.haze.HazeTint
import dev.chrisbanes.haze.hazeEffect
import androidx.compose.foundation.border
import com.wexpa.liquidglass.Glass
import com.wexpa.liquidglass.glassEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.SubcomposeAsyncImage
import app.vasyan.android.R
import app.vasyan.android.core.model.AuthUser
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanShapes
import kotlin.math.max

val LocalAppHazeState = staticCompositionLocalOf<HazeState?> { null }

@Composable
fun AtmosphericBackdrop(
    modifier: Modifier = Modifier,
    tintColor: Color = VasyanColors.AmbientBlue,
    coverUrl: String? = null,
    opaqueBackground: Boolean = false,
    content: @Composable BoxScope.() -> Unit
) {
    val coverAmbient = if (opaqueBackground) null else rememberCoverAmbient(coverUrl)
    var retainedAmbient by remember { mutableStateOf<CoverAmbientResult?>(null) }
    if (opaqueBackground) {
        retainedAmbient = null
    } else if (coverAmbient != null) {
        retainedAmbient = coverAmbient
    } else if (coverUrl.isNullOrBlank()) {
        retainedAmbient = null
    }
    val effectiveAmbient = coverAmbient ?: retainedAmbient
    val reducedMotion = rememberReducedMotion()
    val ambientDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_AMBIENT
    val animatedTintState = animateColorAsState(
        targetValue = effectiveAmbient?.backdropColor ?: tintColor,
        animationSpec = VasyanMotion.easeOutTween(ambientDuration),
        label = "atmosphericBackdropTint"
    )
    val fullScreenBase = VasyanColors.AmbientBase

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(fullScreenBase)
    ) {
        if (opaqueBackground) {
            Box(modifier = Modifier.fillMaxSize(), content = content)
            return@Box
        }

        val blurredBitmap = effectiveAmbient?.blurredBitmap
        Crossfade(
            targetState = blurredBitmap,
            animationSpec = VasyanMotion.easeOutTween(ambientDuration),
            label = "atmosphericCoverBlur"
        ) { bitmap ->
            if (bitmap != null) {
                Image(
                    bitmap = bitmap,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    filterQuality = FilterQuality.High,
                    modifier = Modifier
                        .fillMaxSize()
                        .alpha(0.26f)
                )
            }
        }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .drawBehind {
                    val tint = animatedTintState.value
                    val softTopTint = lerp(VasyanColors.AmbientBase, tint, 0.62f)
                    // Desaturated top ambient glow gently dissolving into #0D0F14 across 55% height
                    drawRect(
                        brush = Brush.verticalGradient(
                            0.00f to softTopTint.copy(alpha = 0.78f),
                            0.28f to softTopTint.copy(alpha = 0.42f),
                            0.58f to fullScreenBase.copy(alpha = 0.94f),
                            1.00f to fullScreenBase,
                            startY = 0f,
                            endY = size.height
                        )
                    )

                    val maxDim = max(size.width, size.height)
                    // Primary top-left desaturated ambient glow
                    drawRect(
                        brush = Brush.radialGradient(
                            colors = listOf(
                                tint.copy(alpha = 0.34f),
                                tint.copy(alpha = 0.10f),
                                Color.Transparent
                            ),
                            center = Offset(size.width * 0.24f, size.height * 0.06f),
                            radius = maxDim * 0.72f
                        )
                    )

                    // Subtle secondary upper-right ambient glow
                    drawRect(
                        brush = Brush.radialGradient(
                            colors = listOf(
                                tint.copy(alpha = 0.20f),
                                Color.Transparent
                            ),
                            center = Offset(size.width * 0.86f, size.height * 0.26f),
                            radius = maxDim * 0.60f
                        )
                    )
                },
            content = content
        )
    }
}

@Composable
fun VasyanPanel(
    modifier: Modifier = Modifier,
    shape: Shape = VasyanShapes.Item,
    containerColor: Color = VasyanColors.HeroGlass,
    borderColor: Color = Color.Transparent,
    content: @Composable BoxScope.() -> Unit
) {
    Surface(
        modifier = modifier,
        shape = shape,
        color = containerColor,
        border = if (borderColor == Color.Transparent) null else BorderStroke(0.5.dp, borderColor)
    ) {
        Box(content = content)
    }
}

@Composable
fun VasyanChip(
    text: String,
    modifier: Modifier = Modifier,
    isSelected: Boolean = false
) {
    val reducedMotion = rememberReducedMotion()
    val duration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    val bgColor by animateColorAsState(
        targetValue = if (isSelected) Color.White else Color.White.copy(alpha = 0.08f),
        animationSpec = VasyanMotion.easeOutTween(duration),
        label = "vasyanChipBg"
    )
    val textColor by animateColorAsState(
        targetValue = if (isSelected) VasyanColors.AmbientBase else VasyanColors.TextSecondary,
        animationSpec = VasyanMotion.easeOutTween(duration),
        label = "vasyanChipText"
    )
    Surface(
        modifier = modifier,
        shape = VasyanShapes.Pill,
        color = bgColor
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.bodySmall,
            color = textColor,
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 5.dp)
        )
    }
}

@Composable
fun VasyanGlassPillButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    containerColor: Color = Color.White.copy(alpha = 0.08f),
    contentColor: Color = VasyanColors.TextPrimary,
    borderColor: Color = Color.Transparent,
    contentPadding: PaddingValues = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
    content: @Composable RowScope.() -> Unit
) {
    val interactionSource = remember { MutableInteractionSource() }
    OutlinedButton(
        onClick = onClick,
        interactionSource = interactionSource,
        modifier = modifier
            .heightIn(min = 36.dp)
            .pressScale(interactionSource, targetScale = 0.96f),
        shape = VasyanShapes.Pill,
        border = if (borderColor == Color.Transparent) BorderStroke(0.dp, Color.Transparent) else BorderStroke(0.5.dp, borderColor),
        colors = ButtonDefaults.outlinedButtonColors(
            containerColor = containerColor,
            contentColor = contentColor
        ),
        contentPadding = contentPadding,
        content = content
    )
}

@Composable
fun VasyanCoverArt(
    url: String?,
    contentDescription: String?,
    size: Dp,
    modifier: Modifier = Modifier,
    shape: Shape = VasyanShapes.Control
) {
    val context = LocalContext.current
    val reducedMotion = rememberReducedMotion()
    val fadeDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    Box(
        modifier = modifier
            .size(size)
            .clip(shape)
            .background(VasyanColors.BgPanel),
        contentAlignment = Alignment.Center
    ) {
        Crossfade(
            targetState = url?.takeIf { it.isNotBlank() },
            animationSpec = VasyanMotion.easeOutTween(fadeDuration),
            label = "vasyanCoverArtCrossfade"
        ) { targetUrl ->
            if (targetUrl == null) {
                CoverPlaceholder()
            } else {
                val request = remember(context, targetUrl, fadeDuration) {
                    ImageRequest.Builder(context)
                        .data(targetUrl)
                        .crossfade(fadeDuration)
                        .build()
                }
                SubcomposeAsyncImage(
                    model = request,
                    contentDescription = contentDescription,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                    loading = { CoverPlaceholder() },
                    error = { CoverPlaceholder() }
                )
            }
        }
    }
}

@Composable
fun LikedTracksArtwork(
    size: Dp,
    modifier: Modifier = Modifier,
    shape: Shape = VasyanShapes.Control
) {
    Box(
        modifier = modifier
            .size(size)
            .clip(shape)
            .background(
                Brush.linearGradient(
                    colors = listOf(
                        Color(0xFF232735),
                        Color(0xFF151822),
                        Color(0xFF0E1017)
                    )
                )
            )
            .drawBehind {
                drawRect(
                    brush = Brush.radialGradient(
                        colors = listOf(
                            Color.White.copy(alpha = 0.16f),
                            Color.Transparent
                        ),
                        center = Offset(this.size.width * 0.28f, this.size.height * 0.24f),
                        radius = this.size.maxDimension * 0.85f
                    )
                )
            },
        contentAlignment = Alignment.Center
    ) {
        Icon(
            painter = painterResource(R.drawable.ic_mgc_heart_fill),
            contentDescription = null,
            tint = Color.White.copy(alpha = 0.88f),
            modifier = Modifier.size(size * 0.40f)
        )
    }
}

@Composable
fun rememberShimmerAlphaState(): State<Float> {
    val reducedMotion = rememberReducedMotion()
    if (reducedMotion) {
        return rememberUpdatedState(0.08f)
    }
    val transition = rememberInfiniteTransition(label = "shimmer")
    return transition.animateFloat(
        initialValue = 0.05f,
        targetValue = 0.13f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1050, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse
        ),
        label = "shimmerAlpha"
    )
}

@Composable
fun VasyanShimmerBox(
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(8.dp),
    shimmerAlpha: State<Float>? = null
) {
    val alphaState = shimmerAlpha ?: rememberShimmerAlphaState()
    Box(
        modifier = modifier
            .clip(shape)
            .graphicsLayer {
                alpha = alphaState.value
            }
            .background(Color.White)
    )
}

@Composable
fun TrackListSkeleton(
    count: Int = 7,
    modifier: Modifier = Modifier
) {
    val sharedShimmerAlpha = rememberShimmerAlphaState()
    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        repeat(count) { idx ->
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                VasyanShimmerBox(
                    modifier = Modifier.size(44.dp),
                    shape = VasyanShapes.Tile,
                    shimmerAlpha = sharedShimmerAlpha
                )
                Spacer(modifier = Modifier.width(12.dp))
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    VasyanShimmerBox(
                        modifier = Modifier
                            .fillMaxWidth(if (idx % 2 == 0) 0.62f else 0.48f)
                            .height(13.dp),
                        shimmerAlpha = sharedShimmerAlpha
                    )
                    VasyanShimmerBox(
                        modifier = Modifier
                            .fillMaxWidth(if (idx % 2 == 0) 0.38f else 0.52f)
                            .height(10.dp),
                        shimmerAlpha = sharedShimmerAlpha
                    )
                }
            }
        }
    }
}

@Composable
private fun CoverPlaceholder() {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VasyanColors.BgPanel),
        contentAlignment = Alignment.Center
    ) {
        Icon(
            painter = painterResource(R.drawable.ic_mgc_music_fill),
            contentDescription = null,
            tint = VasyanColors.TextTertiary,
            modifier = Modifier.size(20.dp)
        )
    }
}

@Composable
fun Modifier.liquidGlassSurface(
    hazeState: HazeState?,
    shape: Shape,
    tintColor: Color = Color(0xFF181B22),
    blurRadius: Dp = 26.dp,
    tintAlpha: Float = 0.42f,
    drawRim: Boolean = true
): Modifier {
    val clipped = this.clip(shape)
    val frosted = if (hazeState != null) {
        clipped.hazeEffect(
            state = hazeState,
            style = HazeStyle(
                backgroundColor = tintColor,
                tint = HazeTint(tintColor.copy(alpha = tintAlpha)),
                blurRadius = blurRadius
            )
        )
    } else {
        clipped.background(tintColor.copy(alpha = (tintAlpha + 0.34f).coerceAtMost(0.92f)))
    }
    val withSheen = frosted.background(
        Brush.verticalGradient(
            0.00f to Color.White.copy(alpha = 0.13f),
            0.45f to Color.Transparent,
            1.00f to Color.White.copy(alpha = 0.05f)
        )
    )
    return if (drawRim) {
        withSheen.border(
            width = 0.6.dp,
            brush = Brush.verticalGradient(
                0.00f to Color.White.copy(alpha = 0.28f),
                0.50f to Color.White.copy(alpha = 0.07f),
                1.00f to Color.White.copy(alpha = 0.20f)
            ),
            shape = shape
        )
    } else {
        withSheen
    }
}

@Composable
fun VasyanWordmark(
    modifier: Modifier = Modifier
) {
    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Image(
            painter = painterResource(R.drawable.vasyan_mark),
            contentDescription = null,
            contentScale = ContentScale.Fit,
            modifier = Modifier.size(30.dp)
        )
        Text(
            text = "vasyan",
            style = MaterialTheme.typography.headlineMedium.copy(
                fontSize = 24.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = (-0.8).sp
            ),
            color = Color.White
        )
    }
}

@Composable
fun ProfileBadge(
    user: AuthUser?,
    modifier: Modifier = Modifier,
    size: Dp = 32.dp
) {
    if (user != null) {
        val name = user.displayName?.takeIf { it.isNotBlank() }
            ?: user.username?.takeIf { it.isNotBlank() }
            ?: "V"
        val initials = name
            .split(Regex("\\s+"))
            .filter { it.isNotEmpty() }
            .take(2)
            .mapNotNull { it.firstOrNull() }
            .joinToString("")
            .ifEmpty { "V" }
            .uppercase()

        Box(
            modifier = modifier
                .size(size)
                .clip(CircleShape)
                .background(Color(0xFFEAEAEA)),
            contentAlignment = Alignment.Center
        ) {
            Text(
                text = initials,
                style = MaterialTheme.typography.labelSmall.copy(
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 0.sp
                ),
                color = VasyanColors.AmbientBase,
                maxLines = 1
            )
        }
    } else {
        Box(
            modifier = modifier
                .size(size)
                .clip(CircleShape)
                .background(Color.White.copy(alpha = 0.14f)),
            contentAlignment = Alignment.Center
        ) {
            Icon(
                imageVector = Icons.Rounded.Person,
                contentDescription = null,
                tint = Color.White,
                modifier = Modifier.size(20.dp)
            )
        }
    }
}

@Composable
fun VasyanTopActionsCapsule(
    user: AuthUser?,
    connectedDeviceName: String?,
    onDevicesClick: () -> Unit,
    onProfileClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val reducedMotion = rememberReducedMotion()
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    val isConnected = !connectedDeviceName.isNullOrBlank()
    val deviceTint by animateColorAsState(
        targetValue = if (isConnected) VasyanColors.MintAccent else Color.White.copy(alpha = 0.94f),
        animationSpec = VasyanMotion.easeOutTween(fastDuration),
        label = "topActionsDeviceTint"
    )
    val devicesInteraction = remember { MutableInteractionSource() }
    val profileInteraction = remember { MutableInteractionSource() }

    Box(
        modifier = modifier
            .height(44.dp)
            .clip(CircleShape)
            .background(Color.White.copy(alpha = 0.10f))
            .border(
                width = 0.6.dp,
                brush = Brush.verticalGradient(
                    0.00f to Color.White.copy(alpha = 0.28f),
                    0.50f to Color.White.copy(alpha = 0.08f),
                    1.00f to Color.White.copy(alpha = 0.20f)
                ),
                shape = CircleShape
            ),
        contentAlignment = Alignment.Center
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(2.dp)
        ) {
            Surface(
                onClick = onDevicesClick,
                interactionSource = devicesInteraction,
                shape = CircleShape,
                color = Color.Transparent,
                modifier = Modifier
                    .size(42.dp)
                    .pressScale(devicesInteraction, targetScale = 0.92f)
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Icon(
                        imageVector = if (isConnected) Icons.Rounded.GraphicEq else Icons.Rounded.Devices,
                        contentDescription = if (isConnected) "Устройства, подключено: $connectedDeviceName" else "Устройства",
                        tint = deviceTint,
                        modifier = Modifier.size(21.dp)
                    )
                    androidx.compose.animation.AnimatedVisibility(
                        visible = isConnected,
                        enter = fadeIn(VasyanMotion.easeOutTween(fastDuration)),
                        exit = fadeOut(VasyanMotion.easeOutTween(fastDuration)),
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .padding(bottom = 4.dp)
                    ) {
                        Box(
                            modifier = Modifier
                                .size(4.dp)
                                .clip(CircleShape)
                                .background(VasyanColors.MintAccent)
                        )
                    }
                }
            }

            Surface(
                onClick = onProfileClick,
                interactionSource = profileInteraction,
                shape = CircleShape,
                color = Color.Transparent,
                modifier = Modifier
                    .size(42.dp)
                    .pressScale(profileInteraction, targetScale = 0.92f)
            ) {
                Box(contentAlignment = Alignment.Center) {
                    ProfileBadge(user = user, size = 32.dp)
                }
            }
        }
    }
}

fun formatDurationMs(durationMs: Long): String {
    if (durationMs <= 0L) return "0:00"
    val totalSeconds = durationMs / 1000L
    val minutes = totalSeconds / 60L
    val seconds = totalSeconds % 60L
    return "%d:%02d".format(minutes, seconds)
}

fun formatTrackCountRu(count: Int): String {
    val mod100 = count % 100
    val mod10 = count % 10
    val word = when {
        mod100 in 11..19 -> "треков"
        mod10 == 1 -> "трек"
        mod10 in 2..4 -> "трека"
        else -> "треков"
    }
    return "$count $word"
}
