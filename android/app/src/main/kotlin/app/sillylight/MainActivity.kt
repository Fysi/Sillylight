package app.sillylight

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.sillylight.ui.shell.SillylightRoot
import app.sillylight.widget.hasWidgets
import app.sillylight.widget.redrawWidgetsIn
import kotlin.time.Duration

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        setContent { SillylightRoot(container) }
    }

    /** The home screen comes next, and its widget may still show a place or a way of speaking from before. */
    override fun onStop() {
        super.onStop()
        if (hasWidgets()) redrawWidgetsIn(Duration.ZERO)
    }
}
