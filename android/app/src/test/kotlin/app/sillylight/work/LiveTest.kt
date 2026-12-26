package app.sillylight.work

import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.os.Looper
import android.service.notification.StatusBarNotification
import androidx.work.NetworkType
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.testing.WorkManagerTestInitHelper
import app.sillylight.AppContainer
import app.sillylight.Deletion
import app.sillylight.Fixtures
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.ApiJson
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Moments
import app.sillylight.core.api.Mood
import app.sillylight.core.api.Reply
import app.sillylight.core.api.Window
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.install.asked
import app.sillylight.core.load.Screen
import app.sillylight.ui.PHONE
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import app.sillylight.ui.moments.MomentViewModel
import java.time.Duration
import java.util.TimeZone
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.Instant
import kotlin.time.TimeSource
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadows.ShadowNotificationManager

/** The switch for Live Updates in the phone's settings, which Robolectric does not have. */
@Implements(NotificationManager::class)
class LiveUpdatesSwitch : ShadowNotificationManager() {
    @Implementation(minSdk = 36) fun canPostPromotedNotifications() = on

    companion object {
        var on = true
    }
}

/** The moment that is on now, from saving it to the notification that Android gets. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36, 37], qualifiers = PHONE, shadows = [LiveUpdatesSwitch::class])
class LiveTest {
    private val container get() = app.container
    private val manager get() = app.getSystemService(NotificationManager::class.java)
    private val onShow: StatusBarNotification? get() = manager.activeNotifications.singleOrNull { it.tag == "moments-live" }
    private val shown: Notification get() = onShow!!.notification
    private val home = TimeZone.getDefault()

    /** Begun 12 minutes ago, until 1pm. The invented day is dry until 5pm. */
    private val barbecue = moment("barbecue", "2026-12-25T09:00:00Z")

    private fun moment(id: String, from: String, hours: Int = 4) = fixture(Moments.serializer(), "moments").moments[0]
        .copy(id = id, window = Instant.parse(from).let { Window(it, it + hours.hours) })

    @Before fun phoneInLondon() = TimeZone.setDefault(TimeZone.getTimeZone("Europe/London"))

    @After fun putBack() {
        TimeZone.setDefault(home)
        LiveUpdatesSwitch.on = true
    }

    private fun theServerSays(vararg moments: Moment) {
        app.fixtures.instead["GET /v1/moments"] = ApiJson.encodeToString(Moments.serializer(), Moments(moments.toList()))
    }

    private fun theForecastIs(change: Forecast.() -> Forecast) {
        app.fixtures.instead["GET /v1/forecast"] =
            ApiJson.encodeToString(Forecast.serializer(), fixture(Forecast.serializer(), "forecast").change())
    }

    private fun watching(vararg moments: Moment) = runBlocking {
        theServerSays(*moments)
        assertTrue(container.watch.start(moments[0].asked, MomentLabel("Barbecue", "Rose Cottage")) is Reply.Ok)
    }

    private fun look(app: AppContainer = container) = runBlocking { app.watch.lookLive() }

    private fun live(vararg moments: Moment) {
        watching(*moments)
        look()
    }

    private val Notification.title get() = extras.getCharSequence(Notification.EXTRA_TITLE).toString()
    private val Notification.text get() = extras.getCharSequence(Notification.EXTRA_TEXT).toString()
    private val Notification.under get() = extras.getCharSequence(Notification.EXTRA_SUB_TEXT).toString()
    private val Notification.bar get() = Notification.Builder.recoverBuilder(app, this).style as? Notification.ProgressStyle
    private val Notification.buttons get() = actions.map { it.title.toString() }

    private fun send(intent: PendingIntent) {
        intent.send()
        shadowOf(Looper.getMainLooper()).idle()
    }

    private fun until(what: String, done: () -> Boolean) {
        val started = TimeSource.Monotonic.markNow()
        while (!done()) {
            shadowOf(Looper.getMainLooper()).idle()
            check(started.elapsedNow() < 10.seconds) { "$what never came" }
            Thread.sleep(5)
        }
    }

    private val work: WorkInfo?
        get() = WorkManager.getInstance(app).getWorkInfosForUniqueWork(Timetable.LIVE).get().singleOrNull { !it.state.isFinished }

    private fun assertNext(expected: Instant) {
        val at = container.clock.now() + (work!!.nextScheduleTimeMillis - System.currentTimeMillis()).milliseconds
        assertTrue("$at", (expected - at).absoluteValue < 30.seconds)
    }

    @Test fun `Android may put it on the lock screen, and it is silent`() {
        live(barbecue)
        for (one in listOf(shown, shown.publicVersion!!)) {
            assertTrue(one.hasPromotableCharacteristics())
            assertTrue(one.flags and Notification.FLAG_ONGOING_EVENT != 0)
            assertEquals("nothing in the chip that could go out of date", null, one.shortCriticalText)
            assertFalse(one.extras.getBoolean(Notification.EXTRA_SHOW_WHEN))
        }
        val channel = manager.getNotificationChannel(shown.channelId)
        assertEquals("a lower one is not on the lock screen", NotificationManager.IMPORTANCE_DEFAULT, channel.importance)
        assertEquals(null, channel.sound)
        assertEquals(false, channel.shouldVibrate())
        val left = shown.timeoutAfter.milliseconds
        assertTrue("three hours after we got it: $left", (3.hours - left).absoluteValue < 30.seconds)
    }

    @Test fun `it says what they call it, our sentence, how old that is, and the hours`() {
        live(barbecue)
        assertEquals("Barbecue", shown.title)
        assertEquals("Dry for the new bike, wet for the washing up.", shown.text)
        assertEquals("Forecast from 6am", shown.under)
        assertEquals("Stop showing", shown.buttons.single())
        val bar = shown.bar!!
        assertEquals(240, bar.progressMax)
        assertEquals(12, bar.progress)
        assertFalse(bar.isStyledByProgress)
        assertNotNull(bar.progressTrackerIcon)
        assertEquals("moment", shadowOf(shown.contentIntent).savedIntent.extras!!.keySet().single())
    }

    @Test fun `plain wording holds here too`() {
        runBlocking { container.settings.update { it.copy(plainWords = true) } }
        live(barbecue)
        assertEquals("Dry until about 5pm, then rain.", shown.text)
    }

    @Test fun `a locked phone shows neither its name nor its hours`() {
        live(barbecue)
        assertEquals(Notification.VISIBILITY_PRIVATE, shown.visibility)
        val public = shown.publicVersion!!
        assertEquals("Something you are watching", public.title)
        assertEquals("Dry for the new bike, wet for the washing up.", public.text)
        assertNull("the bar has the hours", public.bar)
        for (part in listOf(public.extras.toString(), public.toString(), onShow!!.key)) assertFalse(part, "Barbecue" in part || "Rose" in part)
        assertFalse("the place is nowhere at all", "Rose" in shown.extras.toString())
    }

    @Test fun `in a hazard there is no bar, and the way leads to the official warnings`() {
        theForecastIs { copy(officialFirst = true) }
        live(barbecue)
        assertNull(shown.bar)
        assertTrue(shown.hasPromotableCharacteristics())
        assertEquals("Dry until about 5pm, then rain.", shown.text)
        assertEquals(listOf("Read the official warnings", "Stop showing"), shown.buttons)
        for (tap in listOf(shown.contentIntent, shown.actions[0].actionIntent)) {
            val intent = shadowOf(tap).savedIntent
            assertEquals(Intent.ACTION_VIEW, intent.action)
            assertEquals("https://weather.metoffice.gov.uk/warnings-and-advice/uk-warnings", intent.dataString)
        }
        theForecastIs { copy(mood = Mood.Hazard) }
        container.replies.delete(container.api.forecast(barbecue.cell).key)
        look()
        assertNull(shown.bar)
    }

    private fun staysAwayAfter(button: (Notification) -> PendingIntent) {
        live(barbecue)
        send(button(shown))
        until("the end of it") { onShow == null }
        look()
        assertNull(onShow)
        // Looking at it in the app writes to the same file. Its screen is on the main thread, so from here on only
        // another start of the app may block that.
        MomentViewModel(container, barbecue.id).state.await("the moment") { (it.moment as? Screen.Shown)?.value != null }
        look(AppContainer(app, app.fixtures.backend()))
        assertNull(onShow)
    }

    @Test fun `swiped away stays away, also after they looked at it in the app and after a restart`() = staysAwayAfter { it.deleteIntent }

    @Test fun `so does one that they stopped with its button`() = staysAwayAfter { it.actions.last().actionIntent }

    @Test fun `taken away by Android because its time was up, it may come back`() {
        live(barbecue)
        val gone = shown.deleteIntent
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(shown.timeoutAfter + 1))
        send(gone)
        Thread.sleep(200)
        assertFalse(container.watch.following.value.moments[barbecue.id]?.liveStopped == true)
    }

    @Test fun `looking at the moment in the app leaves it where it is`() {
        live(barbecue)
        MomentViewModel(container, barbecue.id).state.await("the moment") { (it.moment as? Screen.Fresh)?.value != null }
        assertNotNull(onShow)
    }

    @Test fun `there is one place for it`() {
        live(barbecue, moment("later", "2026-12-25T10:00:00Z"))
        assertEquals("Barbecue", shown.title)
        theServerSays(barbecue, moment("cake", "2026-12-25T09:00:00Z", hours = 1))
        runBlocking { container.watch.look() }
        assertEquals("Fri 25 Dec, 9am to 10am", shown.title)
    }

    @Test fun `an hour before, and not sooner`() {
        watching(moment("later", "2026-12-25T11:00:00Z"))
        look()
        assertNull(onShow)
        assertFalse("nobody asks for hours that nobody sees", "GET /v1/forecast" in app.fixtures.asked)
        assertNext(Instant.parse("2026-12-25T10:00:00Z"))
        assertEquals(NetworkType.CONNECTED, work!!.constraints.requiredNetworkType)
        live(moment("soon", "2026-12-25T10:00:00Z"))
        assertEquals(0, shown.bar!!.progress)
    }

    @Test fun `it looks every half hour, and a new moment that is on now does not wait`() {
        watching(barbecue)
        assertNext(Fixtures.NOW)
        WorkManagerTestInitHelper.getTestDriver(app)!!.run {
            val id = work!!.id
            setInitialDelayMet(id)
            setAllConstraintsMet(id)
        }
        until("the first one") { onShow != null && work?.state == WorkInfo.State.ENQUEUED }
        assertNext(Fixtures.NOW + 30.minutes)
        assertEquals(1, app.fixtures.asked.count { it == "GET /v1/forecast" })
        runBlocking { container.watch.look() }
        assertEquals("the hours are new enough", 1, app.fixtures.asked.count { it == "GET /v1/forecast" })
    }

    @Test fun `without new hours the last ones stay, and it tries again later`() {
        live(barbecue)
        app.fixtures.brokenWith = 503
        look()
        assertNotNull(onShow)
        assertNext(Fixtures.NOW + 30.minutes)
    }

    @Test fun `without a connection the dot still moves on, and the joke goes when it is old`() {
        live(barbecue)
        app.fixtures.brokenWith = 503
        val key = container.api.forecast(barbecue.cell).key
        container.replies.save(key, app.fixtures.reply("forecast"), Fixtures.NOW - 70.minutes)
        WorkManagerTestInitHelper.getTestDriver(app)!!.setInitialDelayMet(work!!.id)
        until("the new drawing") { shown.text == "Dry until about 5pm, then rain." }
    }

    @Test fun `sent away while the list on the phone cannot be read, it does not come back with the next one`() {
        live(barbecue)
        container.replies.clear()
        send(shown.deleteIntent)
        until("the end of it") { onShow == null }
        runBlocking { container.watch.look() }
        look()
        assertNull(onShow)
    }

    @Test fun `stopping to watch takes it away, even if the new list does not come`() {
        live(barbecue)
        app.fixtures.instead["GET /v1/moments"] = "broken"
        runBlocking { container.watch.stop(barbecue.id) }
        assertNull(onShow)
    }

    @Test fun `deleting my data takes it away and stops the work`() {
        live(barbecue)
        container.deleteMyData()
        container.deletion.await("the end of it") { it == Deletion.Done }
        assertNull(onShow)
        assertNull(work)
    }

    @Test fun `nothing without permission, and it comes when they say yes`() {
        shadowOf(manager).setNotificationsEnabled(false)
        live(barbecue)
        assertNull(onShow)
        assertFalse("GET /v1/forecast" in app.fixtures.asked)
        shadowOf(manager).setNotificationsEnabled(true)
        runBlocking { container.watch.answeredAboutNews() }
        assertNext(Fixtures.NOW)
        look()
        assertNotNull(onShow)
    }

    @Test fun `where Live Updates are switched off there is no ordinary notification instead`() {
        live(barbecue)
        LiveUpdatesSwitch.on = false
        look()
        assertNull(onShow)
    }

    @Test @Config(sdk = [31, 35]) fun `before Android 16 there is nothing at all`() {
        live(barbecue)
        assertNull(onShow)
        assertNull(work)
        assertFalse("GET /v1/forecast" in app.fixtures.asked)
    }
}
