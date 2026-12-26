package app.sillylight.widget

import android.appwidget.AppWidgetManager
import android.content.Context
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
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
import app.sillylight.core.api.Reply
import app.sillylight.wallpaper.hasSkyWallpaper
import app.sillylight.wallpaper.redrawSkyWallpaper
import java.util.concurrent.TimeUnit
import kotlin.time.Duration
import kotlin.time.Duration.Companion.minutes
import kotlin.time.toJavaDuration
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Android calls it when a widget is put on a home screen, after a restart, and when the last widget is taken off. */
class ForecastWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = ForecastWidget()

    override fun onUpdate(context: Context, appWidgetManager: AppWidgetManager, appWidgetIds: IntArray) {
        super.onUpdate(context, appWidgetManager, appWidgetIds)
        context.askEveryHour()
    }

    override fun onDisabled(context: Context) {
        super.onDisabled(context)
        WorkManager.getInstance(context).cancelUniqueWork(NEXT_CHANGE)
        context.stopAskingUnlessShown()
    }
}

/**
 * Runs about once an hour while there is a widget or our sky is the wallpaper, and when what a widget shows stops being
 * true.
 */
class WidgetWork(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        applicationContext.askForForecast()
        redrawSkyWallpaper() // First: drawing the widgets arranges the next work, which replaces this one.
        applicationContext.redrawWidgets()
        // Android does not say goodbye to a wallpaper that it gave up on after a crash.
        applicationContext.stopAskingUnlessShown()
        // Without a new forecast the next hour tries again.
        return Result.success()
    }
}

internal fun Context.askEveryHour() {
    val hourly = PeriodicWorkRequestBuilder<WidgetWork>(1, TimeUnit.HOURS)
        .setConstraints(Constraints(requiredNetworkType = NetworkType.CONNECTED)).build()
    WorkManager.getInstance(this).enqueueUniquePeriodicWork(HOURLY, ExistingPeriodicWorkPolicy.KEEP, hourly)
}

/** The widgets and the wallpaper share that work, so neither may stop it while the other is on the home screen. */
internal fun Context.stopAskingUnlessShown() {
    if (!hasWidgets() && !hasSkyWallpaper()) WorkManager.getInstance(this).cancelUniqueWork(HOURLY)
}

/** This may replace the very work that asked for the drawing, which has nothing left to do by then. */
internal fun Context.redrawWidgetsIn(time: Duration) {
    val next = OneTimeWorkRequestBuilder<WidgetWork>().setInitialDelay(time.toJavaDuration()).build()
    WorkManager.getInstance(this).enqueueUniqueWork(NEXT_CHANGE, ExistingWorkPolicy.REPLACE, next)
}

/** Into the copy that the app keeps, unless that one is new enough. */
internal suspend fun Context.askForForecast(): Unit = with(container) {
    val cell = whereabouts.value.value.place?.cell ?: return
    val question = api.forecast(cell)
    val copy = withContext(Dispatchers.IO) { replies.load(question.key, question.serializer, clock.now()) }
    if (copy != null && clock.now() - copy.at < NEW_ENOUGH) return
    val reply = question.ask() as? Reply.Ok ?: return
    // Somebody may have deleted their data or gone elsewhere while we waited.
    if (whereabouts.value.value.place?.cell == cell) withContext(Dispatchers.IO) { replies.save(question.key, reply.text, clock.now()) }
}

/** Two of these can run within an hour, and one question is enough. */
private val NEW_ENOUGH = 50.minutes

private const val HOURLY = "widget hourly"
private const val NEXT_CHANGE = "widget next change"
