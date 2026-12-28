package app.vasyan.android.ui.components

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.snap
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import app.vasyan.android.BuildConfig
import app.vasyan.android.VasyanApplication
import app.vasyan.android.core.AppUpdateChecker
import app.vasyan.android.core.AppUpdateInfo
import app.vasyan.android.core.AppUpdateState
import app.vasyan.android.core.RustCoreBridge
import app.vasyan.android.playback.PlaybackPreferences
import app.vasyan.android.playback.PreferredPlatform
import app.vasyan.android.playback.UsbAudioStatus
import app.vasyan.android.playback.UsbUac2UiState
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.VasyanShapes
import app.vasyan.android.ui.theme.rememberReducedMotion
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import vasyan.core.ffi.FfiYouTubeDeviceCode
import vasyan.core.ffi.FfiYouTubePollStatus

@Composable
fun PlaybackSettingsDialog(
    preferences: PlaybackPreferences,
    downloadedCount: Int,
    onTogglePriority: (Boolean) -> Unit,
    onSelectPlatform: (PreferredPlatform) -> Unit,
    onRedownloadAndClearCache: () -> Unit,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val appContainer = remember(context) { (context.applicationContext as? VasyanApplication)?.container }
    val usbStatus = appContainer?.usbBitPerfectManager?.status?.collectAsState()?.value ?: UsbAudioStatus(
        enabled = preferences.usbBitPerfectEnabled,
    )
    val uac2State = appContainer?.usbUac2Controller?.state?.collectAsState()?.value ?: UsbUac2UiState(
        volume = preferences.usbHardwareVolume,
    )
    val scope = rememberCoroutineScope()
    val reducedMotion = rememberReducedMotion()
    val rustReady = remember { RustCoreBridge.isAvailable }
    var ytConnected by remember { mutableStateOf(RustCoreBridge.isYouTubeConnected()) }
    var ytLoading by remember { mutableStateOf(false) }
    var ytDeviceCode by remember { mutableStateOf<FfiYouTubeDeviceCode?>(null) }
    var ytStatusMessage by remember { mutableStateOf<String?>(null) }
    var ymSavedAccount by remember { mutableStateOf(RustCoreBridge.getYandexSavedAccount()) }
    var ymConnected by remember { mutableStateOf(ymSavedAccount != null || RustCoreBridge.isYandexConnected()) }
    var ymTokenInput by remember { mutableStateOf("") }
    var ymLoading by remember { mutableStateOf(false) }
    var ymStatusMessage by remember { mutableStateOf<String?>(null) }
    var updateState by remember { mutableStateOf<AppUpdateState>(AppUpdateState.Idle) }

    LaunchedEffect(ytDeviceCode) {
        val code = ytDeviceCode ?: return@LaunchedEffect
        var waitSec = code.interval.toLong().coerceAtLeast(4L)
        while (ytDeviceCode === code) {
            delay(waitSec * 1000L)
            val poll = runCatching { RustCoreBridge.pollYouTubeToken(code) }.getOrNull()
            when (poll) {
                is FfiYouTubePollStatus.Authorized -> {
                    ytConnected = true
                    ytDeviceCode = null
                    ytStatusMessage = "YouTube TV подключён"
                    break
                }
                is FfiYouTubePollStatus.SlowDown -> {
                    waitSec = (waitSec + 3L).coerceAtMost(15L)
                }
                is FfiYouTubePollStatus.Expired -> {
                    ytDeviceCode = null
                    ytStatusMessage = "Код истёк: ${poll.reason}"
                    break
                }
                is FfiYouTubePollStatus.Pending, null -> Unit
            }
        }
    }

    Dialog(onDismissRequest = onDismiss) {
        VasyanPanel(
            shape = VasyanShapes.Panel,
            containerColor = VasyanColors.BgPanel,
            borderColor = Color.Transparent,
            modifier = Modifier
                .fillMaxWidth()
                .animateContentSize(
                    animationSpec = if (reducedMotion) snap() else VasyanMotion.appleDefaultSpring()
                )
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp)
            ) {
                Text(
                    text = "Настройки",
                    style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                    color = VasyanColors.TextPrimary
                )

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                        Text(
                            text = "Приоритет платформы",
                            style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.SemiBold),
                            color = VasyanColors.TextPrimary
                        )
                        Text(
                            text = if (preferences.hasPlatformPriority) {
                                "Сначала выбранная платформа, затем запасная"
                            } else {
                                "Авто: кто быстрее ответит (YouTube или SoundCloud)"
                            },
                            style = MaterialTheme.typography.bodySmall,
                            color = VasyanColors.TextSecondary
                        )
                    }
                    Switch(
                        checked = preferences.hasPlatformPriority,
                        onCheckedChange = onTogglePriority,
                        colors = SwitchDefaults.colors(
                            checkedThumbColor = VasyanColors.BtnPrimaryText,
                            checkedTrackColor = VasyanColors.BtnPrimaryBg,
                            uncheckedThumbColor = VasyanColors.TextSecondary,
                            uncheckedTrackColor = VasyanColors.FillStrong,
                            uncheckedBorderColor = Color.Transparent
                        )
                    )
                }

                AnimatedVisibility(
                    visible = preferences.hasPlatformPriority,
                    enter = fadeIn(if (reducedMotion) snap() else VasyanMotion.easeOutTween(VasyanMotion.DURATION_FAST)) +
                        expandVertically(if (reducedMotion) snap() else VasyanMotion.appleDefaultSpring()),
                    exit = fadeOut(if (reducedMotion) snap() else VasyanMotion.easeOutTween(VasyanMotion.DURATION_FAST)) +
                        shrinkVertically(if (reducedMotion) snap() else VasyanMotion.appleDefaultSpring()),
                ) {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            text = "Предпочитаемая платформа",
                            style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.Medium),
                            color = VasyanColors.TextSecondary
                        )
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            PreferredPlatform.entries.forEach { platform ->
                                val selected = preferences.preferredPlatform == platform
                                Surface(
                                    onClick = { onSelectPlatform(platform) },
                                    shape = VasyanShapes.Pill,
                                    color = if (selected) VasyanColors.BtnPrimaryBg else VasyanColors.Fill,
                                    modifier = Modifier.weight(1f)
                                ) {
                                    Box(
                                        modifier = Modifier.padding(vertical = 10.dp),
                                        contentAlignment = Alignment.Center
                                    ) {
                                        Text(
                                            text = platform.label,
                                            style = MaterialTheme.typography.labelMedium.copy(
                                                fontWeight = FontWeight.SemiBold
                                            ),
                                            maxLines = 1,
                                            color = if (selected) VasyanColors.BtnPrimaryText else VasyanColors.TextPrimary
                                        )
                                    }
                                }
                            }
                        }
                    }
                }

                Surface(
                    shape = VasyanShapes.Panel,
                    color = VasyanColors.Fill,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                                Text(
                                    text = "Прямой USB-драйвер (UAC2)",
                                    style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                                    color = VasyanColors.TextPrimary,
                                    softWrap = true
                                )
                                Text(
                                    text = if (uac2State.isUac2DeviceConnected) {
                                        uac2State.statusSummary
                                    } else {
                                        "Обходит AudioFlinger и ресемплинг One UI напрямую через usbdevfs"
                                    },
                                    style = MaterialTheme.typography.bodySmall,
                                    color = if (uac2State.isActive && uac2State.isPlaying) {
                                        VasyanColors.TextPrimary
                                    } else {
                                        VasyanColors.TextSecondary
                                    },
                                    softWrap = true
                                )
                            }
                            Switch(
                                checked = preferences.usbDirectUac2Enabled,
                                onCheckedChange = { enabled ->
                                    appContainer?.playbackPreferencesStore?.setUsbDirectUac2Enabled(enabled)
                                    if (!enabled) {
                                        appContainer?.usbUac2Controller?.stopAndRelease()
                                    } else {
                                        appContainer?.usbUac2Controller?.refreshDeviceState()
                                    }
                                },
                                colors = SwitchDefaults.colors(
                                    checkedThumbColor = VasyanColors.BtnPrimaryText,
                                    checkedTrackColor = VasyanColors.BtnPrimaryBg,
                                    uncheckedThumbColor = VasyanColors.TextSecondary,
                                    uncheckedTrackColor = VasyanColors.FillStrong,
                                    uncheckedBorderColor = Color.Transparent
                                )
                            )
                        }
                        val dacName = uac2State.deviceName ?: usbStatus.connectedDeviceName
                        val dacVidPid = uac2State.vidPid ?: usbStatus.usbVidPid
                        if (dacName != null) {
                            val vidSuffix = dacVidPid?.let { " ($it)" }.orEmpty()
                            Text(
                                text = "Устройство: $dacName$vidSuffix",
                                style = MaterialTheme.typography.bodySmall,
                                color = VasyanColors.TextSecondary,
                                softWrap = true
                            )
                        }
                        uac2State.supportedRatesSummary?.let { rates ->
                            Text(
                                text = "Частоты ЦАП: $rates",
                                style = MaterialTheme.typography.bodySmall,
                                color = VasyanColors.TextSecondary,
                                softWrap = true
                            )
                        }
                        if (usbStatus.inputFormatSummary != null || usbStatus.outputFormatSummary != null) {
                            val parts = buildList {
                                usbStatus.inputFormatSummary?.let { add("Вход: $it") }
                                usbStatus.outputFormatSummary?.let { add("Выход AudioTrack: $it") }
                            }.joinToString(" · ")
                            Text(
                                text = parts,
                                style = MaterialTheme.typography.bodySmall,
                                color = VasyanColors.TextSecondary,
                                softWrap = true
                            )
                        }
                        if (uac2State.isUac2DeviceConnected && !uac2State.hasPermission) {
                            Button(
                                onClick = { appContainer?.usbUac2Controller?.requestPermission() },
                                shape = VasyanShapes.Pill,
                                colors = ButtonDefaults.buttonColors(
                                    containerColor = VasyanColors.BtnPrimaryBg,
                                    contentColor = VasyanColors.BtnPrimaryText
                                ),
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                Text(
                                    text = "Выдать доступ к USB-ЦАП",
                                    style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold)
                                )
                            }
                        } else if (preferences.usbDirectUac2Enabled && uac2State.isUac2DeviceConnected && uac2State.hasPermission) {
                            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text(
                                    text = if (uac2State.hasHardwareVolume) {
                                        "Громкость ЦАП (аппаратная): ${(uac2State.volume * 100).toInt()}%"
                                    } else {
                                        "Громкость USB: ${(uac2State.volume * 100).toInt()}%"
                                    },
                                    style = MaterialTheme.typography.bodySmall,
                                    color = VasyanColors.TextSecondary,
                                    softWrap = true
                                )
                                Slider(
                                    value = uac2State.volume,
                                    onValueChange = { vol ->
                                        appContainer?.usbUac2Controller?.setVolume(vol)
                                    },
                                    colors = SliderDefaults.colors(
                                        thumbColor = VasyanColors.BtnPrimaryBg,
                                        activeTrackColor = VasyanColors.BtnPrimaryBg,
                                        inactiveTrackColor = VasyanColors.FillStrong
                                    )
                                )
                            }
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(top = 4.dp),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Column(
                                    modifier = Modifier
                                        .weight(1f)
                                        .padding(end = 12.dp),
                                    verticalArrangement = Arrangement.spacedBy(2.dp)
                                ) {
                                    Text(
                                        text = "Записывать USB-дамп (WAV)",
                                        style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.Medium),
                                        color = VasyanColors.TextPrimary,
                                        softWrap = true
                                    )
                                    Text(
                                        text = if (preferences.usbCaptureWavEnabled) {
                                            "Запись включена · cache/uac2_stream/uac2_usb_tap.wav"
                                        } else {
                                            "Сохраняет сырой PCM перед USB для проверки в DeltaWave"
                                        },
                                        style = MaterialTheme.typography.bodySmall,
                                        color = VasyanColors.TextSecondary,
                                        softWrap = true
                                    )
                                }
                                Switch(
                                    checked = preferences.usbCaptureWavEnabled,
                                    onCheckedChange = { enabled ->
                                        appContainer?.usbUac2Controller?.setCaptureWavEnabled(enabled)
                                    },
                                    colors = SwitchDefaults.colors(
                                        checkedThumbColor = VasyanColors.BtnPrimaryText,
                                        checkedTrackColor = VasyanColors.BtnPrimaryBg,
                                        uncheckedThumbColor = VasyanColors.TextSecondary,
                                        uncheckedTrackColor = VasyanColors.FillStrong,
                                        uncheckedBorderColor = Color.Transparent
                                    )
                                )
                            }
                        }
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.End
                        ) {
                            TextButton(
                                onClick = {
                                    appContainer?.usbBitPerfectManager?.refresh()
                                    appContainer?.usbUac2Controller?.refreshDeviceState()
                                }
                            ) {
                                Text("Обновить статус USB", color = VasyanColors.TextSecondary)
                            }
                        }
                    }
                }

                if (rustReady) {
                    Surface(
                        shape = VasyanShapes.Panel,
                        color = VasyanColors.Fill,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Text(
                                    text = "Яндекс Музыка (FLAC)",
                                    style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                                    color = VasyanColors.TextPrimary
                                )
                                Text(
                                    text = if (ymConnected) {
                                        val acc = ymSavedAccount
                                        when {
                                            acc != null && acc.hasPlus -> "${acc.login} · Плюс"
                                            acc != null -> acc.login
                                            else -> "Подключена"
                                        }
                                    } else {
                                        "Не подключена"
                                    },
                                    style = MaterialTheme.typography.labelMedium,
                                    color = if (ymConnected) VasyanColors.TextPrimary else VasyanColors.TextSecondary,
                                    softWrap = true
                                )
                            }
                            Text(
                                text = "Стриминг треков в lossless FLAC (при наличии Плюса). Токен хранится только локально.",
                                style = MaterialTheme.typography.bodySmall,
                                color = VasyanColors.TextSecondary,
                                softWrap = true
                            )
                            if (ymConnected) {
                                Button(
                                    onClick = {
                                        RustCoreBridge.disconnectYandex()
                                        RustCoreBridge.getStreamResolver(BuildConfig.VASYAN_API_BASE_URL)?.clearCache()
                                        ymConnected = false
                                        ymSavedAccount = null
                                        ymStatusMessage = "Яндекс Музыка отключена"
                                        if (preferences.preferredPlatform == PreferredPlatform.YANDEX) {
                                            onSelectPlatform(PreferredPlatform.YOUTUBE)
                                        }
                                    },
                                    shape = VasyanShapes.Pill,
                                    colors = ButtonDefaults.buttonColors(
                                        containerColor = VasyanColors.FillHover,
                                        contentColor = VasyanColors.TextPrimary
                                    ),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Text(
                                        text = "Отключить Яндекс Музыку",
                                        style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold)
                                    )
                                }
                            } else {
                                TextField(
                                    value = ymTokenInput,
                                    onValueChange = { ymTokenInput = it },
                                    singleLine = true,
                                    visualTransformation = PasswordVisualTransformation(),
                                    placeholder = {
                                        Text(
                                            text = "Токен или ссылка редиректа",
                                            style = MaterialTheme.typography.bodySmall,
                                            color = VasyanColors.TextSecondary
                                        )
                                    },
                                    shape = VasyanShapes.Control,
                                    colors = TextFieldDefaults.colors(
                                        focusedContainerColor = VasyanColors.FillHover,
                                        unfocusedContainerColor = VasyanColors.FillHover,
                                        focusedTextColor = VasyanColors.TextPrimary,
                                        unfocusedTextColor = VasyanColors.TextPrimary,
                                        cursorColor = VasyanColors.TextPrimary,
                                        focusedIndicatorColor = Color.Transparent,
                                        unfocusedIndicatorColor = Color.Transparent,
                                        disabledIndicatorColor = Color.Transparent
                                    ),
                                    modifier = Modifier.fillMaxWidth()
                                )
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                                ) {
                                    Button(
                                        enabled = !ymLoading,
                                        onClick = {
                                            val raw = ymTokenInput.trim()
                                            if (raw.isEmpty()) {
                                                ymStatusMessage = "Вставьте OAuth-токен или ссылку редиректа"
                                                return@Button
                                            }
                                            ymLoading = true
                                            ymStatusMessage = "Проверяем токен…"
                                            scope.launch {
                                                val res = runCatching { RustCoreBridge.connectYandexToken(raw) }
                                                ymLoading = false
                                                val status = res.getOrNull()
                                                if (status != null) {
                                                    ymConnected = true
                                                    ymSavedAccount = status
                                                    ymTokenInput = ""
                                                    ymStatusMessage = "Яндекс Музыка подключена"
                                                    RustCoreBridge.getStreamResolver(BuildConfig.VASYAN_API_BASE_URL)?.clearCache()
                                                } else {
                                                    ymStatusMessage = res.exceptionOrNull()?.message ?: "Не удалось подключить токен"
                                                }
                                            }
                                        },
                                        shape = VasyanShapes.Pill,
                                        colors = ButtonDefaults.buttonColors(
                                            containerColor = VasyanColors.BtnPrimaryBg,
                                            contentColor = VasyanColors.BtnPrimaryText
                                        ),
                                        modifier = Modifier.weight(1f)
                                    ) {
                                        Text(
                                            text = if (ymLoading) "Проверка…" else "Подключить",
                                            style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.SemiBold)
                                        )
                                    }
                                    TextButton(
                                        onClick = {
                                            val intent = Intent(
                                                Intent.ACTION_VIEW,
                                                Uri.parse("https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d")
                                            )
                                            runCatching { context.startActivity(intent) }
                                        }
                                    ) {
                                        Text("Токен", color = VasyanColors.TextSecondary)
                                    }
                                }
                            }
                            ymStatusMessage?.let { msg ->
                                Text(
                                    text = msg,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = VasyanColors.TextSecondary,
                                    softWrap = true
                                )
                            }
                        }
                    }

                    Surface(
                        shape = VasyanShapes.Panel,
                        color = VasyanColors.Fill,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Text(
                                    text = "YouTube TV (OAuth)",
                                    style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                                    color = VasyanColors.TextPrimary
                                )
                                Text(
                                    text = if (ytConnected) "Подключён" else "Не подключён",
                                    style = MaterialTheme.typography.labelMedium,
                                    color = if (ytConnected) VasyanColors.TextPrimary else VasyanColors.TextSecondary
                                )
                            }
                            Text(
                                text = "Снимает ошибки 403 на YouTube и не даёт трекам падать в SoundCloud",
                                style = MaterialTheme.typography.bodySmall,
                                color = VasyanColors.TextSecondary,
                                softWrap = true
                            )
                            val activeCode = ytDeviceCode
                            if (activeCode != null) {
                                Text(
                                    text = activeCode.userCode,
                                    style = MaterialTheme.typography.headlineSmall.copy(
                                        fontWeight = FontWeight.Bold,
                                        fontFamily = FontFamily.Monospace,
                                        letterSpacing = 2.sp
                                    ),
                                    color = VasyanColors.TextPrimary
                                )
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                                ) {
                                    Button(
                                        onClick = {
                                            val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                                            cm?.setPrimaryClip(ClipData.newPlainText("YouTube TV Code", activeCode.userCode))
                                            val intent = Intent(Intent.ACTION_VIEW, Uri.parse(activeCode.verificationUrl))
                                            runCatching { context.startActivity(intent) }
                                        },
                                        shape = VasyanShapes.Pill,
                                        colors = ButtonDefaults.buttonColors(
                                            containerColor = VasyanColors.BtnPrimaryBg,
                                            contentColor = VasyanColors.BtnPrimaryText
                                        ),
                                        modifier = Modifier.weight(1f)
                                    ) {
                                        Text(
                                            text = "Скопировать и открыть",
                                            style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.SemiBold)
                                        )
                                    }
                                    TextButton(onClick = { ytDeviceCode = null }) {
                                        Text("Отмена", color = VasyanColors.TextSecondary)
                                    }
                                }
                            } else if (ytConnected) {
                                Button(
                                    onClick = {
                                        RustCoreBridge.disconnectYouTube()
                                        ytConnected = false
                                        ytStatusMessage = "YouTube TV отключён"
                                    },
                                    shape = VasyanShapes.Pill,
                                    colors = ButtonDefaults.buttonColors(
                                        containerColor = VasyanColors.FillHover,
                                        contentColor = VasyanColors.TextPrimary
                                    ),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Text(
                                        text = "Отключить YouTube TV",
                                        style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold)
                                    )
                                }
                            } else {
                                Button(
                                    enabled = !ytLoading,
                                    onClick = {
                                        ytLoading = true
                                        ytStatusMessage = null
                                        scope.launch {
                                            val res = runCatching { RustCoreBridge.startYouTubeDeviceFlow() }
                                            ytLoading = false
                                            val info = res.getOrNull()
                                            if (info != null) {
                                                ytDeviceCode = info
                                            } else {
                                                ytStatusMessage = res.exceptionOrNull()?.message ?: "Не удалось получить код"
                                            }
                                        }
                                    },
                                    shape = VasyanShapes.Pill,
                                    colors = ButtonDefaults.buttonColors(
                                        containerColor = VasyanColors.BtnPrimaryBg,
                                        contentColor = VasyanColors.BtnPrimaryText
                                    ),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Text(
                                        text = if (ytLoading) "Запрос кода..." else "Войти в YouTube TV",
                                        style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold)
                                    )
                                }
                            }
                            ytStatusMessage?.let { msg ->
                                Text(
                                    text = msg,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = VasyanColors.TextSecondary,
                                    softWrap = true
                                )
                            }
                        }
                    }
                }

                Surface(
                    shape = VasyanShapes.Panel,
                    color = VasyanColors.Fill,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text(
                                text = "Обновления",
                                style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                                color = VasyanColors.TextPrimary
                            )
                            Text(
                                text = "v${BuildConfig.VERSION_NAME}",
                                style = MaterialTheme.typography.labelMedium,
                                color = VasyanColors.TextSecondary
                            )
                        }
                        when (val st = updateState) {
                            is AppUpdateState.Idle -> {
                                Button(
                                    onClick = {
                                        updateState = AppUpdateState.Checking
                                        scope.launch {
                                            updateState = AppUpdateChecker.checkForUpdate()
                                        }
                                    },
                                    shape = VasyanShapes.Pill,
                                    colors = ButtonDefaults.buttonColors(
                                        containerColor = VasyanColors.FillHover,
                                        contentColor = VasyanColors.TextPrimary
                                    ),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Text(
                                        text = "Проверить обновления с GitHub",
                                        style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold)
                                    )
                                }
                            }
                            is AppUpdateState.Checking -> {
                                Text(
                                    text = "Проверяем GitHub Releases…",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = VasyanColors.TextSecondary
                                )
                            }
                            is AppUpdateState.UpToDate -> {
                                Text(
                                    text = "Установлена последняя версия (v${st.currentVersion})",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = VasyanColors.TextSecondary,
                                    softWrap = true
                                )
                                TextButton(
                                    onClick = {
                                        updateState = AppUpdateState.Checking
                                        scope.launch {
                                            updateState = AppUpdateChecker.checkForUpdate()
                                        }
                                    }
                                ) {
                                    Text("Проверить ещё раз", color = VasyanColors.TextSecondary)
                                }
                            }
                            is AppUpdateState.Available -> {
                                Text(
                                    text = "Доступна новая версия v${st.info.version}",
                                    style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                                    color = VasyanColors.TextPrimary,
                                    softWrap = true
                                )
                                Button(
                                    onClick = {
                                        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(st.info.downloadUrl))
                                        runCatching { context.startActivity(intent) }
                                    },
                                    shape = VasyanShapes.Pill,
                                    colors = ButtonDefaults.buttonColors(
                                        containerColor = VasyanColors.BtnPrimaryBg,
                                        contentColor = VasyanColors.BtnPrimaryText
                                    ),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Text(
                                        text = "Скачать APK (v${st.info.version})",
                                        style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold)
                                    )
                                }
                            }
                            is AppUpdateState.Error -> {
                                Text(
                                    text = "Ошибка проверки: ${st.message}",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = VasyanColors.TextSecondary,
                                    softWrap = true
                                )
                                TextButton(
                                    onClick = {
                                        updateState = AppUpdateState.Checking
                                        scope.launch {
                                            updateState = AppUpdateChecker.checkForUpdate()
                                        }
                                    }
                                ) {
                                    Text("Повторить", color = VasyanColors.TextPrimary)
                                }
                            }
                        }
                    }
                }

                Button(
                    onClick = onRedownloadAndClearCache,
                    shape = VasyanShapes.Pill,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = VasyanColors.FillHover,
                        contentColor = VasyanColors.TextPrimary
                    ),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = if (downloadedCount > 0) {
                            "Перекачать загрузки ($downloadedCount) и очистить кэш"
                        } else {
                            "Очистить кэш потоков"
                        },
                        style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold)
                    )
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End
                ) {
                    TextButton(onClick = onDismiss) {
                        Text("Готово", color = VasyanColors.TextSecondary)
                    }
                }
            }
        }
    }
}

@Composable
fun UpdateAvailableDialog(
    info: AppUpdateInfo,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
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
                    text = "Доступно обновление v${info.version}",
                    style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                    color = VasyanColors.TextPrimary,
                    softWrap = true
                )
                Text(
                    text = "Текущая версия: v${BuildConfig.VERSION_NAME}",
                    style = MaterialTheme.typography.bodySmall,
                    color = VasyanColors.TextSecondary
                )
                if (info.notes.isNotBlank()) {
                    Text(
                        text = info.notes.take(400),
                        style = MaterialTheme.typography.bodySmall,
                        color = VasyanColors.TextSecondary,
                        softWrap = true
                    )
                }
                Button(
                    onClick = {
                        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(info.downloadUrl))
                        runCatching { context.startActivity(intent) }
                        onDismiss()
                    },
                    shape = VasyanShapes.Pill,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = VasyanColors.BtnPrimaryBg,
                        contentColor = VasyanColors.BtnPrimaryText
                    ),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = "Скачать APK",
                        style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold)
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End
                ) {
                    TextButton(onClick = onDismiss) {
                        Text("Позже", color = VasyanColors.TextSecondary)
                    }
                }
            }
        }
    }
}
