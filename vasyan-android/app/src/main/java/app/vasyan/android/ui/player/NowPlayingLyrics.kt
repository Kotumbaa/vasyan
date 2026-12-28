package app.vasyan.android.ui.player

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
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
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import app.vasyan.android.core.lyrics.LyricLine
import app.vasyan.android.core.lyrics.LyricsFormat
import app.vasyan.android.core.lyrics.LyricsParser
import app.vasyan.android.core.lyrics.SyncedLyrics
import app.vasyan.android.ui.components.VasyanGlassPillButton
import app.vasyan.android.ui.components.VasyanPanel
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.VasyanShapes
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion
import kotlinx.coroutines.delay

internal const val IOS_LYRIC_DISPLAY_LEAD_MS = 220L
private const val MANUAL_SCROLL_RETURN_DELAY_MS = 3_500L

@Composable
internal fun NowPlayingLyricsView(
    lyrics: SyncedLyrics?,
    trackId: String?,
    positionMs: Long,
    lyricOffsetMs: Long = 0L,
    isLoading: Boolean,
    onSeekTo: (Long) -> Unit,
    onSetOffsetMs: (Long) -> Unit = {},
    onReloadLyrics: () -> Unit = {},
    onSavePersonalLyrics: (String) -> Boolean = { false },
    modifier: Modifier = Modifier
) {
    val reducedMotion = rememberReducedMotion()
    val normalDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_NORMAL
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    val haptics = LocalHapticFeedback.current

    var actionsLine by remember(trackId) { mutableStateOf<LyricLine?>(null) }
    var showActionsDialog by remember(trackId) { mutableStateOf(false) }
    var showLrcEditor by remember(trackId) { mutableStateOf(false) }

    val fadeMaskModifier = Modifier
        .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
        .drawWithContent {
            drawContent()
            drawRect(
                brush = Brush.verticalGradient(
                    0.00f to Color.Transparent,
                    0.10f to Color.Black,
                    0.88f to Color.Black,
                    1.00f to Color.Transparent
                ),
                blendMode = BlendMode.DstIn
            )
        }

    val stateKey = when {
        isLoading && lyrics == null -> 0
        lyrics == null -> 1
        lyrics.isInstrumental -> 2
        lyrics.isSynced && lyrics.lines.isNotEmpty() -> 3
        !lyrics.plainText.isNullOrBlank() -> 4
        else -> 5
    }

    Box(modifier = modifier.fillMaxSize()) {
        AnimatedContent(
            targetState = Pair(trackId, stateKey),
            transitionSpec = {
                fadeIn(VasyanMotion.easeOutTween(normalDuration)) togetherWith
                    fadeOut(VasyanMotion.easeOutTween(fastDuration))
            },
            label = "fullscreenLyricsState"
        ) { (_, currentKey) ->
            when (currentKey) {
                0 -> {
                    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(color = Color.White.copy(alpha = 0.72f))
                    }
                }
                1 -> {
                    Column(
                        modifier = Modifier.fillMaxSize(),
                        verticalArrangement = Arrangement.Center,
                        horizontalAlignment = Alignment.CenterHorizontally
                    ) {
                        Text(
                            text = "Текст песни недоступен",
                            style = MaterialTheme.typography.titleMedium,
                            color = Color.White.copy(alpha = 0.50f)
                        )
                        Spacer(modifier = Modifier.height(12.dp))
                        VasyanGlassPillButton(
                            onClick = {
                                actionsLine = null
                                showActionsDialog = true
                            },
                            containerColor = Color.White.copy(alpha = 0.12f)
                        ) {
                            Text("Вставить LRC / Найти заново")
                        }
                    }
                }
                2 -> {
                    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Text(
                            text = "Инструментал",
                            style = MaterialTheme.typography.headlineMedium,
                            color = Color.White.copy(alpha = 0.72f)
                        )
                    }
                }
                3 -> {
                    val activeLyrics = lyrics
                    if (activeLyrics != null && activeLyrics.isSynced && activeLyrics.lines.isNotEmpty()) {
                        val effectiveTimeMs = (positionMs + IOS_LYRIC_DISPLAY_LEAD_MS - lyricOffsetMs).coerceAtLeast(0L)
                        val activeIndex = activeLyrics.findActiveLineIndex(effectiveTimeMs)
                        val listState = remember(trackId) { LazyListState() }
                        var manualUntilMs by remember(trackId) { mutableLongStateOf(0L) }
                        var manualScrollNonce by remember(trackId) { mutableIntStateOf(0) }

                        LaunchedEffect(listState.isScrollInProgress) {
                            if (listState.isScrollInProgress) {
                                manualUntilMs = System.currentTimeMillis() + MANUAL_SCROLL_RETURN_DELAY_MS
                                manualScrollNonce += 1
                            }
                        }

                        // iOS Controls.swift: return to active line 3.5s after user scrolls
                        LaunchedEffect(manualScrollNonce) {
                            if (manualScrollNonce == 0) return@LaunchedEffect
                            delay(MANUAL_SCROLL_RETURN_DELAY_MS)
                            if (activeIndex in activeLyrics.lines.indices) {
                                val target = (activeIndex - 2).coerceAtLeast(0)
                                if (reducedMotion) {
                                    listState.scrollToItem(target)
                                } else {
                                    listState.animateScrollToItem(target)
                                }
                            }
                        }

                        LaunchedEffect(trackId, activeIndex, reducedMotion) {
                            if (System.currentTimeMillis() >= manualUntilMs && activeIndex in activeLyrics.lines.indices) {
                                val target = (activeIndex - 2).coerceAtLeast(0)
                                if (reducedMotion) {
                                    listState.scrollToItem(target)
                                } else {
                                    listState.animateScrollToItem(target)
                                }
                            }
                        }

                        LazyColumn(
                            state = listState,
                            modifier = fadeMaskModifier.fillMaxSize(),
                            contentPadding = PaddingValues(vertical = 64.dp, horizontal = 8.dp),
                            verticalArrangement = Arrangement.spacedBy(22.dp)
                        ) {
                            itemsIndexed(
                                items = activeLyrics.lines,
                                key = { index, line -> "${index}_${line.startMs}" }
                            ) { index, line ->
                                NowPlayingLyricRow(
                                    line = line,
                                    isActive = index == activeIndex,
                                    reducedMotion = reducedMotion,
                                    onClick = {
                                        manualUntilMs = 0L
                                        onSeekTo((line.startMs + lyricOffsetMs).coerceAtLeast(0L))
                                    },
                                    onLongClick = {
                                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                        actionsLine = line
                                        showActionsDialog = true
                                    }
                                )
                            }
                        }
                    }
                }
                4 -> {
                    Column(
                        modifier = fadeMaskModifier
                            .fillMaxSize()
                            .verticalScroll(rememberScrollState())
                            .padding(horizontal = 8.dp, vertical = 48.dp)
                    ) {
                        Text(
                            text = lyrics?.plainText.orEmpty(),
                            style = MaterialTheme.typography.headlineSmall.copy(
                                fontSize = 21.sp,
                                lineHeight = 31.sp,
                                fontWeight = FontWeight.Bold
                            ),
                            color = Color.White.copy(alpha = 0.88f)
                        )
                    }
                }
                else -> {
                    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Text(
                            text = "Текст песни недоступен",
                            style = MaterialTheme.typography.titleMedium,
                            color = Color.White.copy(alpha = 0.50f),
                            textAlign = TextAlign.Center
                        )
                    }
                }
            }
        }

        // Top-right subtle timing / LRC actions pill (mirrors iOS contextMenu actions)
        val timingInteraction = remember { MutableInteractionSource() }
        Surface(
            onClick = {
                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                actionsLine = null
                showActionsDialog = true
            },
            interactionSource = timingInteraction,
            shape = CircleShape,
            color = if (lyricOffsetMs != 0L) VasyanColors.MintAccent.copy(alpha = 0.20f) else Color.White.copy(alpha = 0.12f),
            modifier = Modifier
                .align(Alignment.TopEnd)
                .padding(top = 6.dp, end = 4.dp)
                .pressScale(timingInteraction, targetScale = 0.92f)
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                Icon(
                    imageVector = Icons.Rounded.Tune,
                    contentDescription = "Синхронизация текста",
                    tint = if (lyricOffsetMs != 0L) VasyanColors.MintAccent else Color.White.copy(alpha = 0.86f),
                    modifier = Modifier.size(15.dp)
                )
                if (lyricOffsetMs != 0L) {
                    Text(
                        text = "%+.1f с".format(lyricOffsetMs / 1000f),
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            fontFeatureSettings = "tnum"
                        ),
                        color = VasyanColors.MintAccent
                    )
                }
            }
        }
    }

    if (showActionsDialog) {
        LyricActionsDialog(
            line = actionsLine,
            positionMs = positionMs,
            lyricOffsetMs = lyricOffsetMs,
            onSyncThisLineNow = { line ->
                onSetOffsetMs(positionMs + IOS_LYRIC_DISPLAY_LEAD_MS - line.startMs)
                showActionsDialog = false
            },
            onAdjustOffset = { delta ->
                onSetOffsetMs(lyricOffsetMs + delta)
            },
            onResetOffset = {
                onSetOffsetMs(0L)
            },
            onOpenLrcEditor = {
                showActionsDialog = false
                showLrcEditor = true
            },
            onReloadLyrics = {
                showActionsDialog = false
                onReloadLyrics()
            },
            onDismiss = { showActionsDialog = false }
        )
    }

    if (showLrcEditor) {
        PersonalLrcEditorDialog(
            onSave = { raw ->
                val ok = onSavePersonalLyrics(raw)
                if (ok) showLrcEditor = false
                ok
            },
            onDismiss = { showLrcEditor = false }
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun NowPlayingLyricRow(
    line: LyricLine,
    isActive: Boolean,
    reducedMotion: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit = {},
) {
    val springSpec = if (reducedMotion) snap<Float>() else VasyanMotion.iosSpring(durationSec = 0.18f)
    val colorSpec = if (reducedMotion) snap<Color>() else VasyanMotion.iosSpring(durationSec = 0.18f)
    val textColor by animateColorAsState(
        targetValue = if (isActive) Color.White else Color.White.copy(alpha = 0.50f),
        animationSpec = colorSpec,
        label = "lyricLineColor"
    )
    val lineScale by animateFloatAsState(
        targetValue = if (isActive || reducedMotion) 1.0f else 0.965f,
        animationSpec = springSpec,
        label = "lyricLineScale"
    )

    val displayText = if (line.isInstrumental && line.text.isBlank()) {
        "• • •"
    } else {
        line.text
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .graphicsLayer {
                scaleX = lineScale
                scaleY = lineScale
                transformOrigin = TransformOrigin(0f, 0.5f)
            }
            .clip(RoundedCornerShape(10.dp))
            .combinedClickable(
                onClick = onClick,
                onLongClick = onLongClick
            )
            .padding(horizontal = 6.dp, vertical = 4.dp)
    ) {
        Text(
            text = displayText,
            style = MaterialTheme.typography.headlineMedium.copy(
                fontSize = 23.sp,
                lineHeight = 31.sp,
                fontWeight = FontWeight.Bold
            ),
            color = textColor,
            softWrap = true
        )
        if (!line.subtitle.isNullOrBlank()) {
            Text(
                text = line.subtitle.orEmpty(),
                style = MaterialTheme.typography.bodyMedium,
                color = textColor.copy(alpha = 0.78f),
                softWrap = true,
                modifier = Modifier.padding(top = 3.dp)
            )
        }
    }
}

@Composable
private fun LyricActionsDialog(
    line: LyricLine?,
    positionMs: Long,
    lyricOffsetMs: Long,
    onSyncThisLineNow: (LyricLine) -> Unit,
    onAdjustOffset: (Long) -> Unit,
    onResetOffset: () -> Unit,
    onOpenLrcEditor: () -> Unit,
    onReloadLyrics: () -> Unit,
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
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        text = "Текст песни",
                        style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                        color = Color.White
                    )
                    if (lyricOffsetMs != 0L) {
                        Text(
                            text = "%+.1f с".format(lyricOffsetMs / 1000f),
                            style = MaterialTheme.typography.labelLarge.copy(fontFeatureSettings = "tnum"),
                            color = VasyanColors.MintAccent
                        )
                    }
                }

                if (line != null && line.startMs >= 0L) {
                    VasyanGlassPillButton(
                        onClick = { onSyncThisLineNow(line) },
                        containerColor = VasyanColors.MintAccent.copy(alpha = 0.18f),
                        contentColor = VasyanColors.MintAccent,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text("Эта строка звучит сейчас")
                    }
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    VasyanGlassPillButton(
                        onClick = { onAdjustOffset(-100L) },
                        containerColor = VasyanColors.Fill,
                        modifier = Modifier.weight(1f)
                    ) {
                        Text("−0,1 с")
                    }
                    VasyanGlassPillButton(
                        onClick = onResetOffset,
                        containerColor = VasyanColors.Fill,
                        modifier = Modifier.weight(1f)
                    ) {
                        Text("Сброс")
                    }
                    VasyanGlassPillButton(
                        onClick = { onAdjustOffset(100L) },
                        containerColor = VasyanColors.Fill,
                        modifier = Modifier.weight(1f)
                    ) {
                        Text("+0,1 с")
                    }
                }

                VasyanGlassPillButton(
                    onClick = onOpenLrcEditor,
                    containerColor = VasyanColors.Fill,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("Вставить текст с временем (LRC)")
                }

                VasyanGlassPillButton(
                    onClick = onReloadLyrics,
                    containerColor = VasyanColors.Fill,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("Найти заново")
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End
                ) {
                    VasyanGlassPillButton(
                        onClick = onDismiss,
                        containerColor = Color.Transparent
                    ) {
                        Text("Закрыть")
                    }
                }
            }
        }
    }
}

