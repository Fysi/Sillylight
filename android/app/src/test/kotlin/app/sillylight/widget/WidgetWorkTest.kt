package app.sillylight.widget

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProviderInfo
import android.content.ComponentName
import android.content.Intent
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import androidx.core.view.descendants
import androidx.work.NetworkType
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.testing.TestListenableWorkerBuilder
import androidx.work.testing.WorkManagerTestInitHelper
import app.sillylight.AppContainer
import app.sillylight.Deletion
import app.sillylight.Fixtures
import app.sillylight.R
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import java.util.concurrent.TimeUnit
import kotlin.time.Duration
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf

@RunWith(RobolectricTestRunner::class)
class WidgetWorkTest {
    private val forecast = fixture(Forecast.serializer(), "forecast")
    private val asked get() = app.fixtures.asked.count { it == "GET /v1/forecast" }
    private val manager = AppWidgetManager.getInstance(app)
    private val work get() = WorkManager.getInstance(app)

    @Before fun aPlaceAndAWorkManager() {
        WorkManagerTestInitHelper.initializeTestWorkManager(app)
        runBlocking { app.container.whereabouts.update { it.copy(place = AppContainer.GREENWICH) } }
    }

    /** Glance goes on drawing for a while. If the test ends in the middle of that, it never draws in this process again. */
    @After fun nothingIsDrawnAnyMore() {
        work.cancelAllWorkByTag("androidx.glance.session.SessionWorker")
        repeat(40) {
            shadowOf(Looper.getMainLooper()).idleFor(5, TimeUnit.MILLISECONDS)
            Thread.sleep(5)
        }
    }

    private fun shown() = runBlocking { app.onWidget() }
    private fun runs() = runBlocking { TestListenableWorkerBuilder<WidgetWork>(app).build().doWork() }

    /** A copy that the phone got this long ago. */
    private fun copyFrom(age: Duration) = with(app.container) {
        replies.save(api.forecast(AppContainer.GREENWICH.cell).key, app.fixtures.reply("forecast"), clock.now() - age)
    }

    @Test fun `it shows the copy that the app keeps, and asks nobody for it`() {
        assertEquals(OnWidget.TooOld, shown())
        copyFrom(10.minutes)
        assertEquals(forecast.headline.text, (shown() as OnWidget.Forecast).says.sentence)
        copyFrom(3.hours)
        assertEquals(OnWidget.TooOld, shown())
        assertEquals(0, asked)
    }

    @Test fun `its work fetches a new forecast into that copy, but not when there is one`() {
        runs()
        assertEquals(1, asked)
        assertTrue(shown() is OnWidget.Forecast)
        runs()
        assertEquals(1, asked)
        copyFrom(50.minutes)
        runs()
        assertEquals(2, asked)
    }

    @Test fun `without a connection the copy stays`() {
        copyFrom(90.minutes)
        app.fixtures.brokenWith = 0
        runs()
        assertEquals("no jokes about a forecast that nobody could check", forecast.headline.plain, (shown() as OnWidget.Forecast).says.sentence)
    }

    @Test fun `without a place it asks nobody and says what to do`() {
        runBlocking { app.container.whereabouts.forget() }
        runs()
        assertEquals(0, asked)
        assertEquals(OnWidget.NoPlace, shown())
    }

    @Test fun `it follows the settings`() {
        copyFrom(1.minutes)
        runBlocking { app.container.settings.update { it.copy(plainWords = true) } }
        val content = shown() as OnWidget.Forecast
        assertEquals(forecast.headline.plain, content.says.sentence)
        assertEquals("in the wallpaper's colours", null, content.seed)
        runBlocking { app.container.settings.update { it.copy(wallpaperColours = false) } }
        assertNotNull((shown() as OnWidget.Forecast).seed)
    }

