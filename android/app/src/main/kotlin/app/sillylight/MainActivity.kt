package app.sillylight

import android.content.Context
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.sillylight.ui.shell.SillylightRoot
import app.sillylight.widget.hasWidgets
import app.sillylight.widget.redrawWidgetsIn
import kotlin.time.Duration
import kotlinx.coroutines.channels.Channel

class MainActivity : ComponentActivity() {
    /** The moments whose notifications were tapped. */
    private val tapped = Channel<String>(Channel.CONFLATED)

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        // Not again when Android brings back an app that was opened that way.
        if (savedInstanceState == null) goTo(intent)
        setContent { SillylightRoot(container, tapped) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        goTo(intent)
    }

    private fun goTo(intent: Intent) {
        intent.getStringExtra(MOMENT)?.let(tapped::trySend)
    }

    /** The home screen comes next, and its widget may still show a place or a way of speaking from before. */
    override fun onStop() {
        super.onStop()
        if (hasWidgets()) redrawWidgetsIn(Duration.ZERO)
    }

    companion object {
        private const val MOMENT = "moment"

        /** Opens the app at one moment. Only the server's id of it travels. */
        fun showing(context: Context, moment: String): Intent = Intent(context, MainActivity::class.java)
            .setIdentifier(moment) // Or Android would take two moments for the same intent.
            .putExtra(MOMENT, moment)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
    }
}
