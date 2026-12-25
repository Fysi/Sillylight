package app.sillylight.ui

import android.os.Looper
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource
import kotlin.time.toJavaDuration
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
        // Time passes there only when it is told to, and a view model may wait on purpose.
        shadowOf(Looper.getMainLooper()).idleFor(5.milliseconds.toJavaDuration())
        value.takeIf(wanted)?.let { found ->
            watching.cancel()
            return found
        }
        check(started.elapsedNow() < 10.seconds) { "never saw $what, only $value" }
        Thread.sleep(5)
    }
}
