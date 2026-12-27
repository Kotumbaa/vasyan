package app.vasyan.android

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.vasyan.android.ui.VasyanApp
import app.vasyan.android.ui.theme.VasyanTheme

class MainActivity : ComponentActivity() {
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
}
