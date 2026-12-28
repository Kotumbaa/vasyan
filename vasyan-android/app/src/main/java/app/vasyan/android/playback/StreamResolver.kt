package app.vasyan.android.playback

import android.net.Uri
import android.util.Log
import app.vasyan.android.BuildConfig
import app.vasyan.android.core.RustCoreBridge
import app.vasyan.android.core.model.SearchResult
import app.vasyan.android.core.model.Track
import app.vasyan.android.core.network.InnertubeClient
import app.vasyan.android.core.network.VasyanApiClient
import java.time.Instant
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.withTimeoutOrNull

internal data class CachedResolvedStream(
    val url: String,
    val isHls: Boolean,
    val sourceLabel: String,
    val expiresAtMs: Long,
    val loudnessDb: Float? = null,
)

internal class StreamResolver(
    private val apiClient: VasyanApiClient,
    private val innertubeClient: InnertubeClient,
    private val playbackPreferencesStore: PlaybackPreferencesStore?,
) {
    private val streamCache = object : LinkedHashMap<String, CachedResolvedStream>(64, 0.75f, true) {
        override fun removeEldestEntry(
            eldest: MutableMap.MutableEntry<String, CachedResolvedStream>?,
        ): Boolean = size > MAX_STREAM_CACHE_ENTRIES
    }
    private val streamCacheLock = Any()

    @Volatile
    private var preferRelayUntilMs: Long = 0L

    fun getCached(trackId: String, nowMs: Long = System.currentTimeMillis()): CachedResolvedStream? {
        return synchronized(streamCacheLock) {
            streamCache[trackId]?.takeIf { it.expiresAtMs - CACHE_EXPIRY_MARGIN_MS > nowMs }
        }
    }

    fun putCached(trackId: String, stream: CachedResolvedStream) {
        synchronized(streamCacheLock) {
            streamCache[trackId] = stream
        }
    }

    fun invalidate(trackId: String) {
        synchronized(streamCacheLock) {
            streamCache.remove(trackId)
        }
        RustCoreBridge.getStreamResolver(BuildConfig.VASYAN_API_BASE_URL)?.invalidate(trackId)
    }

    fun clearCache() {
        synchronized(streamCacheLock) {
            streamCache.clear()
        }
        preferRelayUntilMs = 0L
        RustCoreBridge.getStreamResolver(BuildConfig.VASYAN_API_BASE_URL)?.clearCache()
    }

    fun markPreferRelay(durationMs: Long = RELAY_PREFERENCE_TTL_MS) {
        preferRelayUntilMs = System.currentTimeMillis() + durationMs
        RustCoreBridge.getStreamResolver(BuildConfig.VASYAN_API_BASE_URL)?.markPreferRelay()
    }

    suspend fun resolveDirectOrRelay(track: Track, now: Long): CachedResolvedStream {
        Log.i(TAG, "Resolving stream for ${track.id} (${track.title})")
        val prefs = playbackPreferencesStore?.preferences?.value ?: PlaybackPreferences()
        val rustResolver = RustCoreBridge.getStreamResolver(BuildConfig.VASYAN_API_BASE_URL)
        if (rustResolver != null) {
            val preferred = when (prefs.preferredPlatform) {
                PreferredPlatform.SOUNDCLOUD -> "soundcloud"
                PreferredPlatform.YOUTUBE -> "youtube"
                PreferredPlatform.YANDEX -> "yandex"
            }
            val rustResolved = withContext(Dispatchers.IO) {
                rustResolver.resolveTrack(
                    trackId = track.id,
                    title = track.title,
                    artist = track.artistNames,
                    durationMs = track.durationMs.coerceAtLeast(0L).toULong(),
                    hasPlatformPriority = prefs.hasPlatformPriority,
                    preferredPlatform = preferred,
                    verifyStream = false,
                )
            }
            val isSc = rustResolved.source == "soundcloud" || rustResolved.isHls
            val isYm = rustResolved.source == "yandex"
            val ttlMs = if (isSc || isYm) 12L * 60L * 1000L else 5L * 60L * 60L * 1000L
            Log.i(TAG, "Resolved via Rust StreamResolver for ${track.id}: source=${rustResolved.source} hls=${rustResolved.isHls}")
            return CachedResolvedStream(
                url = rustResolved.url,
                isHls = rustResolved.isHls,
                sourceLabel = when {
                    isYm -> "ЯМ"
                    isSc -> "SC"
                    else -> "YT"
                },
                expiresAtMs = now + ttlMs,
                loudnessDb = rustResolved.loudnessDb,
            )
        }
        if (track.id.startsWith("sc:", ignoreCase = true)) {
            return runCatching { resolveViaWorkerRelay(track, now) }
                .getOrElse { relayErr ->
                    if (relayErr is CancellationException) throw relayErr
                    Log.w(TAG, "Relay failed for ${track.id} (${relayErr.message}), falling back to YouTube Music search")
                    resolveSpotifyOrScViaYoutubeSearch(track, System.currentTimeMillis())
                        ?: throw relayErr
                }
        }

        if (track.id.startsWith("sp:", ignoreCase = true)) {
            val preferSc = prefs.hasPlatformPriority && prefs.preferredPlatform == PreferredPlatform.SOUNDCLOUD
            return if (preferSc) {
                runCatching { resolveViaWorkerRelay(track, now) }
                    .getOrElse { relayErr ->
                        if (relayErr is CancellationException) throw relayErr
                        Log.w(TAG, "Preferred SC relay failed for ${track.id} (${relayErr.message}), falling back to YouTube Music")
                        resolveSpotifyOrScViaYoutubeSearch(track, System.currentTimeMillis())
                            ?: throw relayErr
                    }
            } else {
                runCatching {
                    resolveSpotifyOrScViaYoutubeSearch(track, now)
                        ?: error("No YouTube Music match for ${track.id}")
                }.getOrElse { ytErr ->
                    if (ytErr is CancellationException) throw ytErr
                    Log.w(TAG, "YouTube Music match failed for ${track.id} (${ytErr.message}), falling back to SC relay")
                    resolveViaWorkerRelay(track, System.currentTimeMillis())
                }
            }
        }
        if (prefs.hasPlatformPriority) {
            return when (prefs.preferredPlatform) {
                PreferredPlatform.SOUNDCLOUD -> {
                    runCatching { resolveViaWorkerRelay(track, now) }
                        .getOrElse { relayErr ->
                            Log.w(TAG, "Preferred SC relay failed for ${track.id}, trying YT: ${relayErr.message}")
                            resolveDirectInnertube(track, now)
                        }
                }
                PreferredPlatform.YOUTUBE, PreferredPlatform.YANDEX -> {
                    try {
                        withTimeout(2_500L) {
                            resolveDirectInnertube(track, now)
                        }
                    } catch (directErr: Exception) {
                        if (directErr is CancellationException && directErr !is TimeoutCancellationException) {
                            throw directErr
                        }
                        Log.w(TAG, "Preferred YT failed for ${track.id} (${directErr.message}), falling back to relay")
                        resolveViaWorkerRelay(track, System.currentTimeMillis())
                    }
                }
            }
        }

        if (now < preferRelayUntilMs) {
            return runCatching { resolveViaWorkerRelay(track, now) }
                .getOrElse { relayErr ->
                    Log.w(TAG, "Worker relay failed for ${track.id}, trying direct: ${relayErr.message}")
                    resolveDirectInnertube(track, now)
                }
        }
        return coroutineScope {
            val directDeferred = async {
                runCatching {
                    withTimeout(2_400L) {
                        resolveDirectInnertube(track, now)
                    }
                }
            }
            val firstTry = withTimeoutOrNull(600L) { directDeferred.await() }
            if (firstTry != null) {
                if (firstTry.isSuccess) {
                    return@coroutineScope firstTry.getOrThrow()
                }
                val directErr = firstTry.exceptionOrNull()
                if (directErr is CancellationException && directErr !is TimeoutCancellationException) {
                    throw directErr
                }
                Log.w(TAG, "Direct stream failed for ${track.id} (${directErr?.message}), falling back to worker relay")
                val msg = directErr?.message.orEmpty()
                if (directErr is TimeoutCancellationException ||
                    msg.contains("unreachable", ignoreCase = true) ||
                    msg.contains("timed out", ignoreCase = true) ||
                    msg.contains("timeout", ignoreCase = true)
                ) {
                    markPreferRelay()
                }
                return@coroutineScope resolveViaWorkerRelay(track, System.currentTimeMillis())
            }

            // Direct resolution is taking >600ms: hedge with worker relay in parallel and take the first winner.
            Log.i(TAG, "Direct stream slow for ${track.id} (>600ms), racing worker relay")
            val relayDeferred = async {
                runCatching { resolveViaWorkerRelay(track, System.currentTimeMillis()) }
            }
            val winner: Pair<Boolean, Result<CachedResolvedStream>> = select {
                directDeferred.onAwait { res -> false to res }
                relayDeferred.onAwait { res -> true to res }
            }
            val (winnerIsRelay, winnerRes) = winner
            if (winnerRes.isSuccess) {
                if (winnerIsRelay) {
                    directDeferred.cancel()
                    markPreferRelay()
                } else {
                    relayDeferred.cancel()
                }
                return@coroutineScope winnerRes.getOrThrow()
            }

            val secondRes = if (winnerIsRelay) directDeferred.await() else relayDeferred.await()
            if (secondRes.isSuccess) {
                if (!winnerIsRelay) {
                    markPreferRelay()
                }
                return@coroutineScope secondRes.getOrThrow()
            }
            throw (secondRes.exceptionOrNull() ?: winnerRes.exceptionOrNull()
                ?: IllegalStateException("Failed to resolve stream"))
        }
    }

    private suspend fun resolveSpotifyOrScViaYoutubeSearch(
        track: Track,
        now: Long,
    ): CachedResolvedStream? {
        val query = listOf(track.artistNames, track.title)
            .filter { it.isNotBlank() }
            .joinToString(" ")
            .trim()
        if (query.isBlank()) return null
        val candidates = runCatching { innertubeClient.search(query, type = "tracks") }
            .getOrNull()
            ?.filterIsInstance<SearchResult.TrackItem>()
            ?.filter { it.id.length == 11 }
            .orEmpty()
        if (candidates.isEmpty()) return null
        val targetDurMs = track.durationMs
        val origTitleLower = track.title.lowercase()
        val unwantedTags = listOf("remix", "cover", "slowed", "reverb", "sped up", "nightcore", "8d", "live", "instrumental", "karaoke")
        val best = candidates.minByOrNull { c ->
            val titleLower = c.title.lowercase()
            var penalty = 0L
            for (tag in unwantedTags) {
                if (titleLower.contains(tag) && !origTitleLower.contains(tag)) {
                    penalty += 120_000L
                }
            }
            val durDiff = if (targetDurMs != null && targetDurMs > 0L && c.durationMs != null && c.durationMs > 0L) {
                kotlin.math.abs(c.durationMs - targetDurMs)
            } else {
                30_000L
            }
            penalty + durDiff
        } ?: candidates.first()
        Log.i(TAG, "Matched ${track.id} (${track.title}) -> YT ${best.id} (${best.title})")
        return resolveDirectInnertubeByVideoId(best.id, now)
    }

    private suspend fun resolveDirectInnertube(track: Track, now: Long): CachedResolvedStream =
        resolveDirectInnertubeByVideoId(track.id, now)

    private suspend fun resolveDirectInnertubeByVideoId(videoId: String, now: Long): CachedResolvedStream {
        if (RustCoreBridge.isAvailable) {
            val rustResult = runCatching { RustCoreBridge.resolveYoutubeAudio(videoId, verifyStream = false) }
            val resolved = rustResult.getOrNull()
            if (resolved != null) {
                Log.i(TAG, "Resolved direct stream via Rust core for $videoId: host=${Uri.parse(resolved.url).host}")
                return CachedResolvedStream(
                    url = resolved.url,
                    isHls = resolved.isHls,
                    sourceLabel = "YT",
                    expiresAtMs = now + 5L * 60L * 60L * 1000L,
                    loudnessDb = resolved.loudnessDb
                )
            }
            val err = rustResult.exceptionOrNull()
            if (err is CancellationException) throw err
            Log.w(TAG, "Rust Innertube failed for $videoId (${err?.message}), falling back to Kotlin Innertube")
        }
        val fresh = innertubeClient.resolveAudioStream(videoId, verifyReachable = false)
        Log.i(TAG, "Resolved direct stream for $videoId: host=${Uri.parse(fresh.url).host}")
        val expMs = fresh.expiresAt
            ?.let { runCatching { Instant.parse(it).toEpochMilli() }.getOrNull() }
            ?: (now + 5L * 60L * 60L * 1000L)
        return CachedResolvedStream(
            url = fresh.url,
            isHls = false,
            sourceLabel = "YT",
            expiresAtMs = expMs,
            loudnessDb = fresh.loudnessDb
        )
    }

    private suspend fun resolveViaWorkerRelay(track: Track, now: Long): CachedResolvedStream {
        val resolved = apiClient.resolveStream(
            videoId = track.id,
            title = track.title,
            artist = track.artistNames,
            durationMs = track.durationMs,
        )
        Log.i(TAG, "Resolved relay stream for ${track.id}: source=${resolved.source} hls=${resolved.isHls}")
        return CachedResolvedStream(
            url = resolved.url,
            isHls = resolved.isHls,
            sourceLabel = if (resolved.source == "soundcloud") "SC" else "YT",
            expiresAtMs = now + 12L * 60L * 1000L,
            loudnessDb = resolved.loudnessDb
        )
    }

    private companion object {
        const val TAG = "StreamResolver"
        const val MAX_STREAM_CACHE_ENTRIES = 50
        const val CACHE_EXPIRY_MARGIN_MS = 60_000L
        const val RELAY_PREFERENCE_TTL_MS = 5L * 60L * 1000L
    }
}
