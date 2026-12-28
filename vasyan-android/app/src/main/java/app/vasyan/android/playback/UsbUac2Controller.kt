package app.vasyan.android.playback

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
import android.hardware.usb.UsbInterface
import android.hardware.usb.UsbManager
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.PowerManager
import android.util.Log
import app.vasyan.android.core.RustCoreBridge
import java.io.File
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext
import vasyan.core.ffi.FfiUsbUac2Status
import vasyan.core.ffi.VasyanUsbAudioEngine

data class UsbUac2UiState(
    val deviceName: String? = null,
    val vidPid: String? = null,
    val isUac2DeviceConnected: Boolean = false,
    val hasPermission: Boolean = false,
    val isActive: Boolean = false,
    val isPlaying: Boolean = false,
    val isBuffering: Boolean = false,
    val sampleRate: Int = 0,
    val bitDepth: Int = 0,
    val hasHardwareVolume: Boolean = false,
    val volume: Float = 0.70f,
    val supportedRatesSummary: String? = null,
    val statusSummary: String = "UAC2-ЦАП не подключён",
    val errorMessage: String? = null,
    val captureWavEnabled: Boolean = false,
    val captureWavPath: String? = null,
)

class UsbUac2Controller(
    private val context: Context,
    private val preferencesStore: PlaybackPreferencesStore,
    @Suppress("UNUSED_PARAMETER") private val scope: CoroutineScope,
) {
    private val appContext = context.applicationContext
    private val usbManager = appContext.getSystemService(Context.USB_SERVICE) as? UsbManager
    private val audioManager = appContext.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
    private val powerManager = appContext.getSystemService(Context.POWER_SERVICE) as? PowerManager
    private val cacheDir = File(appContext.cacheDir, "uac2_stream").apply { mkdirs() }
    private val rustEngine: VasyanUsbAudioEngine? = RustCoreBridge.createUsbAudioEngine(cacheDir.absolutePath)

    private val _state = MutableStateFlow(
        UsbUac2UiState(
            volume = preferencesStore.preferences.value.usbHardwareVolume,
            captureWavEnabled = preferencesStore.preferences.value.usbCaptureWavEnabled,
        )
    )
    val state: StateFlow<UsbUac2UiState> = _state.asStateFlow()

    init {
        applyCaptureWavPreference(preferencesStore.preferences.value.usbCaptureWavEnabled)
    }

    var onDeviceDetached: (() -> Unit)? = null
    var onAudioFocusLost: (() -> Unit)? = null

    private var started = false
    private var openDevice: UsbDevice? = null
    private var openConnection: UsbDeviceConnection? = null
    private val claimedInterfaces = mutableListOf<UsbInterface>()
    private var wakeLock: PowerManager.WakeLock? = null
    private var audioFocusRequest: AudioFocusRequest? = null
    private val usbLock = Any()

    private val focusChangeListener = AudioManager.OnAudioFocusChangeListener { focusChange ->
        when (focusChange) {
            AudioManager.AUDIOFOCUS_LOSS -> {
                Log.i(TAG, "Audio focus lost — releasing UAC2 exclusive claim")
                stopAndRelease()
                onAudioFocusLost?.invoke()
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                pause()
            }
        }
    }

    private val permissionReceiver = object : BroadcastReceiver() {
        override fun onReceive(ctx: Context?, intent: Intent?) {
            if (intent?.action != ACTION_USB_PERMISSION) return
            val granted = intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)
            Log.i(TAG, "USB permission result: granted=$granted")
            refreshDeviceState()
        }
    }

    private val attachReceiver = object : BroadcastReceiver() {
        override fun onReceive(ctx: Context?, intent: Intent?) {
            when (intent?.action) {
                UsbManager.ACTION_USB_DEVICE_ATTACHED -> {
                    Log.i(TAG, "USB device attached")
                    refreshDeviceState()
                }
                UsbManager.ACTION_USB_DEVICE_DETACHED -> {
                    val detached = getUsbDeviceExtra(intent)
                    if (detached == null || detached.deviceName == openDevice?.deviceName) {
                        Log.i(TAG, "Active USB DAC detached — releasing")
                        stopAndRelease()
                        onDeviceDetached?.invoke()
                    }
                    refreshDeviceState()
                }
            }
        }
    }

    fun start() {
        if (started) return
        started = true
        val permFilter = IntentFilter(ACTION_USB_PERMISSION)
        val attachFilter = IntentFilter().apply {
            addAction(UsbManager.ACTION_USB_DEVICE_ATTACHED)
            addAction(UsbManager.ACTION_USB_DEVICE_DETACHED)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            appContext.registerReceiver(permissionReceiver, permFilter, Context.RECEIVER_NOT_EXPORTED)
            appContext.registerReceiver(attachReceiver, attachFilter, Context.RECEIVER_EXPORTED)
        } else {
            @Suppress("UnspecifiedRegisterReceiverFlag")
            appContext.registerReceiver(permissionReceiver, permFilter)
            @Suppress("UnspecifiedRegisterReceiverFlag")
            appContext.registerReceiver(attachReceiver, attachFilter)
        }
        refreshDeviceState()
    }

    fun release() {
        stopAndRelease()
        if (started) {
            started = false
            runCatching { appContext.unregisterReceiver(permissionReceiver) }
            runCatching { appContext.unregisterReceiver(attachReceiver) }
        }
    }

    fun refreshDeviceState() {
        val dev = findUac2Device()
        if (dev == null) {
            _state.update {
                it.copy(
                    deviceName = null,
                    vidPid = null,
                    isUac2DeviceConnected = false,
                    hasPermission = false,
                    isActive = false,
                    isPlaying = false,
                    isBuffering = false,
                    sampleRate = 0,
                    bitDepth = 0,
                    supportedRatesSummary = null,
                    statusSummary = "UAC2-ЦАП не подключён",
                )
            }
            return
        }
        val name = dev.productName?.takeIf { it.isNotBlank() }
            ?: dev.manufacturerName?.takeIf { it.isNotBlank() }
            ?: "USB-ЦАП UAC2"
        val vidPid = String.format(Locale.US, "%04X:%04X", dev.vendorId, dev.productId)
        val hasPerm = usbManager?.hasPermission(dev) == true
        val engineAvailable = rustEngine != null
        _state.update { current ->
            val summary = when {
                !engineAvailable -> "Нативный UAC2-движок недоступен"
                !hasPerm -> "Требуется доступ к $name"
                current.isActive && current.isPlaying && current.sampleRate > 0 ->
                    "UAC2 Direct активен (${formatSampleRateKhz(current.sampleRate)} / ${current.bitDepth}-bit)"
                current.isActive && current.isPausedOrIdle() ->
                    "UAC2 готов (${name})"
                preferencesStore.preferences.value.usbDirectUac2Enabled ->
                    "Готов к прямому выводу ($name)"
                else -> "Обнаружен $name (UAC2 выключен)"
            }
            current.copy(
                deviceName = name,
                vidPid = vidPid,
                isUac2DeviceConnected = true,
                hasPermission = hasPerm,
                statusSummary = summary,
                errorMessage = if (hasPerm) null else current.errorMessage,
            )
        }
    }

    private fun UsbUac2UiState.isPausedOrIdle(): Boolean = !isPlaying && !isBuffering

    fun requestPermission() {
        val mgr = usbManager ?: return
        val dev = findUac2Device() ?: return
        if (mgr.hasPermission(dev)) {
            refreshDeviceState()
            return
        }
        val explicitIntent = Intent(ACTION_USB_PERMISSION).setPackage(appContext.packageName)
        val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        } else {
            PendingIntent.FLAG_UPDATE_CURRENT
        }
        val pending = PendingIntent.getBroadcast(appContext, 0, explicitIntent, flags)
        runCatching { mgr.requestPermission(dev, pending) }
            .onFailure { Log.w(TAG, "requestPermission failed: ${it.message}") }
    }

    fun canPlayDirect(): Boolean {
        if (rustEngine == null) return false
        val dev = findUac2Device() ?: return false
        return usbManager?.hasPermission(dev) == true
    }

    suspend fun playSource(
        urlOrPath: String,
        isHls: Boolean,
        startMs: Long,
    ): Result<FfiUsbUac2Status> = withContext(Dispatchers.IO) {
        val engine = rustEngine ?: return@withContext Result.failure(
            IllegalStateException("Нативный UAC2-движок недоступен")
        )
        runCatching {
            openAndClaimIfNeeded()
            acquireWakeLock()
            requestAudioFocus()
            _state.update {
                it.copy(
                    isBuffering = true,
                    errorMessage = null,
                    statusSummary = "Подготовка прямого UAC2-потока…",
                )
            }
            val vol = preferencesStore.preferences.value.usbHardwareVolume.coerceIn(0f, 1f)
            applyCaptureWavPreference(preferencesStore.preferences.value.usbCaptureWavEnabled)
            val status = engine.playSource(
                urlOrPath = urlOrPath,
                isHls = isHls,
                startMs = startMs.coerceAtLeast(0L).toULong(),
                volume = vol,
            )
            Log.i(
                TAG,
                "UAC2 stream started: ${status.sampleRate}Hz ${status.bitDepth}bit subslot=${status.subslotSize}B hwVol=${status.hasHardwareVolume} tap=${_state.value.captureWavEnabled}",
            )
            _state.update {
                it.copy(
                    isActive = true,
                    isPlaying = status.isPlaying,
                    isBuffering = false,
                    sampleRate = status.sampleRate.toInt(),
                    bitDepth = status.bitDepth.toInt(),
                    hasHardwareVolume = status.hasHardwareVolume,
                    volume = status.volume,
                    statusSummary = "UAC2 Direct активен (${formatSampleRateKhz(status.sampleRate.toInt())} / ${status.bitDepth}-bit)",
                    errorMessage = status.error,
                )
            }
            status
        }.onFailure { err ->
            Log.w(TAG, "UAC2 playSource failed: ${err.message}")
            _state.update {
                it.copy(
                    isBuffering = false,
                    isPlaying = false,
                    isActive = false,
                    errorMessage = err.message,
                    statusSummary = "Ошибка UAC2: ${err.message ?: "неизвестно"}",
                )
            }
            stopAndRelease()
        }
    }

    fun pause() {
        rustEngine?.pause()
        _state.update {
            it.copy(
                isPlaying = false,
                statusSummary = if (it.sampleRate > 0) {
                    "UAC2 на паузе (${formatSampleRateKhz(it.sampleRate)} / ${it.bitDepth}-bit)"
                } else {
                    it.statusSummary
                },
            )
        }
    }

    fun resume(): Boolean {
        val engine = rustEngine ?: return false
        val ok = runCatching { engine.resume() }.isSuccess
        if (ok) {
            requestAudioFocus()
            _state.update {
                it.copy(
                    isPlaying = true,
                    statusSummary = if (it.sampleRate > 0) {
                        "UAC2 Direct активен (${formatSampleRateKhz(it.sampleRate)} / ${it.bitDepth}-bit)"
                    } else {
                        "UAC2 Direct активен"
                    },
                )
            }
        }
        return ok
    }

    fun seekTo(positionMs: Long) {
        runCatching {
            rustEngine?.seekMs(positionMs.coerceAtLeast(0L).toULong())
        }.onFailure {
            Log.w(TAG, "UAC2 seek failed: ${it.message}")
        }
    }

    fun setVolume(volume: Float) {
        val clamped = volume.coerceIn(0f, 1f)
        preferencesStore.setUsbHardwareVolume(clamped)
        runCatching { rustEngine?.setVolume(clamped) }
        _state.update { it.copy(volume = clamped) }
    }

    fun stepVolume(deltaSteps: Int, maxSteps: Int = DEFAULT_VOLUME_STEPS): Float {
        val safeMax = maxSteps.coerceAtLeast(1)
        val currentSteps = (_state.value.volume * safeMax).roundToInt().coerceIn(0, safeMax)
        val nextSteps = (currentSteps + deltaSteps).coerceIn(0, safeMax)
        val nextVol = nextSteps.toFloat() / safeMax.toFloat()
        setVolume(nextVol)
        return nextVol
    }

    fun setCaptureWavEnabled(enabled: Boolean) {
        preferencesStore.setUsbCaptureWavEnabled(enabled)
        applyCaptureWavPreference(enabled)
    }

    private fun applyCaptureWavPreference(enabled: Boolean) {
        val path = runCatching { rustEngine?.setCaptureWavEnabled(enabled) }.getOrNull()
        _state.update {
            it.copy(
                captureWavEnabled = enabled,
                captureWavPath = path,
            )
        }
    }

    fun pollStatus(): FfiUsbUac2Status? {
        val status = runCatching { rustEngine?.status() }.getOrNull() ?: return null
        if (status.error != null || status.isEnded || (status.isOpen && _state.value.isActive)) {
            _state.update {
                it.copy(
                    isPlaying = status.isPlaying,
                    sampleRate = status.sampleRate.toInt(),
                    bitDepth = status.bitDepth.toInt(),
                    hasHardwareVolume = status.hasHardwareVolume,
                    errorMessage = status.error,
                )
            }
        }
        return status
    }

    fun stopAndRelease() {
        synchronized(usbLock) {
            runCatching { rustEngine?.closeDevice() }
            val conn = openConnection
            if (conn != null) {
                claimedInterfaces.forEach { iface ->
                    runCatching { conn.releaseInterface(iface) }
                }
                runCatching { conn.close() }
            }
            claimedInterfaces.clear()
            openConnection = null
            openDevice = null
            abandonAudioFocus()
            releaseWakeLock()
        }
        _state.update {
            it.copy(
                isActive = false,
                isPlaying = false,
                isBuffering = false,
            )
        }
        refreshDeviceState()
    }

    private fun openAndClaimIfNeeded() {
        synchronized(usbLock) {
            val engine = rustEngine ?: error("Нативный UAC2-движок недоступен")
            val mgr = usbManager ?: error("UsbManager недоступен")
            val dev = findUac2Device() ?: error("UAC2-ЦАП не подключён")
            if (!mgr.hasPermission(dev)) error("Нет разрешения на USB-ЦАП")

            if (openConnection != null && openDevice?.deviceName == dev.deviceName) {
                return
            }
            stopAndRelease()

            val conn = mgr.openDevice(dev) ?: error("Не удалось открыть USB-устройство")
            val claimed = mutableListOf<UsbInterface>()
            try {
                for (i in 0 until dev.interfaceCount) {
                    val iface = dev.getInterface(i)
                    if (iface.interfaceClass == UsbConstants.USB_CLASS_AUDIO &&
                        (iface.interfaceSubclass == 1 || iface.interfaceSubclass == 2)
                    ) {
                        val alreadyClaimed = claimed.any { it.id == iface.id }
                        if (!alreadyClaimed) {
                            if (!conn.claimInterface(iface, true)) {
                                Log.w(TAG, "claimInterface(${iface.id}) returned false")
                            } else {
                                claimed.add(iface)
                            }
                        }
                    }
                }
                val rawDesc = conn.rawDescriptors ?: error("Не удалось прочитать USB-дескрипторы")
                val info = engine.open(conn.fileDescriptor, rawDesc)
                openDevice = dev
                openConnection = conn
                claimedInterfaces.clear()
                claimedInterfaces.addAll(claimed)

                val ratesSummary = if (info.supportedRates.isNotEmpty()) {
                    info.supportedRates.joinToString(", ") { formatSampleRateKhz(it.toInt()) }
                } else {
                    null
                }
                _state.update {
                    it.copy(
                        isActive = true,
                        hasHardwareVolume = info.hasHardwareVolume,
                        supportedRatesSummary = ratesSummary,
                        errorMessage = null,
                    )
                }
                Log.i(
                    TAG,
                    "UAC2 exclusive opened: ctrl=${info.controlIface} stream=${info.streamingIface} hwVol=${info.hasHardwareVolume} rates=$ratesSummary",
                )
            } catch (t: Throwable) {
                runCatching { engine.closeDevice() }
                claimed.forEach { runCatching { conn.releaseInterface(it) } }
                runCatching { conn.close() }
                throw t
            }
        }
    }

    private fun findUac2Device(): UsbDevice? {
        val list = runCatching { usbManager?.deviceList?.values }.getOrNull() ?: return null
        return list.firstOrNull { dev ->
            (0 until dev.interfaceCount).any { idx ->
                val iface = dev.getInterface(idx)
                iface.interfaceClass == UsbConstants.USB_CLASS_AUDIO &&
                    iface.interfaceSubclass == 2 &&
                    iface.interfaceProtocol == 0x20
            }
        }
    }

    private fun acquireWakeLock() {
        if (wakeLock?.isHeld == true) return
        val wl = powerManager?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "vasyan:uac2")
        wl?.setReferenceCounted(false)
        wl?.acquire(4L * 60L * 60L * 1000L)
        wakeLock = wl
    }

    private fun releaseWakeLock() {
        runCatching {
            if (wakeLock?.isHeld == true) wakeLock?.release()
        }
        wakeLock = null
    }

    private fun requestAudioFocus() {
        val am = audioManager ?: return
        val req = audioFocusRequest ?: AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build()
            )
            .setOnAudioFocusChangeListener(focusChangeListener)
            .build()
            .also { audioFocusRequest = it }
        runCatching { am.requestAudioFocus(req) }
    }

    private fun abandonAudioFocus() {
        val req = audioFocusRequest ?: return
        runCatching { audioManager?.abandonAudioFocusRequest(req) }
        audioFocusRequest = null
    }

    private fun getUsbDeviceExtra(intent: Intent): UsbDevice? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(UsbManager.EXTRA_DEVICE)
        }

    companion object {
        const val DEFAULT_VOLUME_STEPS = 30
        private const val TAG = "UsbUac2"
        private const val ACTION_USB_PERMISSION = "app.vasyan.android.USB_UAC2_PERMISSION"
    }
}
