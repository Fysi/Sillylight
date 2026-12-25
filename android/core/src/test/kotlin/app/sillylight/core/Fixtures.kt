package app.sillylight.core

import java.io.File
import kotlin.time.Clock
import kotlin.time.Duration
import kotlin.time.Instant

/** A reply from `android/fixtures`, as text. */
fun fixture(name: String): String = File(System.getProperty("fixtures"), "$name.json").readText()

/** What the clock says in the fixtures. */
val FIXTURE_NOW = Instant.parse("2026-12-25T09:12:00Z")

/** A clock that only moves when told to. */
class TestClock(var time: Instant = FIXTURE_NOW) : Clock {
    override fun now() = time

    operator fun plusAssign(duration: Duration) {
        time += duration
    }
}
