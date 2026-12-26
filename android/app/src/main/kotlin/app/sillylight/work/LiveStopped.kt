package app.sillylight.work

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.SystemClock
import app.sillylight.container
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

/** They swiped a moment off the lock screen or tapped "Stop showing". */
class LiveStopped : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val id = intent.getStringExtra(MOMENT) ?: return
        // Android can also send this when it takes one away because its time was up, and then it may come back.
        if (SystemClock.elapsedRealtime() >= intent.getLongExtra(TIME_IS_UP, 0)) return
        val pending = goAsync()
        CoroutineScope(Dispatchers.Default).launch {
            try {
                context.container.watch.stopLive(id)
            } finally {
                pending.finish()
            }
        }
    }

    companion object {
        private const val MOMENT = "moment"
        private const val TIME_IS_UP = "time-is-up"

        /** [timeIsUp] is by the clock that counts from the last restart. */
        fun intent(context: Context, id: String, timeIsUp: Long): PendingIntent = PendingIntent.getBroadcast(
            context, 0,
            Intent(context, LiveStopped::class.java).setIdentifier(id).putExtra(MOMENT, id).putExtra(TIME_IS_UP, timeIsUp),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }
}
