package app.vasyan.android.playback

import android.content.Context
import app.vasyan.android.preferenceFileName
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

enum class PreferredPlatform(val key: String, val label: String) {
    YOUTUBE("youtube", "YouTube"),
    SOUNDCLOUD("soundcloud", "SoundCloud"),
    YANDEX("yandex", "Яндекс");

    companion object {
        fun fromKey(raw: String?): PreferredPlatform =
            entries.firstOrNull { it.key.equals(raw, ignoreCase = true) } ?: YOUTUBE
    }
}

data class PlaybackPreferences(
    val hasPlatformPriority: Boolean = true,
    val preferredPlatform: PreferredPlatform = PreferredPlatform.YOUTUBE,
    val usbBitPerfectEnabled: Boolean = true,
    val usbDirectUac2Enabled: Boolean = false,
    val usbHardwareVolume: Float = 0.70f,
)

class PlaybackPreferencesStore(context: Context) {
    private val prefs = context.applicationContext
        .getSharedPreferences(context.preferenceFileName(PREFS_NAME), Context.MODE_PRIVATE)

    private val _preferences = MutableStateFlow(load())
    val preferences: StateFlow<PlaybackPreferences> = _preferences.asStateFlow()

    private fun load(): PlaybackPreferences {
        val hasPriority = prefs.getBoolean(KEY_HAS_PRIORITY, true)
        val platform = PreferredPlatform.fromKey(prefs.getString(KEY_PLATFORM, PreferredPlatform.YOUTUBE.key))
        val usbBitPerfect = prefs.getBoolean(KEY_USB_BIT_PERFECT, true)
        val usbDirectUac2 = prefs.getBoolean(KEY_USB_DIRECT_UAC2, false)
        val usbHwVol = prefs.getFloat(KEY_USB_HARDWARE_VOLUME, 0.70f).coerceIn(0f, 1f)
        return PlaybackPreferences(
            hasPlatformPriority = hasPriority,
            preferredPlatform = platform,
            usbBitPerfectEnabled = usbBitPerfect,
            usbDirectUac2Enabled = usbDirectUac2,
            usbHardwareVolume = usbHwVol,
        )
    }

    fun setHasPlatformPriority(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_HAS_PRIORITY, enabled).apply()
        _preferences.value = _preferences.value.copy(hasPlatformPriority = enabled)
    }

    fun setPreferredPlatform(platform: PreferredPlatform) {
        prefs.edit().putString(KEY_PLATFORM, platform.key).apply()
        _preferences.value = _preferences.value.copy(preferredPlatform = platform)
    }

    fun setUsbBitPerfectEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_USB_BIT_PERFECT, enabled).apply()
        _preferences.value = _preferences.value.copy(usbBitPerfectEnabled = enabled)
    }

    fun setUsbDirectUac2Enabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_USB_DIRECT_UAC2, enabled).apply()
        _preferences.value = _preferences.value.copy(usbDirectUac2Enabled = enabled)
    }

    fun setUsbHardwareVolume(volume: Float) {
        val clamped = volume.coerceIn(0f, 1f)
        prefs.edit().putFloat(KEY_USB_HARDWARE_VOLUME, clamped).apply()
        _preferences.value = _preferences.value.copy(usbHardwareVolume = clamped)
    }

    private companion object {
        const val PREFS_NAME = "vasyan_playback_prefs"
        const val KEY_HAS_PRIORITY = "has_platform_priority"
        const val KEY_PLATFORM = "preferred_platform"
        const val KEY_USB_BIT_PERFECT = "usb_bit_perfect_enabled"
        const val KEY_USB_DIRECT_UAC2 = "usb_direct_uac2_enabled"
        const val KEY_USB_HARDWARE_VOLUME = "usb_hardware_volume"
    }
}
