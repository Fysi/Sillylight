package app.sillylight.ui

import android.os.Looper
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import org.robolectric.Shadows.shadowOf

/**
 * Watches a view model as a screen would and waits until it shows [what]. The main thread keeps running meanwhile, which
 * `runBlocking` would stop.
 */
fun <T> StateFlow<T>.await(what: String, wanted: (T) -> Boolean): T {
    val watching = Job()
    CoroutineScope(Dispatchers.Main + watching).launch { collect {} }
    val started = TimeSource.Monotonic.markNow()
    while (true) {
        shadowOf(Looper.getMainLooper()).idle()
        value.takeIf(wanted)?.let { found ->
            watching.cancel()
            return found
        }
        check(started.elapsedNow() < 10.seconds) { "never saw $what, only $value" }
        Thread.sleep(5)
    }
}
