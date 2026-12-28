package app.vasyan.android.playback

import android.content.Context
import app.vasyan.android.core.lyrics.LyricsFormat
import app.vasyan.android.core.lyrics.LyricsParser
import app.vasyan.android.core.lyrics.SyncedLyrics
import app.vasyan.android.core.model.LyricsStreamEvent
import app.vasyan.android.core.model.Track
import app.vasyan.android.core.network.VasyanApiClient
import java.io.File
import java.security.MessageDigest
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal class LyricsController(
    private val context: Context,
    private val apiClient: VasyanApiClient,
    private val scope: CoroutineScope,
    private val onLyricsUpdated: (lyrics: SyncedLyrics?, isLoading: Boolean) -> Unit,
) {
    private var lyricsJob: Job? = null
    private val personalDir: File by lazy {
        File(context.applicationContext.filesDir, "personal_lyrics").apply { mkdirs() }
    }

    private fun personalFileFor(trackId: String): File {
        val digest = MessageDigest.getInstance("SHA-256").digest(trackId.toByteArray(Charsets.UTF_8))
        val hex = digest.joinToString("") { "%02x".format(it) }
        return File(personalDir, "$hex.lrc")
    }

    private fun readPersonalLrc(track: Track): SyncedLyrics? {
        val file = runCatching { personalFileFor(track.id) }.getOrNull() ?: return null
        if (!file.exists()) return null
        return runCatching {
            val raw = file.readText(Charsets.UTF_8)
            val parsed = LyricsParser.parse(
                raw = raw,
                format = LyricsFormat.LRC,
                songDurationMs = track.durationMs.takeIf { it > 0L },
                provider = "personal"
            )
            parsed.takeIf { it.isSynced && it.lines.isNotEmpty() }
        }.getOrNull()
    }

    fun savePersonalLrc(track: Track, rawLrc: String): SyncedLyrics? {
        val parsed = LyricsParser.parse(
            raw = rawLrc,
            format = LyricsFormat.LRC,
            songDurationMs = track.durationMs.takeIf { it > 0L },
            provider = "personal"
        )
        if (!parsed.isSynced || parsed.lines.size < 2) return null
        return runCatching {
            val target = personalFileFor(track.id)
            val tmp = File(personalDir, "${target.name}.tmp")
            tmp.writeText(rawLrc.trim(), Charsets.UTF_8)
            if (target.exists()) target.delete()
            tmp.renameTo(target)
            parsed
        }.getOrNull()
    }

    fun load(track: Track, forceNetwork: Boolean = false) {
        lyricsJob?.cancel()

        if (!forceNetwork) {
            val personal = readPersonalLrc(track)
            if (personal != null) {
                onLyricsUpdated(personal, false)
                return
            }
        }

        onLyricsUpdated(null, true)

        lyricsJob = scope.launch {
            var bestSynced: SyncedLyrics? = null
            try {
                withContext(Dispatchers.IO) {
                    apiClient.streamLyrics(
                        trackId = track.id,
                        title = track.title,
                        artist = track.artistNames.takeIf { it.isNotBlank() },
                        durationMs = track.durationMs.takeIf { it > 0L }
                    ).collect { event ->
                        when (event) {
                            is LyricsStreamEvent.ProviderFound -> {
                                val parsed = LyricsParser.parse(
                                    raw = event.candidate.lyrics.content,
                                    format = LyricsFormat.fromString(event.candidate.lyrics.format),
                                    songDurationMs = track.durationMs.takeIf { it > 0L },
                                    provider = event.provider
                                )
                                if (bestSynced == null || (!bestSynced!!.isSynced && parsed.isSynced)) {
                                    bestSynced = parsed
                                    onLyricsUpdated(parsed, true)
                                }
                            }
                            is LyricsStreamEvent.Done -> {
                                if (event.instrumental && bestSynced == null) {
                                    bestSynced = SyncedLyrics.empty(isInstrumental = true)
                                    onLyricsUpdated(bestSynced, true)
                                }
                            }
                            else -> Unit
                        }
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Throwable) {
                // Fall back to searchLyrics below
            }

            ensureActive()

            if (bestSynced == null && track.title.isNotBlank()) {
                val searchResult = try {
                    withContext(Dispatchers.IO) {
                        apiClient.searchLyrics(
                            title = track.title,
                            artist = track.artistNames,
                            durationMs = track.durationMs.takeIf { it > 0L }
                        )
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Throwable) {
                    null
                }
                searchResult?.let { result ->
                    val parsed = LyricsParser.parse(
                        raw = result.candidate.lyrics.content,
                        format = LyricsFormat.fromString(result.candidate.lyrics.format),
                        songDurationMs = track.durationMs.takeIf { it > 0L },
                        provider = result.provider ?: result.candidate.provider
                    )
                    bestSynced = parsed
                    onLyricsUpdated(parsed, true)
                }
            }

            ensureActive()
            onLyricsUpdated(bestSynced, false)
        }
    }

    fun cancel(resetLyrics: Boolean = false) {
        lyricsJob?.cancel()
        lyricsJob = null
        if (resetLyrics) {
            onLyricsUpdated(null, false)
        }
    }
}
