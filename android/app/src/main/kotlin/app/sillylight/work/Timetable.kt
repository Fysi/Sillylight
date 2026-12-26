package app.sillylight.work

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.sillylight.container
import kotlin.time.Clock
import kotlin.time.Duration
import kotlin.time.Duration.Companion.days
import kotlin.time.Instant
import kotlin.time.toJavaDuration

/**
 * When to do something while the app is closed. WorkManager keeps this list over a restart, an update and a change of
 * the clock, waits for a connection, and picks a minute that suits the battery. Nothing here is exact to the minute.
 */
internal class Timetable(private val context: Context, private val clock: Clock) {
    private val work get() = WorkManager.getInstance(context)

    /** Null when there is nothing left to look for. */
    fun lookAt(at: Instant?) {
        if (at == null) {
            work.cancelUniqueWork(LOOK)
            return
        }
        val look = PeriodicWorkRequestBuilder<LookWorker>(LONGEST_WAIT.toJavaDuration())
            .setConstraints(Constraints(requiredNetworkType = NetworkType.CONNECTED))
            // Every look names the next one. The day between two is only for when a look dies before it gets to that.
            .setNextScheduleTimeOverride(System.currentTimeMillis() + wait(at).inWholeMilliseconds)
            .build()
        // Update, because the look that is running calls this, and replacing it would stop it.
        work.enqueueUniquePeriodicWork(LOOK, ExistingPeriodicWorkPolicy.UPDATE, look)
    }

    /** Null when nothing is waiting. It needs no connection, because the phone already has the news. */
    fun tellAt(at: Instant?) = once<TellWorker>(TELL, at, Constraints.NONE)

    /**
     * Null when no moment will be on. The worker that is running calls this last, because it may stop it. One that is on
     * show is drawn again without a connection too, or its dot would stand still while the hours pass.
     */
    fun liveAt(at: Instant?, onlyConnected: Boolean) =
        once<LiveWorker>(LIVE, at, if (onlyConnected) Constraints(requiredNetworkType = NetworkType.CONNECTED) else Constraints.NONE)

    private inline fun <reified W : CoroutineWorker> once(name: String, at: Instant?, constraints: Constraints) {
        if (at == null) {
            work.cancelUniqueWork(name)
        } else {
            val request = OneTimeWorkRequestBuilder<W>().setConstraints(constraints).setInitialDelay(wait(at).toJavaDuration()).build()
            work.enqueueUniqueWork(name, ExistingWorkPolicy.REPLACE, request)
        }
    }

    fun clear() {
        lookAt(null)
        tellAt(null)
        liveAt(null, onlyConnected = true)
        work.pruneWork()
    }

    private fun wait(until: Instant): Duration = (until - clock.now()).coerceAtLeast(Duration.ZERO)

    companion object {
        const val LOOK = "moments-look"
        const val TELL = "moments-tell"
        const val LIVE = "moments-live"
        private val LONGEST_WAIT = 1.days
    }
}

class LookWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        applicationContext.container.watch.look()
        return Result.success()
    }
}

class TellWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        applicationContext.container.watch.tellInTheMorning()
        return Result.success()
    }
}

class LiveWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        applicationContext.container.watch.lookLive()
        return Result.success()
    }
}
