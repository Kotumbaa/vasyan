package app.vasyan.android.playback

import android.content.Context
import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.media.AudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioMixerAttributes
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.annotation.RequiresApi
import java.util.Locale
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

data class UsbAudioStatus(
    val isApiSupported: Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE,
    val enabled: Boolean = true,
    val connectedDeviceName: String? = null,
    val usbVidPid: String? = null,
    val supportedBitPerfectCount: Int = 0,
    val supportedBitPerfectSummary: String? = null,
    val inputFormatSummary: String? = null,
    val outputFormatSummary: String? = null,
    val isBitPerfectActive: Boolean = false,
    val statusSummary: String = "USB-ЦАП не подключён",
)

internal data class BitPerfectCandidate(
    val sampleRate: Int,
    val encoding: Int,
    val channelMask: Int,
)

private fun encodingRank(encoding: Int): Int = when (encoding) {
    AudioFormat.ENCODING_PCM_32BIT -> 4
    AudioFormat.ENCODING_PCM_24BIT_PACKED -> 3
    AudioFormat.ENCODING_PCM_16BIT -> 2
    AudioFormat.ENCODING_PCM_FLOAT -> 1
    else -> 0
}

internal fun pickBestBitPerfectCandidate(
    candidates: List<BitPerfectCandidate>,
    targetSampleRate: Int,
    targetEncoding: Int,
): BitPerfectCandidate? {
    if (candidates.isEmpty()) return null
    val desiredRate = if (targetSampleRate > 0) targetSampleRate else 44_100
    val desiredEncoding = if (targetEncoding > 0 && targetEncoding != AudioFormat.ENCODING_INVALID) {
        targetEncoding
    } else {
        AudioFormat.ENCODING_PCM_24BIT_PACKED
    }

    val chosenRate = when {
        candidates.any { it.sampleRate == desiredRate } -> desiredRate
        else -> {
            val higher = candidates.filter { it.sampleRate > desiredRate }.minOfOrNull { it.sampleRate }
            higher ?: candidates.maxOf { it.sampleRate }
        }
    }

    val rateMatches = candidates.filter { it.sampleRate == chosenRate }
    val stereoMatches = rateMatches.filter { it.channelMask == AudioFormat.CHANNEL_OUT_STEREO }
    val pool = stereoMatches.ifEmpty { rateMatches }

    return pool.firstOrNull { it.encoding == desiredEncoding }
        ?: pool.maxByOrNull { encodingRank(it.encoding) }
}

internal fun formatSampleRateKhz(sampleRateHz: Int): String {
    if (sampleRateHz <= 0) return "—"
    return if (sampleRateHz % 1000 == 0) {
        "${sampleRateHz / 1000} кГц"
    } else {
        val khz = sampleRateHz / 1000.0
        val formatted = String.format(Locale.US, "%.1f", khz).trimEnd('0').trimEnd('.')
        "$formatted кГц"
    }
}

internal fun formatPcmEncoding(encoding: Int): String = when (encoding) {
    AudioFormat.ENCODING_PCM_16BIT -> "16-bit"
    AudioFormat.ENCODING_PCM_24BIT_PACKED -> "24-bit"
    AudioFormat.ENCODING_PCM_32BIT -> "32-bit"
    AudioFormat.ENCODING_PCM_FLOAT -> "32-bit float"
    AudioFormat.ENCODING_PCM_8BIT -> "8-bit"
    AudioFormat.ENCODING_DEFAULT -> "default"
    AudioFormat.ENCODING_INVALID -> "—"
    else -> "enc=$encoding"
}

class UsbBitPerfectManager(context: Context) {
    private val appContext = context.applicationContext
    private val audioManager = appContext.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    private val usbManager = appContext.getSystemService(Context.USB_SERVICE) as? UsbManager
    private val mainHandler = Handler(Looper.getMainLooper())

    private val mediaAudioAttributes: AudioAttributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
        .build()

    private val _status = MutableStateFlow(UsbAudioStatus())
    val status: StateFlow<UsbAudioStatus> = _status.asStateFlow()

    @Volatile
    private var enabled: Boolean = true
    @Volatile
    private var started: Boolean = false
    @Volatile
    private var trackSampleRate: Int = 0
    @Volatile
    private var trackChannelCount: Int = 0
    @Volatile
    private var trackPcmEncoding: Int = AudioFormat.ENCODING_INVALID
    @Volatile
    private var trackMimeType: String? = null
    @Volatile
    private var outputSampleRate: Int = 0
    @Volatile
    private var outputEncoding: Int = AudioFormat.ENCODING_INVALID
    @Volatile
    private var outputOffload: Boolean = false

    private val deviceCallback = object : AudioDeviceCallback() {
        override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>?) {
            if (addedDevices?.any { it.isUsbOutput() } == true) {
                Log.i(TAG, "USB audio output attached")
                refresh()
            }
        }

