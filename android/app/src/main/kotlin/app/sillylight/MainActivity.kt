package app.sillylight

import android.content.Context
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.sillylight.ui.shell.SillylightRoot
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

    companion object {
        private const val MOMENT = "moment"

        /** Opens the app at one moment. Only the server's id of it travels. */
        fun showing(context: Context, moment: String): Intent = Intent(context, MainActivity::class.java)
            .setIdentifier(moment) // Or Android would take two moments for the same intent.
            .putExtra(MOMENT, moment)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
    }
}
