package app.vasyan.android.playback

import java.io.File
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class TrackDownloadManagerTest {

    @Test
    fun parseHlsMediaPlaylist_preservesExtXMapInitSegment() {
        val baseUrl = "https://vasyan-worker.vasyan.workers.dev/v1/stream/play.m3u8?videoId=sp:123".toHttpUrl()
        val playlist = """
            #EXTM3U
            #EXT-X-VERSION:7
            #EXT-X-TARGETDURATION:10
            #EXT-X-MEDIA-SEQUENCE:0
            #EXT-X-MAP:URI="/v1/stream/seg?u=init"
            #EXTINF:9.984,
            /v1/stream/seg?u=seg0
            #EXTINF:9.984,
            /v1/stream/seg?u=seg1
            #EXT-X-ENDLIST
        """.trimIndent()

        val urls = TrackDownloadManager.parseHlsMediaPlaylist(playlist, baseUrl)

        assertEquals(
            listOf(
                "https://vasyan-worker.vasyan.workers.dev/v1/stream/seg?u=init",
                "https://vasyan-worker.vasyan.workers.dev/v1/stream/seg?u=seg0",
                "https://vasyan-worker.vasyan.workers.dev/v1/stream/seg?u=seg1",
            ),
            urls,
        )
    }

    @Test
    fun isCorruptHeaderlessFmp4_detectsStypBox() {
        val corrupt = File.createTempFile("corrupt", ".audio").apply {
            writeBytes(byteArrayOf(0, 0, 0, 0x18, 's'.code.toByte(), 't'.code.toByte(), 'y'.code.toByte(), 'p'.code.toByte()))
            deleteOnExit()
        }
        val valid = File.createTempFile("valid", ".audio").apply {
            writeBytes(byteArrayOf(0, 0, 0, 0x18, 'f'.code.toByte(), 't'.code.toByte(), 'y'.code.toByte(), 'p'.code.toByte()))
            deleteOnExit()
        }

        assertTrue(TrackDownloadManager.isCorruptHeaderlessFmp4(corrupt))
        assertFalse(TrackDownloadManager.isCorruptHeaderlessFmp4(valid))
    }
}
