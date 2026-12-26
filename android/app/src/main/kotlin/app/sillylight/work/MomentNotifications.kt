package app.sillylight.work

import android.annotation.SuppressLint
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.os.Build
import android.os.SystemClock
import android.text.format.DateFormat
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.annotation.RequiresApi
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.graphics.drawable.IconCompat
import androidx.core.net.toUri
import app.sillylight.MainActivity
import app.sillylight.R
import app.sillylight.core.api.Moment
import app.sillylight.core.moments.LiveSays
import app.sillylight.core.moments.News
import app.sillylight.core.moments.liveColour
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
        val title = title(news.moment, name)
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

    /** Only as a Live Update. An ordinary notification that stays for hours would be in the way. */
    fun mayShowLive(): Boolean = HAS_LIVE_UPDATES && context.mayNotify(LIVE_CHANNEL) &&
        NotificationManagerCompat.from(context).canPostPromotedNotifications()

    /**
     * There is one place for it, so another moment takes the place of the one before. The chip has no words: a chance
     * without its hours says too little, and one with them does not fit.
     */
    @RequiresApi(Build.VERSION_CODES.BAKLAVA)
    @SuppressLint("MissingPermission") // `mayShowLive` has just been asked.
    fun showLive(moment: Moment, name: String?, says: LiveSays) {
        // Android 17 leaves every channel below this importance off the lock screen, so it is this one without its sound.
        val channel = NotificationChannel(LIVE_CHANNEL, context.getString(R.string.notify_live_channel), NotificationManager.IMPORTANCE_DEFAULT)
        channel.setSound(null, null)
        channel.enableVibration(false)
        channel.description = context.getString(R.string.notify_live_channel_about)
        manager.createNotificationChannel(channel)
        val notification = live(moment, title(moment, name), says)
        if (says.bar.isNotEmpty()) notification.setStyle(bar(moment, says))
        // The bar would tell a stranger how long it lasts.
        notification.setPublicVersion(live(moment, context.getString(R.string.notify_private_title), says).build())
        manager.notify(LIVE_TAG, 0, notification.build())
    }

    fun removeLive() = manager.cancel(LIVE_TAG, 0)

    @RequiresApi(Build.VERSION_CODES.BAKLAVA)
    private fun live(moment: Moment, title: String, says: LiveSays): NotificationCompat.Builder {
        val left = (says.until - clock.now()).inWholeMilliseconds.coerceAtLeast(1)
        val stop = LiveStopped.intent(context, moment.id, SystemClock.elapsedRealtime() + left)
        val made = LocalTimes(moment.timeZone).clock(says.madeAt, DateFormat.is24HourFormat(context))
        val builder = NotificationCompat.Builder(context, LIVE_CHANNEL)
            .setSmallIcon(R.drawable.ic_moments_selected)
            .setContentTitle(title)
            .setContentText(says.sentence)
            .setSubText(context.getString(R.string.notify_live_made, made))
            .setStyle(NotificationCompat.BigTextStyle().bigText(says.sentence))
            .setShowWhen(false)
            .setOngoing(true)
            .setRequestPromotedOngoing(true)
            // The first Android 16 only takes one that asks for a colour of its own, and every later version refuses that one.
            .setColorized(Build.VERSION.SDK_INT_FULL < Build.VERSION_CODES_FULL.BAKLAVA_1)
            .setOnlyAlertOnce(true)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setTimeoutAfter(left)
            .setDeleteIntent(stop)
            .setContentIntent(says.officialUrl?.let(::website) ?: open(moment.id))
        says.officialUrl?.let { builder.addAction(0, context.getString(R.string.now_warnings_read), website(it)) }
        return builder.addAction(0, context.getString(R.string.notify_live_stop), stop)
    }

    /** A minute of the moment is one step of the bar. */
    private fun bar(moment: Moment, says: LiveSays): NotificationCompat.ProgressStyle {
        val dark = context.resources.configuration.isNightModeActive
        val here = IconCompat.createWithResource(context, R.drawable.ic_notify_now).setTint(if (dark) Color.WHITE else Color.BLACK)
        return NotificationCompat.ProgressStyle()
            .setStyledByProgress(false) // It would fade the hours to come, and those are the ones that matter.
            .setProgressSegments(
                says.bar.map { NotificationCompat.ProgressStyle.Segment(it.hours * 60).setColor(liveColour(it.rain, dark).toArgb()) },
            )
            .setProgress((clock.now() - moment.window.from).inWholeMinutes.toInt().coerceAtLeast(0))
            .setProgressTrackerIcon(here)
    }

    private fun title(moment: Moment, name: String?) = name ?: context.datedSpan(LocalTimes(moment.timeZone), moment.window)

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

    private fun open(id: String) = activity(MainActivity.showing(context, id))
    private fun website(url: String) = activity(Intent(Intent.ACTION_VIEW, url.toUri()))

    private fun activity(intent: Intent): PendingIntent = PendingIntent.getActivity(
        context, 0, intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
}

/** Also puts the app's switch for them in the phone's settings, so it has to exist before anybody is sent there. */
fun Context.makeMomentsChannel() {
    val channel = NotificationChannel(CHANNEL, getString(R.string.notify_channel), NotificationManager.IMPORTANCE_DEFAULT)
    channel.description = getString(R.string.notify_channel_about)
    getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
}

fun Context.mayNotifyAboutMoments(): Boolean = mayNotify(CHANNEL)

private fun Context.mayNotify(channel: String): Boolean {
    val manager = getSystemService(NotificationManager::class.java)
    return manager.areNotificationsEnabled() &&
        manager.getNotificationChannel(channel)?.importance != NotificationManager.IMPORTANCE_NONE
}

/** Android 16. */
@get:ChecksSdkIntAtLeast(api = Build.VERSION_CODES.BAKLAVA)
internal val HAS_LIVE_UPDATES = Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA

private const val CHANNEL = "moments"
private const val LIVE_CHANNEL = "moments-while-on"
private const val LIVE_TAG = "moments-live"
