package app.sillylight.work

import android.annotation.SuppressLint
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import app.sillylight.MainActivity
import app.sillylight.R
import app.sillylight.core.moments.News
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.moments.datedSpan
import kotlin.time.Clock

/**
 * What a moment has to say while the app is closed. A locked phone shows the server's sentence and not what they
 * call it, and a notification never says where.
 */
internal class MomentNotifications(private val context: Context, private val clock: Clock) {
    private val manager = context.getSystemService(NotificationManager::class.java)

    /** Not when they refused, and not when they have switched this kind off in the phone's settings. */
    fun areAllowed(): Boolean = context.mayNotifyAboutMoments()

    fun isOnShow(news: News): Boolean = manager.activeNotifications.any { it.tag == news.moment.id && it.id == news.number }

    /** [quietly] is for all but the last of several at once. */
    @SuppressLint("MissingPermission") // `areAllowed` has just been asked, and without it Android does nothing.
    fun show(news: News, name: String?, plainWords: Boolean, quietly: Boolean) {
        context.makeMomentsChannel()
        val title = name ?: context.datedSpan(LocalTimes(news.moment.timeZone), news.moment.window)
        val words = news.notice.line.shown(plainWords)
        val notification = notification(news, title, words)
            .setSilent(quietly)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setPublicVersion(notification(news, context.getString(R.string.notify_private_title), words).build())
            .build()
        manager.notify(news.moment.id, news.number, notification)
    }

    /** They stopped watching it, or are looking at it now. */
    fun remove(id: String) {
        for (shown in manager.activeNotifications) if (shown.tag == id) manager.cancel(shown.tag, shown.id)
    }

    fun removeAll() = manager.cancelAll()

    private fun notification(news: News, title: String, words: String) = NotificationCompat.Builder(context, CHANNEL)
        .setSmallIcon(R.drawable.ic_moments_selected)
        .setContentTitle(title)
        .setContentText(words)
        .setStyle(NotificationCompat.BigTextStyle().bigText(words))
        .setWhen(news.notice.at.toEpochMilliseconds())
        .setShowWhen(true)
        .setOnlyAlertOnce(true)
        .setAutoCancel(true)
        .setContentIntent(open(news.moment.id))
        // Once the moment has begun it is old news.
        .setTimeoutAfter((news.moment.window.from - clock.now()).inWholeMilliseconds)

    private fun open(id: String): PendingIntent {
        val intent = MainActivity.showing(context, id).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
}

/** Also puts the app's switch for them in the phone's settings, so it has to exist before anybody is sent there. */
fun Context.makeMomentsChannel() {
    val channel = NotificationChannel(CHANNEL, getString(R.string.notify_channel), NotificationManager.IMPORTANCE_DEFAULT)
    channel.description = getString(R.string.notify_channel_about)
    getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
}

fun Context.mayNotifyAboutMoments(): Boolean {
    val manager = getSystemService(NotificationManager::class.java)
    return manager.areNotificationsEnabled() &&
        manager.getNotificationChannel(CHANNEL)?.importance != NotificationManager.IMPORTANCE_NONE
}

private const val CHANNEL = "moments"