        override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>?) {
            if (removedDevices?.any { it.isUsbOutput() } == true) {
                Log.i(TAG, "USB audio output detached")
                refresh()
            }
        }
    }

    fun start() {
        if (started) return
        started = true
        audioManager.registerAudioDeviceCallback(deviceCallback, mainHandler)
        refresh()
    }

    fun stop() {
        if (!started) return
        started = false
        runCatching { audioManager.unregisterAudioDeviceCallback(deviceCallback) }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            findUsbOutputDevice()?.let { device ->
                clearPreferredApi34(device)
            }
        }
    }

    fun setEnabled(newEnabled: Boolean) {
        if (enabled == newEnabled && started) {
            refresh()
            return
        }
        enabled = newEnabled
        refresh()
    }

    fun onTrackAudioFormat(
        sampleRate: Int,
        channelCount: Int,
        pcmEncoding: Int,
        mimeType: String?,
    ) {
        val changed = sampleRate != trackSampleRate || pcmEncoding != trackPcmEncoding || mimeType != trackMimeType
        trackSampleRate = sampleRate
        trackChannelCount = channelCount
        trackPcmEncoding = pcmEncoding
        trackMimeType = mimeType
        if (changed) {
            Log.i(
                TAG,
                "Track input format: mime=$mimeType rate=$sampleRate ch=$channelCount enc=${formatPcmEncoding(pcmEncoding)}",
            )
            refresh()
        }
    }

    fun onAudioTrackOpened(sampleRate: Int, encoding: Int, offload: Boolean) {
        outputSampleRate = sampleRate
        outputEncoding = encoding
        outputOffload = offload
        Log.i(
            TAG,
            "AudioTrack opened: rate=$sampleRate enc=${formatPcmEncoding(encoding)} offload=$offload",
        )
        refresh()
    }

    fun refresh() {
        val isApiSupported = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE
        val usbOut = findUsbOutputDevice()
        val usbMeta = findUsbAudioMetadata()
        val inputSummary = buildInputFormatSummary()
        val outputSummary = buildOutputFormatSummary()

        if (usbOut == null) {
            _status.value = UsbAudioStatus(
                isApiSupported = isApiSupported,
                enabled = enabled,
                connectedDeviceName = null,
                usbVidPid = null,
                supportedBitPerfectCount = 0,
                supportedBitPerfectSummary = null,
                inputFormatSummary = inputSummary,
                outputFormatSummary = outputSummary,
                isBitPerfectActive = false,
                statusSummary = "USB-ЦАП не подключён",
            )
            return
        }

        val displayName = usbMeta?.first
            ?: usbOut.productName?.toString()?.takeIf { it.isNotBlank() }
            ?: "USB-аудиоустройство"
        val vidPid = usbMeta?.second

        if (!isApiSupported) {
            _status.value = UsbAudioStatus(
                isApiSupported = false,
                enabled = enabled,
                connectedDeviceName = displayName,
                usbVidPid = vidPid,
                supportedBitPerfectCount = 0,
                supportedBitPerfectSummary = null,
                inputFormatSummary = inputSummary,
                outputFormatSummary = outputSummary,
                isBitPerfectActive = false,
                statusSummary = "Требуется Android 14+ для MIXER_BEHAVIOR_BIT_PERFECT",
            )
            return
        }

        val api34Result = applyOrQueryApi34(usbOut)
        _status.value = UsbAudioStatus(
            isApiSupported = true,
            enabled = enabled,
            connectedDeviceName = displayName,
            usbVidPid = vidPid,
            supportedBitPerfectCount = api34Result.supportedCount,
            supportedBitPerfectSummary = api34Result.supportedSummary,
            inputFormatSummary = inputSummary,
            outputFormatSummary = outputSummary,
            isBitPerfectActive = api34Result.active,
            statusSummary = api34Result.summary,
        )
    }

    private data class Api34Result(
        val supportedCount: Int,
        val supportedSummary: String?,
        val active: Boolean,
        val summary: String,
    )

    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private fun applyOrQueryApi34(device: AudioDeviceInfo): Api34Result {
        val allAttrs = runCatching { audioManager.getSupportedMixerAttributes(device) }
            .onFailure { Log.w(TAG, "getSupportedMixerAttributes failed: ${it.message}") }
            .getOrDefault(emptyList())

        val bpAttrs = allAttrs.filter { it.mixerBehavior == AudioMixerAttributes.MIXER_BEHAVIOR_BIT_PERFECT }
        Log.i(
            TAG,
            "USB device=${device.productName} type=${device.type} supportedMixerAttrs=${allAttrs.size} bitPerfect=${bpAttrs.size}",
        )
        allAttrs.forEach { attr ->
            val fmt = attr.format
            Log.d(
                TAG,
                "  mixerAttr behavior=${attr.mixerBehavior} rate=${fmt.sampleRate} enc=${formatPcmEncoding(fmt.encoding)} chMask=${fmt.channelMask}",
            )
        }

        val bpSummary = if (bpAttrs.isNotEmpty()) {
            val rates = bpAttrs.map { formatSampleRateKhz(it.format.sampleRate) }.distinct().joinToString(", ")
            val encs = bpAttrs.map { formatPcmEncoding(it.format.encoding) }.distinct().joinToString(", ")
            "$rates ($encs)"
        } else {
            null
        }

        if (bpAttrs.isEmpty()) {
            return Api34Result(
                supportedCount = 0,
                supportedSummary = null,
                active = false,
                summary = "One UI не отдал профили BIT_PERFECT — звук идёт через AudioFlinger",
            )
        }

        if (!enabled) {
            clearPreferredApi34(device)
            return Api34Result(
                supportedCount = bpAttrs.size,
                supportedSummary = bpSummary,
                active = false,
                summary = "Режим Bit-Perfect выключен — звук идёт через AudioFlinger",
            )
        }

        val candidates = bpAttrs.map {
            BitPerfectCandidate(
                sampleRate = it.format.sampleRate,
                encoding = it.format.encoding,
                channelMask = it.format.channelMask,
            )
        }
        val targetCandidate = pickBestBitPerfectCandidate(
            candidates = candidates,
            targetSampleRate = trackSampleRate,
            targetEncoding = trackPcmEncoding,
        )
        val chosenAttr = targetCandidate?.let { target ->
            bpAttrs.firstOrNull {
                it.format.sampleRate == target.sampleRate &&
                    it.format.encoding == target.encoding &&
                    it.format.channelMask == target.channelMask
            }
        } ?: bpAttrs.first()

        val setOk = runCatching {
            audioManager.setPreferredMixerAttributes(mediaAudioAttributes, device, chosenAttr)
        }.onFailure {
            Log.w(TAG, "setPreferredMixerAttributes failed: ${it.message}")
        }.getOrDefault(false)

        val currentPref = runCatching {
            audioManager.getPreferredMixerAttributes(mediaAudioAttributes, device)
        }.getOrNull()

        val active = currentPref?.mixerBehavior == AudioMixerAttributes.MIXER_BEHAVIOR_BIT_PERFECT
        Log.i(
            TAG,
            "setPreferredMixerAttributes ok=$setOk active=$active prefBehavior=${currentPref?.mixerBehavior} chosen=${formatSampleRateKhz(chosenAttr.format.sampleRate)}/${formatPcmEncoding(chosenAttr.format.encoding)}",
        )

        val summary = if (active) {
            val activeFmt = currentPref?.format ?: chosenAttr.format
            "Bit-Perfect активен (${formatSampleRateKhz(activeFmt.sampleRate)} / ${formatPcmEncoding(activeFmt.encoding)})"
        } else {
            "Система отклонила BIT_PERFECT (set=$setOk) — звук идёт через AudioFlinger"
        }

        return Api34Result(
            supportedCount = bpAttrs.size,
            supportedSummary = bpSummary,
            active = active,
            summary = summary,
        )
    }

    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private fun clearPreferredApi34(device: AudioDeviceInfo) {
        runCatching {
            audioManager.clearPreferredMixerAttributes(mediaAudioAttributes, device)
        }.onFailure {
            Log.w(TAG, "clearPreferredMixerAttributes failed: ${it.message}")
        }
    }

    private fun findUsbOutputDevice(): AudioDeviceInfo? =
        audioManager.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
            .firstOrNull { it.isUsbOutput() }

    private fun AudioDeviceInfo.isUsbOutput(): Boolean =
        type == AudioDeviceInfo.TYPE_USB_DEVICE || type == AudioDeviceInfo.TYPE_USB_HEADSET

    private fun findUsbAudioMetadata(): Pair<String, String>? {
        val devices = runCatching { usbManager?.deviceList?.values }.getOrNull() ?: return null
        val audioDev: UsbDevice = devices.firstOrNull { dev ->
            dev.deviceClass == UsbConstants.USB_CLASS_AUDIO ||
                (0 until dev.interfaceCount).any { idx ->
                    dev.getInterface(idx).interfaceClass == UsbConstants.USB_CLASS_AUDIO
                }
        } ?: return null
        val name = audioDev.productName?.takeIf { it.isNotBlank() }
            ?: audioDev.manufacturerName?.takeIf { it.isNotBlank() }
            ?: "USB DAC"
        val vidPid = String.format(Locale.US, "%04X:%04X", audioDev.vendorId, audioDev.productId)
        return name to vidPid
    }

    private fun buildInputFormatSummary(): String? {
        if (trackSampleRate <= 0 && trackMimeType.isNullOrBlank()) return null
        val parts = buildList {
            trackMimeType?.substringAfter('/')?.uppercase(Locale.US)?.let(::add)
            if (trackSampleRate > 0) add(formatSampleRateKhz(trackSampleRate))
            if (trackPcmEncoding > 0 && trackPcmEncoding != AudioFormat.ENCODING_INVALID) {
                add(formatPcmEncoding(trackPcmEncoding))
            }
            if (trackChannelCount > 0) add("${trackChannelCount}ch")
        }
        return parts.joinToString(" ").ifBlank { null }
    }

    private fun buildOutputFormatSummary(): String? {
        if (outputSampleRate <= 0) return null
        val suffix = if (outputOffload) " (offload)" else ""
        return "${formatSampleRateKhz(outputSampleRate)} / ${formatPcmEncoding(outputEncoding)}$suffix"
    }

    private companion object {
        const val TAG = "UsbBitPerfect"
    }
}
