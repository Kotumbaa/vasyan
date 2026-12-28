package app.vasyan.android.core

import android.content.Context
import android.util.Log
import app.vasyan.android.core.network.RawHttpExecutor
import app.vasyan.android.core.network.RawHttpResponse
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import vasyan.core.ffi.FfiDownloadResult
import vasyan.core.ffi.FfiHttpHeader
import vasyan.core.ffi.FfiResolvedStream
import vasyan.core.ffi.FfiYandexAccountStatus
import vasyan.core.ffi.FfiYouTubeDeviceCode
import vasyan.core.ffi.FfiYouTubePollStatus
import vasyan.core.ffi.VasyanApiClient
import vasyan.core.ffi.VasyanPlaybackCore
import vasyan.core.ffi.VasyanStreamResolver
import vasyan.core.ffi.VasyanUsbAudioEngine
import vasyan.core.ffi.downloadStreamToFile as ffiDownloadStreamToFile
import vasyan.core.ffi.initVasyanCore
import vasyan.core.ffi.measureFileLoudnessDb as ffiMeasureFileLoudnessDb
import vasyan.core.ffi.resolveYoutubeAudio as ffiResolveYoutubeAudio
import vasyan.core.ffi.vasyanCoreVersion
import vasyan.core.ffi.yandexMusicConnectToken
import vasyan.core.ffi.yandexMusicDisconnect
import vasyan.core.ffi.yandexMusicIsConnected
import vasyan.core.ffi.yandexMusicResolveTrack
import vasyan.core.ffi.yandexMusicSavedAccount
import vasyan.core.ffi.youtubeOauthDisconnect
import vasyan.core.ffi.youtubeOauthIsConnected
import vasyan.core.ffi.youtubeOauthPollToken
import vasyan.core.ffi.youtubeOauthStartDeviceFlow

/**
 * Safe bridge to the shared Rust `vasyan-core` native library (`libvasyan_ffi.so`).
 * Gracefully degrades to `isAvailable = false` on unsupported ABIs or JVM unit tests.
 */
object RustCoreBridge {
    private const val TAG = "RustCoreBridge"

    @Volatile
    var isAvailable: Boolean = false
        private set

    @Volatile
    private var apiClient: VasyanApiClient? = null

    @Volatile
    private var streamResolver: VasyanStreamResolver? = null

    fun getStreamResolver(baseUrl: String): VasyanStreamResolver? {
        if (!isAvailable) return null
        return streamResolver ?: synchronized(this) {
            streamResolver ?: VasyanStreamResolver(baseUrl).also {
                streamResolver = it
                Log.i(TAG, "StreamResolver wired to Rust VasyanStreamResolver ($baseUrl)")
            }
        }
    }

    fun createPlaybackCore(): VasyanPlaybackCore? {
        if (!isAvailable) return null
        return runCatching { VasyanPlaybackCore() }.getOrNull()
    }

    fun createUsbAudioEngine(cacheDir: String): VasyanUsbAudioEngine? {
        if (!isAvailable) return null
        return runCatching { VasyanUsbAudioEngine(cacheDir) }.getOrNull()
    }

    fun createHttpExecutor(baseUrl: String): RawHttpExecutor? {
        if (!isAvailable) return null
        val client = apiClient ?: synchronized(this) {
            apiClient ?: VasyanApiClient(baseUrl).also { apiClient = it }
        }
        Log.i(TAG, "VasyanApiClient HTTP transport wired to Rust VasyanApiClient ($baseUrl)")
        return RawHttpExecutor { method, url, headers, body ->
            withContext(Dispatchers.IO) {
                val ffiHeaders = headers.map { (k, v) -> FfiHttpHeader(name = k, value = v) }
                val res = client.executeRaw(method, url, ffiHeaders, body)
                RawHttpResponse(
                    status = res.status.toInt(),
                    body = res.body,
                    headers = res.headers.map { it.name to it.value },
                )
            }
        }
    }

    fun init(context: Context) {
        if (isAvailable) return
        try {
            initVasyanCore(context.filesDir.absolutePath)
            val version = vasyanCoreVersion()
            isAvailable = true
            Log.i(TAG, "Initialized $version (dataDir=${context.filesDir.absolutePath})")
        } catch (t: Throwable) {
            isAvailable = false
            Log.w(TAG, "Native vasyan_ffi unavailable, falling back to Kotlin engine: ${t.message}")
        }
    }

    suspend fun resolveYoutubeAudio(videoId: String, verifyStream: Boolean = false): FfiResolvedStream? {
        if (!isAvailable) return null
        return withContext(Dispatchers.IO) {
            ffiResolveYoutubeAudio(videoId, verifyStream)
        }
    }

    suspend fun downloadStreamToFile(
        url: String,
        isHls: Boolean,
        destPath: String,
    ): FfiDownloadResult? {
        if (!isAvailable) return null
        return withContext(Dispatchers.IO) {
            ffiDownloadStreamToFile(url, isHls, destPath)
        }
    }

    suspend fun measureFileLoudnessDb(filePath: String): Float? {
        if (!isAvailable) return null
        return withContext(Dispatchers.Default) {
            runCatching { ffiMeasureFileLoudnessDb(filePath) }.getOrNull()
        }
    }

    fun isYouTubeConnected(): Boolean =
        if (isAvailable) runCatching { youtubeOauthIsConnected() }.getOrDefault(false) else false

    fun disconnectYouTube() {
        if (isAvailable) runCatching { youtubeOauthDisconnect() }
    }

    suspend fun startYouTubeDeviceFlow(): FfiYouTubeDeviceCode? {
        if (!isAvailable) return null
        return withContext(Dispatchers.IO) {
            youtubeOauthStartDeviceFlow()
        }
    }

    suspend fun pollYouTubeToken(info: FfiYouTubeDeviceCode): FfiYouTubePollStatus? {
        if (!isAvailable) return null
        return withContext(Dispatchers.IO) {
            youtubeOauthPollToken(info)
        }
    }

    fun isYandexConnected(): Boolean =
        if (isAvailable) runCatching { yandexMusicIsConnected() }.getOrDefault(false) else false

    fun getYandexSavedAccount(): FfiYandexAccountStatus? =
        if (isAvailable) runCatching { yandexMusicSavedAccount() }.getOrNull() else null

    suspend fun connectYandexToken(rawToken: String): FfiYandexAccountStatus? {
        if (!isAvailable) return null
        return withContext(Dispatchers.IO) {
            yandexMusicConnectToken(rawToken)
        }
    }

    fun disconnectYandex() {
        if (isAvailable) runCatching { yandexMusicDisconnect() }
    }

    suspend fun resolveYandexTrack(
        trackId: String,
        title: String,
        artist: String,
        durationMs: Long,
    ): FfiResolvedStream? {
        if (!isAvailable) return null
        return withContext(Dispatchers.IO) {
            yandexMusicResolveTrack(
                trackId = trackId,
                title = title,
                artist = artist,
                durationMs = durationMs.coerceAtLeast(0L).toULong(),
            )
        }
    }
}
