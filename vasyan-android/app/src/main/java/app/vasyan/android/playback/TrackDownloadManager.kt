package app.vasyan.android.playback

import android.content.Context
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Log
import java.security.MessageDigest
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.cache.ContentMetadata
import androidx.media3.datasource.cache.SimpleCache
import app.vasyan.android.core.RustCoreBridge
import app.vasyan.android.core.model.SearchResult
import app.vasyan.android.core.model.Track
import app.vasyan.android.core.model.TrackAlbum
import app.vasyan.android.core.model.TrackArtist
import app.vasyan.android.core.network.InnertubeClient
import app.vasyan.android.core.network.VasyanApiClient
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong
import kotlin.coroutines.coroutineContext
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request

sealed interface TrackDownloadState {
    data class Downloading(val progress: Float) : TrackDownloadState
    data object Downloaded : TrackDownloadState
    data class Failed(val message: String) : TrackDownloadState
}

/**
 * Persistent offline downloads. Audio files live in `filesDir/downloads/<id>.audio`
 * (not the LRU playback cache, so they are never evicted), track metadata in
 * `filesDir/downloads/index.json`.
 */
class TrackDownloadManager(
    context: Context,
    private val innertubeClient: InnertubeClient,
    private val apiClient: VasyanApiClient,
    private val scope: CoroutineScope,
    private val loudnessStore: TrackLoudnessStore? = null,
    private val playbackPreferencesStore: PlaybackPreferencesStore? = null,
) {
    private val downloadsDir = File(context.filesDir, "downloads").apply { mkdirs() }
    private val indexFile = File(downloadsDir, "index.json")
    private val json = Json { ignoreUnknownKeys = true; encodeDefaults = false }
    private val indexSerializer = ListSerializer(Track.serializer())
    private val indexMutex = Mutex()
    private val downloadSemaphore = Semaphore(1)
    private val jobs = ConcurrentHashMap<String, Job>()
    private val promotingIds = ConcurrentHashMap.newKeySet<String>()

    @OptIn(UnstableApi::class)
    @Volatile
    private var audioCacheProvider: (() -> SimpleCache?)? = null

    @OptIn(UnstableApi::class)
    fun attachAudioCache(provider: (() -> SimpleCache?)?) {
        audioCacheProvider = provider
    }

    private val httpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .build()

    private val _downloadedTracks = MutableStateFlow<List<Track>>(emptyList())
    /** Downloaded tracks, most recent first. */
    val downloadedTracks: StateFlow<List<Track>> = _downloadedTracks.asStateFlow()

    private val _states = MutableStateFlow<Map<String, TrackDownloadState>>(emptyMap())
    val states: StateFlow<Map<String, TrackDownloadState>> = _states.asStateFlow()

    init {
        scope.launch(Dispatchers.IO) { loadIndex() }
    }

    private suspend fun loadIndex() {
        val allTracks = indexMutex.withLock {
            runCatching {
                if (indexFile.exists()) json.decodeFromString(indexSerializer, indexFile.readText()) else emptyList()
            }.getOrDefault(emptyList())
        }
        val tracks = allTracks.filter { track ->
            val file = audioFile(track.id)
            if (!file.exists()) return@filter false
            if (isCorruptHeaderlessFmp4(file)) {
                Log.w(TAG, "Removing corrupt headerless fMP4 download for ${track.id}")
                file.delete()
                loudnessStore?.remove(track.id)
                return@filter false
            }
            true
        }
        if (tracks.size != allTracks.size) {
            indexMutex.withLock {
                indexFile.writeText(json.encodeToString(indexSerializer, tracks))
            }
        }
        _downloadedTracks.value = tracks
        _states.update { current ->
            current + tracks.associate { it.id to TrackDownloadState.Downloaded }
        }
        // Clean up partial leftovers from interrupted downloads.
        downloadsDir.listFiles { f -> f.name.endsWith(".part") }?.forEach { it.delete() }

        // Measure loudness in background for previously downloaded tracks missing from loudnessStore.
        if (loudnessStore != null && tracks.isNotEmpty()) {
            scope.launch(Dispatchers.Default) {
                for (track in tracks) {
                    if (loudnessStore.get(track.id) == null) {
                        val file = audioFile(track.id)
                        if (file.exists()) {
                            val measured = AudioLoudnessAnalyzer.measureLoudnessDb(file)
                            if (measured != null) {
                                loudnessStore.put(track.id, measured)
                            }
                        }
                    }
                }
            }
        }
    }

    private fun audioFile(trackId: String): File = File(downloadsDir, "${safeName(trackId)}.audio")
    private fun partFile(trackId: String): File = File(downloadsDir, "${safeName(trackId)}.audio.part")
    private fun safeName(id: String) = id.replace(Regex("[^A-Za-z0-9_-]"), "_")

    fun isDownloaded(trackId: String): Boolean =
        _states.value[trackId] == TrackDownloadState.Downloaded && audioFile(trackId).exists()

    /** Local file URI for a downloaded track, or null. */
    fun localUriFor(trackId: String): Uri? =
        audioFile(trackId).takeIf { it.exists() && it.length() > 0 }?.let { Uri.fromFile(it) }

    fun downloadAll(tracks: List<Track>) {
        tracks.forEach { download(it) }
    }

    fun stopBatch() {
        val activeJobs = jobs.values.toList()
        jobs.clear()
        activeJobs.forEach { it.cancel() }
        _states.update { current ->
            current.filterValues { it !is TrackDownloadState.Downloading }
        }
    }

    suspend fun importLocalAudio(context: Context, uri: Uri): Track? = withContext(Dispatchers.IO) {
        val resolver = context.contentResolver
        val displayName = runCatching {
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val col = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (col >= 0) cursor.getString(col) else null
                } else {
                    null
                }
            }
        }.getOrNull()?.takeIf { it.isNotBlank() }

        val tempFile = File(downloadsDir, "import_${System.nanoTime()}.part")
        try {
            val digest = MessageDigest.getInstance("SHA-256")
            var totalBytes = 0L
            resolver.openInputStream(uri)?.use { input ->
                tempFile.outputStream().use { output ->
                    val buffer = ByteArray(64 * 1024)
                    while (true) {
                        val read = input.read(buffer)
                        if (read <= 0) break
                        output.write(buffer, 0, read)
                        digest.update(buffer, 0, read)
                        totalBytes += read
                    }
                }
            } ?: return@withContext null

            if (totalBytes <= 0L) {
                tempFile.delete()
                return@withContext null
            }

            val hashHex = digest.digest().joinToString("") { "%02x".format(it) }
            val trackId = "local:${hashHex.take(16)}"

            val retriever = MediaMetadataRetriever()
            val (metaTitle, metaArtist, metaAlbum, durationMs) = try {
                retriever.setDataSource(tempFile.absolutePath)
                listOf(
                    retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_TITLE),
                    retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ARTIST),
                    retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ALBUM),
                    retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
                )
            } catch (_: Throwable) {
                listOf(null, null, null, null)
            } finally {
                runCatching { retriever.release() }
            }

            val fallbackTitle = displayName?.substringBeforeLast('.')?.trim()?.takeIf { it.isNotEmpty() }
                ?: "Локальный трек"
            val title = metaTitle?.trim()?.takeIf { it.isNotEmpty() } ?: fallbackTitle
            val artist = metaArtist?.trim()?.takeIf { it.isNotEmpty() } ?: "Локальный файл"
            val albumTitle = metaAlbum?.trim()?.takeIf { it.isNotEmpty() }
            val parsedDurationMs = durationMs?.toLongOrNull()?.coerceAtLeast(0L) ?: 0L

            val target = audioFile(trackId)
            target.delete()
            if (!tempFile.renameTo(target)) {
                tempFile.copyTo(target, overwrite = true)
                tempFile.delete()
            }

            val measuredLoudnessDb = withContext(Dispatchers.Default) {
                AudioLoudnessAnalyzer.measureLoudnessDb(target)
            }
            if (measuredLoudnessDb != null) {
                loudnessStore?.put(trackId, measuredLoudnessDb)
            }

            val track = Track(
                id = trackId,
                title = title,
                artists = listOf(TrackArtist(id = "local", name = artist)),
                album = albumTitle?.let { TrackAlbum(id = "local", title = it) },
                durationMs = parsedDurationMs,
                type = "local"
            )

            indexMutex.withLock {
                val updated = listOf(track) + _downloadedTracks.value.filterNot { it.id == trackId }
                indexFile.writeText(json.encodeToString(indexSerializer, updated))
                _downloadedTracks.value = updated
            }
            _states.update { it + (trackId to TrackDownloadState.Downloaded) }
            track
        } catch (e: CancellationException) {
            tempFile.delete()
            throw e
        } catch (t: Throwable) {
            Log.w(TAG, "Failed to import local audio $uri", t)
            tempFile.delete()
            null
        }
    }

    /**
     * Promotes any completely cached tracks in [tracks] from ExoPlayer's evictable
     * `SimpleCache` into permanent offline storage without using network bandwidth.
     */
    fun promoteCachedTracks(tracks: List<Track>) {
        if (tracks.isEmpty()) return
        scope.launch(Dispatchers.IO) {
            for (track in tracks) {
                if (track.id.isNotBlank() && !isDownloaded(track.id)) {
                    promoteFromCacheNow(track)
                }
            }
        }
    }

    /**
     * If [track] is already completely present in `SimpleCache`, copies it atomically into
     * permanent offline downloads (`filesDir/downloads/<id>.audio`).
     */
    fun promoteFromCacheIfAvailable(track: Track) {
        if (track.id.isBlank() || isDownloaded(track.id) || jobs[track.id]?.isActive == true) {
            return
        }
        scope.launch(Dispatchers.IO) {
            promoteFromCacheNow(track)
        }
    }

    @OptIn(UnstableApi::class)
    private suspend fun promoteFromCacheNow(track: Track): Boolean {
        if (isDownloaded(track.id) || jobs[track.id]?.isActive == true) return false
        val cache = audioCacheProvider?.invoke() ?: return false
        val cacheKey = "track_${track.id}"
        if (!hasCompleteCachedEntry(cache, cacheKey)) return false
        if (!promotingIds.add(track.id)) return false
        try {
            return downloadSemaphore.withPermit {
                if (isDownloaded(track.id)) return@withPermit true
                val part = partFile(track.id)
                val copiedBytes = copyCompleteCachedTrack(cache, cacheKey, part)
                if (copiedBytes <= 0L) {
                    part.delete()
                    return@withPermit false
                }
                val target = audioFile(track.id)
                target.delete()
                if (!part.renameTo(target)) {
                    part.delete()
                    return@withPermit false
                }
                val measuredLoudnessDb = withContext(Dispatchers.Default) {
                    AudioLoudnessAnalyzer.measureLoudnessDb(target)
                }
                if (measuredLoudnessDb != null) {
                    loudnessStore?.put(track.id, measuredLoudnessDb)
                }
                indexMutex.withLock {
                    val updated = listOf(track) + _downloadedTracks.value.filterNot { it.id == track.id }
                    indexFile.writeText(json.encodeToString(indexSerializer, updated))
                    _downloadedTracks.value = updated
                }
                setState(track.id, TrackDownloadState.Downloaded)
                Log.i(TAG, "Promoted cached liked track ${track.id} ($copiedBytes B) to permanent downloads")
                true
            }
        } catch (e: CancellationException) {
            partFile(track.id).delete()
            throw e
        } catch (e: Throwable) {
            Log.w(TAG, "Failed to promote cached track ${track.id}: ${e.message}")
            partFile(track.id).delete()
            return false
        } finally {
            promotingIds.remove(track.id)
        }
    }

    @OptIn(UnstableApi::class)
    private fun hasCompleteCachedEntry(cache: SimpleCache, cacheKey: String): Boolean {
        val contentLength = runCatching {
            ContentMetadata.getContentLength(cache.getContentMetadata(cacheKey))
        }.getOrDefault(-1L)
        if (contentLength <= 0L) return false
        val spans = runCatching {
            cache.getCachedSpans(cacheKey).toList()
        }.getOrDefault(emptyList()).sortedBy { it.position }
        if (spans.isEmpty()) return false
        var cursor = 0L
        for (span in spans) {
            val file = span.file
            if (!span.isCached || file == null || !file.exists() || span.length <= 0L) return false
            if (span.position > cursor) return false
            val end = span.position + span.length
            if (end > cursor) cursor = end
        }
        return cursor >= contentLength
    }

    @OptIn(UnstableApi::class)
    private fun copyCompleteCachedTrack(cache: SimpleCache, cacheKey: String, dest: File): Long {
        val contentLength = runCatching {
            ContentMetadata.getContentLength(cache.getContentMetadata(cacheKey))
        }.getOrDefault(-1L)
        if (contentLength <= 0L) return -1L
        val spans = runCatching {
            cache.getCachedSpans(cacheKey).toList()
        }.getOrDefault(emptyList()).sortedBy { it.position }
        if (spans.isEmpty()) return -1L

        val buffer = ByteArray(64 * 1024)
        var cursor = 0L
        dest.parentFile?.mkdirs()
        val copiedOk = runCatching {
            dest.outputStream().buffered().use { out ->
                for (span in spans) {
                    val file = span.file ?: return@use false
                    if (!span.isCached || !file.exists() || span.length <= 0L) return@use false
                    if (span.position > cursor) return@use false
                    val spanEnd = (span.position + span.length).coerceAtMost(contentLength)
                    if (spanEnd <= cursor) continue
                    val skipBytes = cursor - span.position
                    var remaining = spanEnd - cursor
                    file.inputStream().buffered().use { input ->
                        var skipped = 0L
                        while (skipped < skipBytes) {
                            val s = input.skip(skipBytes - skipped)
                            if (s <= 0L) return@use false
                            skipped += s
                        }
                        while (remaining > 0L) {
                            val toRead = minOf(remaining, buffer.size.toLong()).toInt()
                            val n = input.read(buffer, 0, toRead)
                            if (n <= 0) return@use false
                            out.write(buffer, 0, n)
                            remaining -= n.toLong()
                            cursor += n.toLong()
                        }
                    }
                    if (cursor >= contentLength) break
                }
                cursor == contentLength
            }
        }.getOrDefault(false)

        if (!copiedOk || dest.length() != contentLength || isCorruptHeaderlessFmp4(dest)) {
            dest.delete()
            return -1L
        }
        return cursor
    }

    /**
     * Re-downloads every currently saved offline track using the current platform
     * priority and re-measures its loudness into [loudnessStore].
     */
    fun redownloadAll() {
        val currentTracks = _downloadedTracks.value
        if (currentTracks.isEmpty()) return
        currentTracks.forEach { track ->
            jobs.remove(track.id)?.cancel()
            loudnessStore?.remove(track.id)
            download(track, force = true)
        }
    }

    fun download(track: Track, force: Boolean = false) {
        if (!force && (jobs[track.id]?.isActive == true || isDownloaded(track.id))) return
        setState(track.id, TrackDownloadState.Downloading(0f))
        val job = scope.launch(Dispatchers.IO) {
            val myJob = coroutineContext[Job]
            try {
                downloadSemaphore.withPermit {
                    val part = partFile(track.id)
                    val metaLoudnessDb = downloadWithRetries(track, part)
                    val target = audioFile(track.id)
                    target.delete()
                    if (!part.renameTo(target)) throw IOException("Failed to finalize download")
                    val measuredLoudnessDb = withContext(Dispatchers.Default) {
                        AudioLoudnessAnalyzer.measureLoudnessDb(target)
                    } ?: metaLoudnessDb
                    if (measuredLoudnessDb != null) {
                        loudnessStore?.put(track.id, measuredLoudnessDb)
                        Log.i(TAG, "Saved loudness for ${track.id}: ${"%.2f".format(measuredLoudnessDb)} dB")
                    }
                    indexMutex.withLock {
                        val updated = listOf(track) + _downloadedTracks.value.filterNot { it.id == track.id }
                        indexFile.writeText(json.encodeToString(indexSerializer, updated))
                        _downloadedTracks.value = updated
                    }
                    setState(track.id, TrackDownloadState.Downloaded)
                }
            } catch (e: CancellationException) {
                if (jobs[track.id] === myJob) {
                    partFile(track.id).delete()
                    clearState(track.id)
                }
                throw e
            } catch (e: Throwable) {
                Log.w(TAG, "Download failed for ${track.id}", e)
                if (jobs[track.id] === myJob) {
                    partFile(track.id).delete()
                    setState(track.id, TrackDownloadState.Failed(e.message ?: "Download failed"))
                }
            } finally {
                if (myJob != null) {
                    jobs.remove(track.id, myJob)
                }
            }
        }
        jobs[track.id] = job
    }

    private data class DownloadTarget(
        val url: String,
        val contentLength: Long? = null,
        val isHls: Boolean = false,
        val loudnessDb: Float? = null,
    )

    private suspend fun resolveStreamForDownload(track: Track): DownloadTarget {
        val prefs = playbackPreferencesStore?.preferences?.value ?: PlaybackPreferences()
        if (prefs.hasPlatformPriority &&
            prefs.preferredPlatform == PreferredPlatform.YANDEX &&
            RustCoreBridge.isYandexConnected()
        ) {
            val ymResolved = runCatching {
                RustCoreBridge.resolveYandexTrack(
                    trackId = track.id,
                    title = track.title,
                    artist = track.artistNames,
                    durationMs = track.durationMs,
                )
            }.onFailure { err ->
                if (err is CancellationException) throw err
            }.getOrNull()
            if (ymResolved != null) {
                return DownloadTarget(
                    url = ymResolved.url,
                    isHls = ymResolved.isHls,
                    loudnessDb = ymResolved.loudnessDb,
                )
            }
        }
        if (track.id.startsWith("sc:", ignoreCase = true)) {
            return try {
                val relay = apiClient.resolveStream(track.id, track.title, track.artistNames, track.durationMs)
                DownloadTarget(url = relay.url, isHls = relay.isHls)
            } catch (e: CancellationException) {
                throw e
            } catch (relayErr: Throwable) {
                resolveViaYoutubeMusicSearch(track) ?: throw relayErr
            }
        }
        if (track.id.startsWith("sp:", ignoreCase = true)) {
            val preferSc = prefs.hasPlatformPriority && prefs.preferredPlatform == PreferredPlatform.SOUNDCLOUD
            return if (preferSc) {
                try {
                    val relay = apiClient.resolveStream(track.id, track.title, track.artistNames, track.durationMs)
                    DownloadTarget(url = relay.url, isHls = relay.isHls)
                } catch (e: CancellationException) {
                    throw e
                } catch (relayErr: Throwable) {
                    resolveViaYoutubeMusicSearch(track) ?: throw relayErr
                }
            } else {
                resolveViaYoutubeMusicSearch(track) ?: run {
                    val relay = apiClient.resolveStream(track.id, track.title, track.artistNames, track.durationMs)
                    DownloadTarget(url = relay.url, isHls = relay.isHls)
                }
            }
        }
        if (prefs.hasPlatformPriority && prefs.preferredPlatform == PreferredPlatform.SOUNDCLOUD) {
            return try {
                val relay = apiClient.resolveStream(track.id, track.title, track.artistNames, track.durationMs)
                DownloadTarget(url = relay.url, isHls = relay.isHls)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Throwable) {
                val direct = innertubeClient.resolveAudioStream(track.id)
                DownloadTarget(
                    url = direct.url,
                    contentLength = direct.contentLength,
                    isHls = false,
                    loudnessDb = direct.loudnessDb
                )
            }
        }
        return try {
            val direct = innertubeClient.resolveAudioStream(track.id)
            DownloadTarget(
                url = direct.url,
                contentLength = direct.contentLength,
                isHls = false,
                loudnessDb = direct.loudnessDb
            )
        } catch (e: CancellationException) {
            throw e
        } catch (_: Throwable) {
            val relay = apiClient.resolveStream(track.id, track.title, track.artistNames, track.durationMs)
            DownloadTarget(url = relay.url, isHls = relay.isHls)
        }
    }

    private suspend fun resolveViaYoutubeMusicSearch(track: Track): DownloadTarget? {
        val query = listOf(track.artistNames, track.title).filter { it.isNotBlank() }.joinToString(" ").trim()
        if (query.isBlank()) return null
        val candidates = runCatching { innertubeClient.search(query, type = "tracks") }.getOrNull()
            ?.filterIsInstance<SearchResult.TrackItem>()
            ?.filter { it.id.length == 11 }
            .orEmpty()
        if (candidates.isEmpty()) return null
        val origTitleLower = track.title.lowercase()
        val unwanted = listOf("remix", "cover", "slowed", "reverb", "sped up", "nightcore", "8d", "live", "instrumental")
        val best = candidates.minByOrNull { c ->
            val tl = c.title.lowercase()
            val penalty = unwanted.sumOf { tag -> if (tl.contains(tag) && !origTitleLower.contains(tag)) 120_000L else 0L }
            val diff = if (track.durationMs > 0L && c.durationMs > 0L) kotlin.math.abs(c.durationMs - track.durationMs) else 30_000L
            penalty + diff
        } ?: candidates.first()
        if (RustCoreBridge.isAvailable) {
            val rustResolved = runCatching { RustCoreBridge.resolveYoutubeAudio(best.id, verifyStream = false) }.getOrNull()
            if (rustResolved != null) {
                return DownloadTarget(url = rustResolved.url, isHls = rustResolved.isHls, loudnessDb = rustResolved.loudnessDb)
            }
        }
        val direct = runCatching { innertubeClient.resolveAudioStream(best.id, verifyReachable = false) }.getOrNull()
            ?: return null
        return DownloadTarget(
            url = direct.url,
            contentLength = direct.contentLength,
            isHls = false,
            loudnessDb = direct.loudnessDb
        )
    }

    private suspend fun downloadWithRetries(track: Track, part: File): Float? {
        var lastError: Throwable? = null
        for (attempt in 1..MAX_TRACK_ATTEMPTS) {
            coroutineContext.ensureActive()
            if (attempt > 1) {
                setState(track.id, TrackDownloadState.Downloading(0f))
                delay(700L * attempt)
            }
            try {
                val stream = resolveStreamForDownload(track)
                part.delete()
                if (RustCoreBridge.isAvailable) {
                    val rustDownload = runCatching {
                        setState(track.id, TrackDownloadState.Downloading(0.15f))
                        RustCoreBridge.downloadStreamToFile(stream.url, stream.isHls, part.absolutePath)
                    }
                    val result = rustDownload.getOrNull()
                    if (result != null && part.exists() && part.length() > 0L) {
                        setState(track.id, TrackDownloadState.Downloading(1f))
                        Log.i(TAG, "Downloaded ${track.id} via Rust core (${result.bytesWritten} B, loudness=${result.loudnessDb})")
                        return result.loudnessDb ?: stream.loudnessDb
                    }
                    val rustErr = rustDownload.exceptionOrNull()
                    if (rustErr is CancellationException) throw rustErr
                    Log.w(TAG, "Rust download failed for ${track.id} (${rustErr?.message}), falling back to Kotlin downloader")
                    part.delete()
                }
                if (stream.isHls) {
                    downloadHls(stream.url, part) { progress ->
                        setState(track.id, TrackDownloadState.Downloading(progress))
                    }
                } else {
                    try {
                        downloadChunked(stream.url, stream.contentLength, part) { progress ->
                            setState(track.id, TrackDownloadState.Downloading(progress))
                        }
                    } catch (chunkErr: IOException) {
                        Log.w(TAG, "Chunked download failed for ${track.id} (attempt $attempt), trying plain GET: ${chunkErr.message}")
                        part.delete()
                        setState(track.id, TrackDownloadState.Downloading(0f))
                        downloadPlain(stream.url, part) { progress ->
                            setState(track.id, TrackDownloadState.Downloading(progress))
                        }
                    }
                }
                return stream.loudnessDb
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                lastError = e
                Log.w(TAG, "Attempt $attempt/$MAX_TRACK_ATTEMPTS failed for ${track.id}: ${e.message}")
            }
        }
        throw lastError ?: IOException("Download failed")
    }

    fun cancel(trackId: String) {
        jobs.remove(trackId)?.cancel()
        clearState(trackId)
    }

    fun delete(trackId: String) {
        cancel(trackId)
        scope.launch(Dispatchers.IO) {
            downloadSemaphore.withPermit {
                audioFile(trackId).delete()
                partFile(trackId).delete()
                indexMutex.withLock {
                    val updated = _downloadedTracks.value.filterNot { it.id == trackId }
                    indexFile.writeText(json.encodeToString(indexSerializer, updated))
                    _downloadedTracks.value = updated
                }
            }
        }
    }

    private fun setState(trackId: String, state: TrackDownloadState) {
        _states.update { it + (trackId to state) }
    }

    private fun clearState(trackId: String) {
        _states.update { it - trackId }
    }

    /**
     * Downloads [url] into [target] using `&range=` chunks with [CONCURRENCY] parallel
     * requests (same approach as playback, avoids googlevideo throttling).
     */
    private suspend fun downloadChunked(
        url: String,
        knownLength: Long?,
        target: File,
        onProgress: (Float) -> Unit,
    ) = withContext(Dispatchers.IO) {
        val httpUrl = url.toHttpUrlOrNull()
        val isGoogleVideo = httpUrl?.host?.endsWith(".googlevideo.com", ignoreCase = true) == true
        if (!isGoogleVideo || httpUrl == null) {
            downloadPlain(url, target, onProgress)
            return@withContext
        }

        var total = knownLength?.takeIf { it > 0 }
            ?: httpUrl.queryParameter("clen")?.toLongOrNull()?.takeIf { it > 0 }
        var firstChunkSize = 0L
        if (total == null) {
            // Probe first chunk to learn total length from Content-Range.
            val (bytes, probedTotal) = fetchRange(httpUrl, 0, CHUNK_SIZE - 1)
            total = probedTotal ?: throw IOException("Unknown content length")
            RandomAccessFile(target, "rw").use { it.write(bytes) }
            firstChunkSize = bytes.size.toLong()
        }
        val totalLength = total

        RandomAccessFile(target, "rw").use { it.setLength(totalLength) }
        val done = AtomicLong(firstChunkSize)
        if (firstChunkSize > 0L) {
            onProgress((firstChunkSize.toFloat() / totalLength).coerceIn(0f, 1f))
        }
        val firstRemainingStart = if (firstChunkSize > 0L) CHUNK_SIZE else 0L
        val starts = if (firstRemainingStart < totalLength) {
            (firstRemainingStart until totalLength step CHUNK_SIZE).toList()
        } else {
            emptyList()
        }

        coroutineScope {
            starts.chunked(CONCURRENCY).forEach { batch ->
                batch.map { start ->
                    async {
                        ensureActive()
                        val end = minOf(start + CHUNK_SIZE - 1, totalLength - 1)
                        val (bytes, _) = retry(3) { fetchRange(httpUrl, start, end) }
                        synchronized(target) {
                            RandomAccessFile(target, "rw").use { raf ->
                                raf.seek(start)
                                raf.write(bytes)
                            }
                        }
                        val sum = done.addAndGet(bytes.size.toLong())
                        onProgress((sum.toFloat() / totalLength).coerceIn(0f, 1f))
                    }
                }.awaitAll()
            }
        }
    }

    private suspend fun downloadHls(url: String, target: File, onProgress: (Float) -> Unit) =
        withContext(Dispatchers.IO) {
            val baseHttpUrl = url.toHttpUrlOrNull() ?: throw IOException("Invalid HLS URL")
            val playlistText = executeCancellableString(url)
            val nonCommentLines = playlistText.lineSequence()
                .map { it.trim() }
                .filter { it.isNotEmpty() && !it.startsWith("#") }
                .toList()
            if (nonCommentLines.isEmpty()) throw IOException("Empty HLS playlist")

            val firstResolved = baseHttpUrl.resolve(nonCommentLines.first())
                ?: throw IOException("Invalid HLS entry URL")
            val segmentUrls = if (nonCommentLines.any { it.contains(".m3u8", ignoreCase = true) }) {
                val subText = executeCancellableString(firstResolved.toString())
                parseHlsMediaPlaylist(subText, firstResolved)
            } else {
                parseHlsMediaPlaylist(playlistText, baseHttpUrl)
            }
            if (segmentUrls.isEmpty()) throw IOException("No HLS segments found")

            target.outputStream().use { output ->
                segmentUrls.forEachIndexed { index, segUrl ->
                    coroutineContext.ensureActive()
                    val bytes = retry(3) { executeCancellableBytes(segUrl) }
                    output.write(bytes)
                    onProgress(((index + 1).toFloat() / segmentUrls.size).coerceIn(0f, 1f))
                }
            }
        }

    private suspend fun executeCancellableString(url: String): String =
        executeCancellableBytes(url).toString(Charsets.UTF_8)

    private suspend fun executeCancellableBytes(url: String): ByteArray {
        val request = Request.Builder().url(url).get().build()
        val call = httpClient.newCall(request)
        val cancelHandle = coroutineContext[Job]?.invokeOnCompletion {
            if (it is CancellationException) call.cancel()
        }
        try {
            call.execute().use { response ->
                if (!response.isSuccessful) throw IOException("HTTP ${response.code}")
                return response.body?.bytes() ?: ByteArray(0)
            }
        } finally {
            cancelHandle?.dispose()
        }
    }

    private suspend fun downloadPlain(url: String, target: File, onProgress: (Float) -> Unit) {
        val request = Request.Builder().url(url).get().build()
        val call = httpClient.newCall(request)
        val cancelHandle = coroutineContext[Job]?.invokeOnCompletion {
            if (it is CancellationException) call.cancel()
        }
        try {
            call.execute().use { response ->
                if (!response.isSuccessful) throw IOException("HTTP ${response.code}")
                val body = response.body ?: throw IOException("Empty body")
                val total = body.contentLength()
                var read = 0L
                body.byteStream().use { input ->
                    target.outputStream().use { output ->
                        val buffer = ByteArray(64 * 1024)
                        while (true) {
                            coroutineContext.ensureActive()
                            val n = input.read(buffer)
                            if (n < 0) break
                            output.write(buffer, 0, n)
                            read += n
                            if (total > 0) onProgress((read.toFloat() / total).coerceIn(0f, 1f))
                        }
                    }
                }
            }
        } finally {
            cancelHandle?.dispose()
        }
    }

    private fun fetchRange(httpUrl: HttpUrl, start: Long, end: Long): Pair<ByteArray, Long?> {
        val rangedUrl = httpUrl.newBuilder()
            .setQueryParameter("range", "$start-$end")
            .build()
        val request = Request.Builder().url(rangedUrl).get().build()
        httpClient.newCall(request).execute().use { response ->
            if (!response.isSuccessful) throw IOException("Chunk $start-$end HTTP ${response.code}")
            val total = response.header("Content-Range")
                ?.substringAfterLast('/')?.trim()?.toLongOrNull()
            return (response.body?.bytes() ?: ByteArray(0)) to total
        }
    }

    private inline fun <T> retry(times: Int, block: () -> T): T {
        var last: Throwable? = null
        repeat(times) {
            try {
                return block()
            } catch (e: IOException) {
                last = e
            }
        }
        throw last ?: IOException("Retry failed")
    }

    companion object {
        private const val TAG = "TrackDownloads"
        private const val CHUNK_SIZE = 512L * 1024L
        private const val CONCURRENCY = 4
        private const val MAX_TRACK_ATTEMPTS = 3
        private val EXT_X_MAP_URI_REGEX = Regex("""URI="([^"]+)"""")

        /**
         * Extracts downloadable URLs from an HLS media playlist in order, preserving
         * `#EXT-X-MAP:URI="..."` initialization segments required for fMP4 playback.
         */
        internal fun parseHlsMediaPlaylist(playlistText: String, baseUrl: HttpUrl): List<String> {
            val urls = mutableListOf<String>()
            var lastMapUrl: String? = null
            for (rawLine in playlistText.lineSequence()) {
                val line = rawLine.trim()
                if (line.isEmpty()) continue
                if (line.startsWith("#EXT-X-MAP:", ignoreCase = true)) {
                    val uri = EXT_X_MAP_URI_REGEX.find(line)?.groupValues?.getOrNull(1)
                    val resolved = uri?.let { baseUrl.resolve(it)?.toString() }
                    if (resolved != null && resolved != lastMapUrl) {
                        urls.add(resolved)
                        lastMapUrl = resolved
                    }
                } else if (!line.startsWith("#")) {
                    baseUrl.resolve(line)?.toString()?.let { urls.add(it) }
                }
            }
            return urls
        }

        /**
         * Detects fMP4 files previously downloaded without their `#EXT-X-MAP` init segment
         * (`ftyp` + `moov`), which start directly with a media segment `styp` box.
         */
        internal fun isCorruptHeaderlessFmp4(file: File): Boolean {
            if (!file.exists() || file.length() < 8L) return false
            val header = ByteArray(8)
            val read = runCatching {
                file.inputStream().use { it.read(header) }
            }.getOrDefault(0)
            return read >= 8 &&
                header[4] == 's'.code.toByte() &&
                header[5] == 't'.code.toByte() &&
                header[6] == 'y'.code.toByte() &&
                header[7] == 'p'.code.toByte()
        }
    }
}
