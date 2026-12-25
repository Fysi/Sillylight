package app.sillylight.core.load

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.TestClock
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.ProblemCode
import app.sillylight.core.api.Question
import app.sillylight.core.api.Reply
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import app.sillylight.core.store.FileCache
import java.io.File
import kotlin.time.Clock
import kotlin.time.Duration
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

@OptIn(ExperimentalCoroutinesApi::class)
class LoaderTest {
    @get:Rule val folder = TemporaryFolder()
    private val text = fixture("forecast")
    private val forecast = decodeOrNull(Forecast.serializer(), text)!!
    private val good = Reply.Ok(forecast, text)
    private val offline = Reply.Failed(ApiError.Offline)

    /** A screen that is open, a server that says [reply] and a clock that keeps test time. */
    private inner class Bench(private val scope: TestScope, var reply: Reply<Forecast>, directory: File = folder.root) {
        private val base = TestClock()
        private val clock = object : Clock {
            override fun now() = base.time + scope.currentTime.milliseconds
        }
        val cache = FileCache(directory)
        val refresh = Channel<Unit>(Channel.CONFLATED)
        val seen = mutableListOf<Screen<Forecast>>()
        var asked = 0
        private val question = Question("forecast here", Forecast.serializer()) {
            asked++
            delay(1.seconds)
            reply
        }
        private val loader = Loader(cache, clock, StandardTestDispatcher(scope.testScheduler))
        val now get() = clock.now()
        val last get() = seen.last()

        fun open() = scope.backgroundScope.launch { loader.watch(question, refresh).collect { seen += it } }
        fun wait(duration: Duration) = scope.advanceTimeBy(duration).also { scope.runCurrent() }
        fun forgetAll() = scope.backgroundScope.launch { loader.forgetAll() }
        fun turnClock(by: Duration) { base += by }
    }

    private fun bench(reply: Reply<Forecast>, test: Bench.() -> Unit) = runTest { Bench(this, reply).test() }

    @Test fun `the first time there is a wait and then an answer`() = bench(good) {
        open()
        wait(500.milliseconds)
        assertEquals(listOf<Any>(Screen.Loading), seen)
        wait(1.seconds)
        assertEquals(Screen.Fresh(forecast, FIXTURE_NOW + 1.seconds, FIXTURE_NOW + 1.seconds), last)
    }

    @Test fun `a recent copy is shown without asking`() = bench(good) {
        cache.save("forecast here", text, now - 5.minutes)
        open()
        wait(1.seconds)
        assertEquals(listOf<Any>(Screen.Fresh(forecast, FIXTURE_NOW - 5.minutes, FIXTURE_NOW)), seen)
        assertEquals(0, asked)
    }

    /** The proof showed a copy from three days ago as now, and never asked for another. */
    @Test fun `an old copy is shown as old while a new one is fetched`() = bench(good) {
        cache.save("forecast here", text, now - 3.days)
        open()
        wait(500.milliseconds)
        assertEquals(Screen.Stale(forecast, FIXTURE_NOW - 3.days, FIXTURE_NOW, error = null), last)
        assertEquals(3.days, (last as Screen.Shown).age)
        wait(1.seconds)
        assertTrue(last is Screen.Fresh)
    }

    @Test fun `without a signal the old copy stays, with the reason`() = bench(offline) {
        cache.save("forecast here", text, now - 3.hours)
        open()
        wait(2.seconds)
        assertEquals(ApiError.Offline, (last as Screen.Stale).error)
        assertEquals(FIXTURE_NOW - 3.hours, (last as Screen.Stale).at)
    }

    @Test fun `without a signal or a copy there is only the reason`() = bench(offline) {
        open()
        wait(2.seconds)
        assertEquals(Screen.Failed(ApiError.Offline), last)
    }

    @Test fun `a screen left open ages and then asks again`() = bench(good) {
        open()
        wait(10.minutes)
        assertEquals(1, asked)
        assertTrue((last as Screen.Fresh).age >= 9.minutes)
        wait(6.minutes)
        assertEquals(2, asked)
        reply = offline
        wait(9.hours)
        val left = last as Screen.Stale
        assertTrue("${left.age}", left.age > 8.hours)
    }

    @Test fun `coming back to a screen checks the age again`() = bench(good) {
        val screen = open()
        wait(2.seconds)
        screen.cancel()
        wait(9.hours)
        assertEquals("nobody was looking", 1, asked)
        open()
        wait(500.milliseconds)
        assertTrue(last is Screen.Stale)
        wait(1.seconds)
        assertEquals(2, asked)
        assertTrue(last is Screen.Fresh)
    }

    @Test fun `it comes back by itself when the signal does`() = bench(offline) {
        open()
        wait(2.seconds)
        reply = good
        wait(3.minutes)
        assertTrue(last is Screen.Fresh)
    }

    @Test fun `it waits as long as the server asks`() = bench(Reply.Failed(ApiError.Refused(ProblemCode.OverBudget, null, 1.hours, "r"))) {
        open()
        wait(59.minutes)
        assertEquals(1, asked)
        wait(2.minutes)
        assertEquals(2, asked)
    }

    @Test fun `asking for a refresh asks at once and hides the last failure`() = bench(offline) {
        open()
        wait(2.seconds)
        refresh.trySend(Unit)
        wait(500.milliseconds)
        assertEquals(Screen.Loading, last)
        assertEquals(2, asked)
        reply = good
        wait(1.seconds)
        assertTrue(last is Screen.Fresh)
        refresh.trySend(Unit)
        wait(500.milliseconds)
        assertEquals(3, asked)
    }

    /** The proof threw away a good forecast when the phone was full. */
    @Test fun `an answer that cannot be saved is still shown`() = runTest {
        val full = folder.newFile("in the way")
        with(Bench(this, good, directory = full)) {
            open()
            wait(2.seconds)
            assertTrue(last is Screen.Fresh)
        }
    }

    @Test fun `an answer is there next time without a signal`() = bench(good) {
        val first = open()
        wait(2.seconds)
        first.cancel()
        reply = offline
        wait(2.hours)
        open()
        wait(2.seconds)
        assertEquals(FIXTURE_NOW + 1.seconds, (last as Screen.Stale).at)
    }

    /** After "delete my data", an open screen would otherwise go on showing what is gone, and save the next answer. */
    @Test fun `forgetting reaches an open screen and an answer on its way`() = bench(good) {
        open()
        wait(2.seconds)
        refresh.trySend(Unit)
        wait(500.milliseconds)
        assertEquals(2, asked)
        forgetAll()
        wait(700.milliseconds)
        assertEquals(Screen.Loading, last)
        assertNull(cache.load("forecast here", Forecast.serializer(), now))
        assertEquals("the screen asks for itself again", 3, asked)
        wait(500.milliseconds)
        assertTrue(last is Screen.Fresh)
    }

    @Test fun `putting the phone's clock back does not make a copy young`() = bench(good) {
        open()
        wait(2.seconds)
        turnClock(by = -3.days)
        wait(2.minutes)
        assertEquals(2, asked)
        assertTrue((last as Screen.Shown).at <= now)
    }
}