    /** What Android tells the widget, the way it does. Called directly, Glance fails in the background and takes a later test with it. */
    private fun android(action: String, vararg widgets: Int) {
        val to = ComponentName(app, ForecastWidgetReceiver::class.java)
        app.sendBroadcast(Intent(action).setComponent(to).putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, widgets))
        shadowOf(Looper.getMainLooper()).idle()
    }

    private fun hourly() = work.getWorkInfosForUniqueWork("widget hourly").get().map { it.state }

    @Test fun `it works only while there is a widget on a home screen`() {
        assertEquals(emptyList<WorkInfo.State>(), hourly())
        android(AppWidgetManager.ACTION_APPWIDGET_UPDATE, 1)
        android(AppWidgetManager.ACTION_APPWIDGET_UPDATE, 1, 2)
        assertEquals("one for all widgets", listOf(WorkInfo.State.ENQUEUED), hourly())
        val info = work.getWorkInfosForUniqueWork("widget hourly").get().single()
        assertEquals(1.hours.inWholeMilliseconds, info.periodicityInfo!!.repeatIntervalMillis)
        assertEquals(NetworkType.CONNECTED, info.constraints.requiredNetworkType)
        app.redrawWidgetsIn(1.hours)
        android(AppWidgetManager.ACTION_APPWIDGET_DISABLED)
        assertEquals(listOf(WorkInfo.State.CANCELLED), hourly())
        assertEquals(listOf(WorkInfo.State.CANCELLED), work.getWorkInfosForUniqueWork("widget next change").get().map { it.state })
    }

    private fun View.texts() = (sequenceOf(this) + (this as? ViewGroup)?.descendants.orEmpty())
        .filterIsInstance<TextView>().map { it.text.toString() }.toList()

    /** Lets Glance's own work run until the widget on the home screen shows [text]. */
    private fun waitFor(id: Int, text: String) {
        repeat(1000) {
            shadowOf(Looper.getMainLooper()).idleFor(5, TimeUnit.MILLISECONDS)
            if (text in shadowOf(manager).getViewFor(id)?.texts().orEmpty()) return
            Thread.sleep(5)
        }
        throw AssertionError("never saw $text, only ${shadowOf(manager).getViewFor(id)?.texts()}")
    }

    /** The number of a widget on the home screen that shows the forecast. */
    private fun aWidget(): Int {
        copyFrom(1.minutes)
        val id = ++widgets
        shadowOf(manager).addBoundWidget(id, AppWidgetProviderInfo().apply { provider = ComponentName(app, ForecastWidgetReceiver::class.java) })
        android(AppWidgetManager.ACTION_APPWIDGET_UPDATE, id)
        waitFor(id, "10% rain")
        return id
    }

    @Test fun `it is drawn again when this hour is over`() {
        aWidget()
        val next = work.getWorkInfosForUniqueWork("widget next change").get().last()
        assertEquals(WorkInfo.State.ENQUEUED, next.state)
        assertEquals((Instant.parse("2026-12-25T10:00:00Z") - Fixtures.NOW).inWholeMilliseconds.toDouble(), next.initialDelayMillis.toDouble(), 60_000.0)
    }

    @Test fun `deleting my data clears the widget on the home screen`() {
        val id = aWidget()
        app.container.deleteMyData()
        waitFor(id, app.getString(R.string.widget_choose))
        app.container.deletion.await("the end") { it is Deletion.Done }
        assertEquals(OnWidget.NoPlace, shown())
        assertFalse(shadowOf(manager).getViewFor(id).texts().any { "rain" in it })
    }

    @Test fun `another place on the phone is another place on the widget`() {
        copyFrom(1.minutes)
        runBlocking { app.container.whereabouts.update { it.copy(place = Place("Oban", PlaceKind.Settlement, CellPoint(56.41, -5.47))) } }
        assertEquals("not the weather in Greenwich", OnWidget.TooOld, shown())
    }

    private companion object {
        /** Glance remembers the widgets of earlier tests by their numbers. */
        var widgets = 10
    }
}
