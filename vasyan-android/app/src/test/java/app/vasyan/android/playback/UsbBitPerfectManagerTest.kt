package app.vasyan.android.playback

import android.media.AudioFormat
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class UsbBitPerfectManagerTest {

    @Test
    fun returnsNullForEmptyCandidates() {
        assertNull(pickBestBitPerfectCandidate(emptyList(), 44_100, AudioFormat.ENCODING_PCM_24BIT_PACKED))
    }

    @Test
    fun picksExactSampleRateAndPreferredBitDepth() {
        val candidates = listOf(
            BitPerfectCandidate(48_000, AudioFormat.ENCODING_PCM_24BIT_PACKED, AudioFormat.CHANNEL_OUT_STEREO),
            BitPerfectCandidate(44_100, AudioFormat.ENCODING_PCM_16BIT, AudioFormat.CHANNEL_OUT_STEREO),
            BitPerfectCandidate(44_100, AudioFormat.ENCODING_PCM_24BIT_PACKED, AudioFormat.CHANNEL_OUT_STEREO),
            BitPerfectCandidate(96_000, AudioFormat.ENCODING_PCM_32BIT, AudioFormat.CHANNEL_OUT_STEREO),
        )
        val picked44 = pickBestBitPerfectCandidate(candidates, 44_100, AudioFormat.ENCODING_PCM_16BIT)
        assertEquals(
            BitPerfectCandidate(44_100, AudioFormat.ENCODING_PCM_16BIT, AudioFormat.CHANNEL_OUT_STEREO),
            picked44,
        )

        val picked96 = pickBestBitPerfectCandidate(candidates, 96_000, AudioFormat.ENCODING_PCM_24BIT_PACKED)
        assertEquals(96_000, picked96?.sampleRate)
        assertEquals(AudioFormat.ENCODING_PCM_32BIT, picked96?.encoding)
    }

    @Test
    fun prefersHigherIntegerPcmOverFloatAndClosestHigherSampleRate() {
        val candidates = listOf(
            BitPerfectCandidate(48_000, AudioFormat.ENCODING_PCM_FLOAT, AudioFormat.CHANNEL_OUT_STEREO),
            BitPerfectCandidate(48_000, AudioFormat.ENCODING_PCM_24BIT_PACKED, AudioFormat.CHANNEL_OUT_STEREO),
            BitPerfectCandidate(96_000, AudioFormat.ENCODING_PCM_32BIT, AudioFormat.CHANNEL_OUT_STEREO),
        )
        val picked = pickBestBitPerfectCandidate(candidates, 44_100, AudioFormat.ENCODING_INVALID)
        assertEquals(48_000, picked?.sampleRate)
        assertEquals(AudioFormat.ENCODING_PCM_24BIT_PACKED, picked?.encoding)
    }

    @Test
    fun formatsSampleRateAndEncodingReadably() {
        assertEquals("44.1 кГц", formatSampleRateKhz(44_100))
        assertEquals("48 кГц", formatSampleRateKhz(48_000))
        assertEquals("96 кГц", formatSampleRateKhz(96_000))
        assertEquals("16-bit", formatPcmEncoding(AudioFormat.ENCODING_PCM_16BIT))
        assertEquals("24-bit", formatPcmEncoding(AudioFormat.ENCODING_PCM_24BIT_PACKED))
        assertEquals("32-bit", formatPcmEncoding(AudioFormat.ENCODING_PCM_32BIT))
    }
}
