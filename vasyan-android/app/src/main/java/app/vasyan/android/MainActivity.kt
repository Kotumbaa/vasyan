package app.vasyan.android

import android.media.AudioManager
import android.media.session.MediaController as PlatformMediaController
import android.media.session.MediaSession
import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.vasyan.android.ui.VasyanApp
import app.vasyan.android.ui.theme.VasyanTheme

class MainActivity : ComponentActivity() {
    private var platformMediaController: PlatformMediaController? = null
    private var cachedToken: MediaSession.Token? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        val container = (application as VasyanApplication).container
        setContent {
            VasyanTheme {
                VasyanApp(container = container)
            }
        }
    }

    override fun onStart() {
        super.onStart()
        (application as VasyanApplication).container.setUiForeground(true)
    }

    override fun onStop() {
        (application as VasyanApplication).container.setUiForeground(false)
        super.onStop()
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (keyCode == KeyEvent.KEYCODE_VOLUME_UP || keyCode == KeyEvent.KEYCODE_VOLUME_DOWN) {
            val container = (application as VasyanApplication).container
            if (container.usbUac2Controller.state.value.isActive) {
                val direction = if (keyCode == KeyEvent.KEYCODE_VOLUME_UP) {
                    AudioManager.ADJUST_RAISE
                } else {
                    AudioManager.ADJUST_LOWER
                }
                val token = container.playerController.platformSessionToken
                val handledViaSession = if (token != null) {
                    runCatching {
                        val mc = if (cachedToken == token && platformMediaController != null) {
                            platformMediaController!!
                        } else {
                            PlatformMediaController(this, token).also {
                                platformMediaController = it
                                cachedToken = token
                            }
                        }
                        mc.adjustVolume(direction, AudioManager.FLAG_SHOW_UI)
                        true
                    }.getOrDefault(false)
                } else {
                    false
                }
                if (!handledViaSession) {
                    val delta = if (keyCode == KeyEvent.KEYCODE_VOLUME_UP) +1 else -1
                    container.usbUac2Controller.stepVolume(delta)
                }
                return true
            }
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent?): Boolean {
        if (keyCode == KeyEvent.KEYCODE_VOLUME_UP || keyCode == KeyEvent.KEYCODE_VOLUME_DOWN) {
            val container = (application as VasyanApplication).container
            if (container.usbUac2Controller.state.value.isActive) {
                return true
            }
        }
        return super.onKeyUp(keyCode, event)
    }
}
