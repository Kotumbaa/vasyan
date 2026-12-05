package `fun`.tryliner.android.playback

import `fun`.tryliner.android.core.lyrics.LyricsFormat
import `fun`.tryliner.android.core.lyrics.LyricsParser
import `fun`.tryliner.android.core.lyrics.SyncedLyrics
import `fun`.tryliner.android.core.model.LyricsStreamEvent
import `fun`.tryliner.android.core.model.Track
import `fun`.tryliner.android.core.network.LinerApiClient
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal class LyricsController(
    private val apiClient: LinerApiClient,
    private val scope: CoroutineScope,
    private val onLyricsUpdated: (lyrics: SyncedLyrics?, isLoading: Boolean) -> Unit,
) {
    private var lyricsJob: Job? = null

    fun load(track: Track) {
        lyricsJob?.cancel()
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
