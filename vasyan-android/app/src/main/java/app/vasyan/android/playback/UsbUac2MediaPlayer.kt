package app.vasyan.android.playback

import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.DeviceInfo
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import app.vasyan.android.core.model.Track
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlin.math.roundToInt

data class UsbUac2SessionSnapshot(
    val track: Track?,
    val isPlaying: Boolean,
    val positionMs: Long,
    val durationMs: Long,
    val volume: Float,
    val updatedAtMs: Long = System.currentTimeMillis(),
)

/**
 * Media3 [SimpleBasePlayer] representing direct userspace UAC2 USB DAC playback.
 * Using [DeviceInfo.PLAYBACK_TYPE_REMOTE] makes Android/One UI route hardware volume
 * rocker presses (foreground, background, screen-off), the native volume slider, and
 * lockscreen/notification media controls straight to the DAC's hardware Feature Unit.
 */
@OptIn(UnstableApi::class)
class UsbUac2MediaPlayer(
    private val playerController: PlayerController,
    private val usbUac2Controller: UsbUac2Controller,
) : SimpleBasePlayer(Looper.getMainLooper()) {

    private var currentSnapshot: UsbUac2SessionSnapshot? = null
    private var lastNonZeroVolume: Float = 0.70f

    private val dacDeviceInfo = DeviceInfo.Builder(DeviceInfo.PLAYBACK_TYPE_REMOTE)
        .setMaxVolume(MAX_VOLUME)
        .build()

    private val supportedCommands = Player.Commands.Builder()
        .addAll(
            Player.COMMAND_PLAY_PAUSE,
            Player.COMMAND_PREPARE,
            Player.COMMAND_STOP,
            Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
            Player.COMMAND_SEEK_TO_NEXT,
            Player.COMMAND_SEEK_TO_PREVIOUS,
            Player.COMMAND_GET_CURRENT_MEDIA_ITEM,
            Player.COMMAND_GET_METADATA,
            Player.COMMAND_GET_DEVICE_VOLUME,
            Player.COMMAND_SET_DEVICE_VOLUME_WITH_FLAGS,
            Player.COMMAND_ADJUST_DEVICE_VOLUME_WITH_FLAGS,
        )
        .build()

    fun updateState(snapshot: UsbUac2SessionSnapshot?) {
        val apply = {
            if (snapshot != null && snapshot.volume > 0.0001f) {
                lastNonZeroVolume = snapshot.volume.coerceIn(0f, 1f)
            }
            currentSnapshot = snapshot
            invalidateState()
        }
        if (Looper.myLooper() == applicationLooper) {
            apply()
        } else {
            Handler(applicationLooper).post(apply)
        }
    }

    override fun getState(): State {
        val snapshot = currentSnapshot
        val track = snapshot?.track
        val deviceVolume = ((snapshot?.volume ?: lastNonZeroVolume) * MAX_VOLUME)
            .roundToInt()
            .coerceIn(0, MAX_VOLUME)

        if (snapshot == null || track == null) {
            return State.Builder()
                .setAvailableCommands(supportedCommands)
                .setPlayWhenReady(false, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
                .setPlaybackState(Player.STATE_IDLE)
                .setPlaylist(emptyList())
                .setDeviceInfo(dacDeviceInfo)
                .setDeviceVolume(deviceVolume)
                .setIsDeviceMuted(deviceVolume == 0)
                .build()
        }

        val metadata = MediaMetadata.Builder()
            .setTitle(track.title)
            .setArtist(track.artistNames.ifBlank { null })
            .setAlbumTitle(track.album?.title)
            .apply {
                track.cover?.url?.takeIf { it.isNotBlank() }?.let { url ->
                    setArtworkUri(Uri.parse(url))
                }
            }
            .build()

        val mediaItem = MediaItem.Builder()
            .setMediaId(track.id)
            .setMediaMetadata(metadata)
            .build()

        val durationMs = (snapshot.durationMs.takeIf { it > 0L } ?: track.durationMs).coerceAtLeast(0L)
        val durationUs = if (durationMs > 0L) durationMs * 1000L else C.TIME_UNSET

        val mediaItemData = MediaItemData.Builder(track.id)
            .setMediaItem(mediaItem)
            .setMediaMetadata(metadata)
            .setDurationUs(durationUs)
            .setIsSeekable(durationMs > 0L)
            .build()

        val basePositionMs = snapshot.positionMs.coerceAtLeast(0L)
        val updatedAt = snapshot.updatedAtMs
        val positionSupplier = if (snapshot.isPlaying) {
            PositionSupplier {
                val elapsed = (System.currentTimeMillis() - updatedAt).coerceAtLeast(0L)
                val pos = basePositionMs + elapsed
                if (durationMs > 0L) pos.coerceAtMost(durationMs) else pos
            }
        } else {
            PositionSupplier { basePositionMs }
        }

        return State.Builder()
            .setAvailableCommands(supportedCommands)
            .setPlayWhenReady(snapshot.isPlaying, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
            .setPlaybackState(Player.STATE_READY)
            .setPlaylist(listOf(mediaItemData))
            .setCurrentMediaItemIndex(0)
            .setContentPositionMs(positionSupplier)
            .setDeviceInfo(dacDeviceInfo)
            .setDeviceVolume(deviceVolume)
            .setIsDeviceMuted(deviceVolume == 0)
            .build()
    }

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
        currentSnapshot = currentSnapshot?.copy(
            isPlaying = playWhenReady,
            updatedAtMs = System.currentTimeMillis(),
        )
        if (playWhenReady) {
            playerController.playLocal()
        } else {
            playerController.pauseLocal()
        }
        invalidateState()
        return Futures.immediateVoidFuture()
    }

    override fun handlePrepare(): ListenableFuture<*> = Futures.immediateVoidFuture()

    override fun handleStop(): ListenableFuture<*> {
        currentSnapshot = currentSnapshot?.copy(
            isPlaying = false,
            updatedAtMs = System.currentTimeMillis(),
        )
        playerController.pauseLocal()
        invalidateState()
        return Futures.immediateVoidFuture()
    }

    override fun handleSeek(
        mediaItemIndex: Int,
        positionMs: Long,
        seekCommand: Int,
    ): ListenableFuture<*> {
        when (seekCommand) {
            Player.COMMAND_SEEK_TO_NEXT,
            Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM -> {
                playerController.next()
            }
            Player.COMMAND_SEEK_TO_PREVIOUS,
            Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> {
                playerController.previous()
            }
            else -> {
                val targetMs = if (positionMs == C.TIME_UNSET) 0L else positionMs.coerceAtLeast(0L)
                currentSnapshot = currentSnapshot?.copy(
                    positionMs = targetMs,
                    updatedAtMs = System.currentTimeMillis(),
                )
                playerController.seekLocal(targetMs)
                invalidateState()
            }
        }
        return Futures.immediateVoidFuture()
    }

    override fun handleSetDeviceVolume(deviceVolume: Int, flags: Int): ListenableFuture<*> {
        val vol = deviceVolume.coerceIn(0, MAX_VOLUME).toFloat() / MAX_VOLUME.toFloat()
        if (vol > 0.0001f) lastNonZeroVolume = vol
        usbUac2Controller.setVolume(vol)
        currentSnapshot = currentSnapshot?.copy(volume = vol)
        invalidateState()
        return Futures.immediateVoidFuture()
    }

    override fun handleIncreaseDeviceVolume(flags: Int): ListenableFuture<*> {
        val next = usbUac2Controller.stepVolume(+1, MAX_VOLUME)
        if (next > 0.0001f) lastNonZeroVolume = next
        currentSnapshot = currentSnapshot?.copy(volume = next)
        invalidateState()
        return Futures.immediateVoidFuture()
    }

    override fun handleDecreaseDeviceVolume(flags: Int): ListenableFuture<*> {
        val next = usbUac2Controller.stepVolume(-1, MAX_VOLUME)
        if (next > 0.0001f) lastNonZeroVolume = next
        currentSnapshot = currentSnapshot?.copy(volume = next)
        invalidateState()
        return Futures.immediateVoidFuture()
    }

    override fun handleSetDeviceMuted(muted: Boolean, flags: Int): ListenableFuture<*> {
        val vol = if (muted) 0f else lastNonZeroVolume.coerceIn(0.05f, 1f)
        usbUac2Controller.setVolume(vol)
        currentSnapshot = currentSnapshot?.copy(volume = vol)
        invalidateState()
        return Futures.immediateVoidFuture()
    }

    private companion object {
        const val MAX_VOLUME = UsbUac2Controller.DEFAULT_VOLUME_STEPS
    }
}