@Composable
private fun PersonalLrcEditorDialog(
    onSave: (String) -> Boolean,
    onDismiss: () -> Unit,
) {
    var draft by remember { mutableStateOf("") }
    var errorMsg by remember { mutableStateOf<String?>(null) }
    val isValid = remember(draft) {
        val parsed = LyricsParser.parse(draft, LyricsFormat.LRC)
        parsed.isSynced && parsed.lines.size >= 2
    }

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
                    text = "Текст песни (LRC)",
                    style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                    color = Color.White
                )
                Text(
                    text = "Добавь минимум две строки вида [00:12.50] Текст",
                    style = MaterialTheme.typography.bodySmall,
                    color = VasyanColors.TextSecondary,
                    softWrap = true
                )
                OutlinedTextField(
                    value = draft,
                    onValueChange = {
                        draft = it
                        errorMsg = null
                    },
                    placeholder = { Text("[00:12.50] Первая строка\n[00:16.00] Вторая строка") },
                    minLines = 6,
                    maxLines = 10,
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedTextColor = Color.White,
                        unfocusedTextColor = Color.White,
                        focusedContainerColor = VasyanColors.Fill,
                        unfocusedContainerColor = VasyanColors.Fill,
                        focusedBorderColor = VasyanColors.MintAccent,
                        unfocusedBorderColor = Color.Transparent
                    ),
                    modifier = Modifier.fillMaxWidth()
                )
                if (errorMsg != null) {
                    Text(
                        text = errorMsg.orEmpty(),
                        style = MaterialTheme.typography.bodySmall,
                        color = VasyanColors.AccentWarning
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End
                ) {
                    VasyanGlassPillButton(
                        onClick = onDismiss,
                        containerColor = VasyanColors.Fill
                    ) {
                        Text("Отмена")
                    }
                    Spacer(modifier = Modifier.width(8.dp))
                    VasyanGlassPillButton(
                        onClick = {
                            if (!isValid || !onSave(draft)) {
                                errorMsg = "Нужно минимум 2 строки с метками времени [mm:ss.xx]"
                            }
                        },
                        containerColor = if (isValid) Color.White else Color.White.copy(alpha = 0.25f),
                        contentColor = VasyanColors.AmbientBase
                    ) {
                        Text("Сохранить")
                    }
                }
            }
        }
    }
}
