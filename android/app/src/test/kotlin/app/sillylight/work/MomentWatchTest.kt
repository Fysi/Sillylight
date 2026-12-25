package app.sillylight.work

import android.Manifest
import android.app.Notification
import android.app.NotificationManager
import android.content.pm.PackageManager
import android.os.Looper
import android.service.notification.StatusBarNotification
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.core.app.ActivityScenario
import androidx.work.NetworkType
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.testing.WorkManagerTestInitHelper
import app.sillylight.AppContainer
import app.sillylight.Deletion
import app.sillylight.Fixtures
import app.sillylight.MainActivity
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.ApiJson
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Moments
import app.sillylight.core.api.Notice
import app.sillylight.core.api.NoticeKind
import app.sillylight.core.api.Reply
import app.sillylight.core.api.Sentence
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.install.asked
import app.sillylight.core.load.Screen
import app.sillylight.core.moments.Following
import app.sillylight.ui.PHONE
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import app.sillylight.ui.moments.MomentViewModel
import java.io.File
import java.util.TimeZone
import kotlin.time.Duration.Companion.days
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
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** From the server's list to what is on the lock screen, with the real stores, work and notifications of Android. */
@RunWith(RobolectricTestRunner::class)
@Config(qualifiers = PHONE)
class MomentWatchTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val container get() = app.container
    private val manager get() = app.getSystemService(NotificationManager::class.java)
    private val onShow: List<StatusBarNotification> get() = manager.activeNotifications.toList()
    private val moment get() = fixture(Moments.serializer(), "moments").moments[0]
    private val home = TimeZone.getDefault()

    @Before fun phoneInLondon() = TimeZone.setDefault(TimeZone.getTimeZone("Europe/London"))
    @After fun putTheClockBack() = TimeZone.setDefault(home)

    private fun Moment.with(notices: Int) = copy(
        notices = List(notices) { Notice(NoticeKind.entries[it], Fixtures.NOW - (9 - it).hours, Sentence("News $it, wittily.", "News $it.")) },
    )

    private fun theServerSays(vararg moments: Moment) {
        app.fixtures.instead["GET /v1/moments"] = ApiJson.encodeToString(Moments.serializer(), Moments(moments.toList()))
    }

    /** Looking needs an install, and the first moment makes one. */
    private fun watching(vararg moments: Moment) = runBlocking {
        theServerSays(*moments)
        assertTrue(container.watch.start(moment.asked, MomentLabel("Gran's 80th", "Rose Cottage")) is Reply.Ok)
    }

    private fun look(app: AppContainer = container) = runBlocking { app.watch.look() }

    private val Notification.title get() = extras.getCharSequence(Notification.EXTRA_TITLE).toString()
    private val Notification.text get() = extras.getCharSequence(Notification.EXTRA_TEXT).toString()

    private fun work(name: String): WorkInfo? =
        WorkManager.getInstance(app).getWorkInfosForUniqueWork(name).get().singleOrNull { !it.state.isFinished }

    /** When it is due by the clock of the fixtures. */
    private fun WorkInfo.at(): Instant = container.clock.now() + (nextScheduleTimeMillis - System.currentTimeMillis()).milliseconds

    private fun assertAbout(expected: Instant, actual: Instant) = assertTrue("$actual", (expected - actual).absoluteValue < 30.seconds)

    /** Lets the test's list of work run the [name]d work now, and waits until [done]. */
    private fun run(name: String, done: () -> Boolean) {
        val id = work(name)!!.id
        val driver = WorkManagerTestInitHelper.getTestDriver(app)!!
        if (name == Timetable.LOOK) driver.setPeriodDelayMet(id) else driver.setInitialDelayMet(id)
        driver.setAllConstraintsMet(id)
        val started = TimeSource.Monotonic.markNow()
        while (!done()) {
            shadowOf(Looper.getMainLooper()).idle()
            check(started.elapsedNow() < 10.seconds) { "$name never finished" }
            Thread.sleep(5)
        }
    }

    // News.

    @Test fun `each notice is shown once in its life`() {
        watching(moment.with(notices = 1))
        val shown = onShow.single()
        assertEquals("News 0, wittily.", shown.notification.text)
        assertEquals("Gran's 80th", shown.notification.title)
        look()
        assertSame("not a second time", shown.notification, onShow.single().notification)
        manager.cancelAll()
        look()
        assertEquals("they have seen it and swiped it away", emptyList<StatusBarNotification>(), onShow)
        theServerSays(moment.with(notices = 2))
        look()
        assertEquals("News 1, wittily.", onShow.single().notification.text)
    }

    @Test fun `it is shown once even if the app dies before that is written down`() {
        watching(moment.with(notices = 1))
        val shown = onShow.single().notification
        // As if it had died in between: the notification is there and the count is not.
        val file = File(app.noBackupFilesDir, "private/following.json")
        assertTrue(file.delete())
        val restarted = AppContainer(app, app.fixtures.backend())
        assertEquals(Following(), restarted.watch.following.value)
        look(restarted)
        assertSame(shown, onShow.single().notification)
        manager.cancelAll()
        look(restarted)
        assertEquals("and now it is written down", 0, onShow.size)
    }

    @Test fun `of several at once only the newest makes a sound`() {
        watching(moment.with(notices = 3))
        assertEquals(3, onShow.size)
        val loud = onShow.map { it.notification }.filter { it.groupAlertBehavior == Notification.GROUP_ALERT_ALL }
        assertEquals(listOf("News 2, wittily."), loud.map { it.text })
    }

    @Test fun `plain wording holds for notifications too`() {
        runBlocking { container.settings.update { it.copy(plainWords = true) } }
        watching(moment.with(notices = 1))
        assertEquals("News 0.", onShow.single().notification.text)
    }

    @Test fun `news of the night comes in the morning`() {
        TimeZone.setDefault(TimeZone.getTimeZone("Pacific/Auckland")) // Where the fixtures' 09:12 is 22:12.
        watching(moment.with(notices = 1))
        assertEquals(0, onShow.size)
        assertAbout(Instant.parse("2026-12-25T18:00:00Z"), work(Timetable.TELL)!!.at())
        TimeZone.setDefault(TimeZone.getTimeZone("Europe/London"))
        app.fixtures.brokenWith = 0 // In flight mode, too.
        run(Timetable.TELL) { onShow.size == 1 && work(Timetable.TELL) == null }
    }

    @Test fun `news that cannot wait comes at night`() {
        TimeZone.setDefault(TimeZone.getTimeZone("Pacific/Auckland"))
        val soon = Fixtures.NOW + 5.hours
        watching(moment.with(notices = 1).copy(window = moment.window.copy(from = soon, to = soon + 2.hours)))
        assertEquals(1, onShow.size)
    }

    @Test fun `nothing is said about a moment that has begun`() {
        watching(moment.with(notices = 1).copy(window = moment.window.copy(from = Fixtures.NOW - 1.hours)))
        assertEquals(0, onShow.size)
    }

    @Test fun `it goes away by itself when the moment begins`() {
        watching(moment.with(notices = 1))
        val left = onShow.single().notification.timeoutAfter.milliseconds
        assertTrue("$left", (moment.window.from - Fixtures.NOW - left).absoluteValue < 30.seconds)
    }

    @Test fun `without permission everything works and nothing is lost`() {
        shadowOf(manager).setNotificationsEnabled(false)
        watching(moment.with(notices = 1))
        assertEquals(0, onShow.size)
        assertNotNull(work(Timetable.LOOK))
        shadowOf(manager).setNotificationsEnabled(true)
        look()
        assertEquals("they changed their mind", 1, onShow.size)
    }

    // Privacy.

    @Test fun `a locked phone shows neither its name nor its place`() {
        watching(moment.with(notices = 1))
        val shown = onShow.single()
        assertEquals(Notification.VISIBILITY_PRIVATE, shown.notification.visibility)
        val public = shown.notification.publicVersion!!
        assertEquals("Something you are watching", public.title)
        assertEquals("News 0, wittily.", public.text)
        for (part in listOf(public.extras.toString(), public.toString(), shown.tag, shown.key)) assertFalse(part, "Gran" in part || "Rose" in part)
        assertFalse("the place is nowhere at all", "Rose" in shown.notification.extras.toString())
        assertEquals("only the server's id goes along", setOf("moment"), shadowOf(shown.notification.contentIntent).savedIntent.extras!!.keySet())
    }

    @Test fun `without a name it goes by its day and hours`() {
        theServerSays(moment.with(notices = 1))
        runBlocking { container.watch.start(moment.asked, MomentLabel(null, "Rose Cottage")) }
        assertEquals("Fri 1 Jan, 12pm to 4pm", onShow.single().notification.title)
    }

    // Tapping.

    @Test fun `a tap opens that moment`() {
        watching(moment.with(notices = 1))
        val tap = shadowOf(onShow.single().notification.contentIntent)
        assertTrue(tap.isActivity && tap.isImmutable)
        ActivityScenario.launch<MainActivity>(tap.savedIntent).use {
            compose.waitUntil(10_000) { compose.onAllNodes(hasText("What we have said so far")).fetchSemanticsNodes().isNotEmpty() }
            assertEquals("and it has been read", 0, onShow.size)
            it.recreate()
            compose.waitUntil(10_000) { compose.onAllNodes(hasText("What we have said so far")).fetchSemanticsNodes().isNotEmpty() }
        }
    }

    @Test fun `what is on the screen needs no notification`() {
        watching(moment)
        theServerSays(moment.with(notices = 1))
        app.container.replies.delete("moments")
        MomentViewModel(container, moment.id).state.await("the news") { (it.moment as? Screen.Fresh)?.value?.notices?.size == 1 }
        look()
        assertEquals(0, onShow.size)
    }

    // Work.

    @Test fun `it looks when the server says, and only with a connection`() {
        watching(moment.copy(nextLookAt = Fixtures.NOW + 4.hours), moment.copy(id = "later", nextLookAt = Fixtures.NOW + 9.days))
        val look = work(Timetable.LOOK)!!
        assertAbout(Fixtures.NOW + 4.hours, look.at())
        assertEquals(NetworkType.CONNECTED, look.constraints.requiredNetworkType)
        theServerSays(moment.with(notices = 1).copy(nextLookAt = Fixtures.NOW + 7.hours))
        run(Timetable.LOOK) { onShow.size == 1 && work(Timetable.LOOK)?.state == WorkInfo.State.ENQUEUED }
        assertAbout(Fixtures.NOW + 7.hours, work(Timetable.LOOK)!!.at())
    }

    @Test fun `it does not look more often than every 15 minutes`() {
        watching(moment.copy(nextLookAt = Fixtures.NOW + 1.minutes))
        assertAbout(Fixtures.NOW + 15.minutes, work(Timetable.LOOK)!!.at())
    }

    @Test fun `when the server is in trouble it leaves it alone for an hour`() {
        watching(moment)
        app.fixtures.brokenWith = 503
        look()
        assertAbout(Fixtures.NOW + 1.hours, work(Timetable.LOOK)!!.at())
    }

    @Test fun `no work is left when nothing is watched`() {
        watching(moment.with(notices = 1))
        assertNotNull(work(Timetable.LOOK))
        theServerSays()
        runBlocking { container.watch.stop(moment.id) }
        assertNull(work(Timetable.LOOK))
        assertEquals("its notification is gone", 0, onShow.size)
        assertEquals(Following(), container.watch.following.value)
    }

    @Test fun `deleting my data stops the work, takes the notifications away and forgets the counts`() {
        TimeZone.setDefault(TimeZone.getTimeZone("Pacific/Auckland"))
        val soon = Fixtures.NOW + 5.hours
        watching(moment.with(notices = 1), moment.with(notices = 1).copy(id = "soon", window = moment.window.copy(from = soon)))
        assertEquals("one now and one in the morning", 1, onShow.size)
        assertNotNull(work(Timetable.TELL))
        container.deleteMyData()
        container.deletion.await("the end of it") { it == Deletion.Done }
        assertEquals(0, onShow.size)
        assertNull(work(Timetable.LOOK) ?: work(Timetable.TELL))
        assertEquals("not even a record of it", 0, WorkManager.getInstance(app).getWorkInfosForUniqueWork(Timetable.LOOK).get().size)
        assertEquals(Following(), container.watch.following.value)
        assertFalse(File(app.noBackupFilesDir, "private/following.json").exists())
    }

    @Test fun `the work outlives a restart, and no permission for exact alarms is asked for`() {
        val asked = app.packageManager.getPackageInfo(app.packageName, PackageManager.GET_PERMISSIONS).requestedPermissions!!.toSet()
        assertTrue(asked.containsAll(listOf(Manifest.permission.RECEIVE_BOOT_COMPLETED, Manifest.permission.POST_NOTIFICATIONS)))
        assertTrue("$asked", asked.none { "EXACT_ALARM" in it || "c2dm" in it })
    }
}
