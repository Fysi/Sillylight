package app.sillylight.core.moments

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Suggestions
import app.sillylight.core.api.Window
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import app.sillylight.core.time.LocalTimes
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HoursTest {
    private val london = LocalTimes("Europe/London")
    private fun window(from: String, to: String) = Window(Instant.parse(from), Instant.parse(to))

    @Test fun `hours are by the clock there`() {
        assertEquals(window("2027-03-29T08:00:00Z", "2027-03-29T16:00:00Z"), DayAndHours(LocalDate(2027, 3, 29), 9, 17).window(london))
        assertEquals("a party", window("2026-12-31T20:00:00Z", "2027-01-01T02:00:00Z"), DayAndHours(LocalDate(2026, 12, 31), 20, 26).window(london))
        assertEquals("until midnight", window("2026-12-31T20:00:00Z", "2027-01-01T00:00:00Z"), DayAndHours(LocalDate(2026, 12, 31), 20, 24).window(london))
    }

    @Test fun `the server's suggestions survive the way there and back`() {
        for (suggestion in decodeOrNull(Suggestions.serializer(), fixture("suggestions"))!!.suggestions) {
            assertEquals(suggestion.window, DayAndHours.of(suggestion.window, london).window(london))
        }
        val party = DayAndHours(LocalDate(2026, 12, 31), 20, 26)
        assertEquals(party, DayAndHours.of(party.window(london), london))
    }

    @Test fun `it is always 1 to 24 real hours, also when the clocks change`() {
        val back = LocalDate(2026, 10, 25)
        val forward = LocalDate(2027, 3, 28)
        for (day in listOf(back, forward, LocalDate(2026, 12, 25))) for (from in 0..23) for (to in from + 1..DayAndHours.LATEST_HOUR) {
            val window = DayAndHours(day, from, to).window(london)
            val hours = window.to - window.from
            assertTrue("$day $from to $to is $hours", hours in 1.hours..24.hours)
            assertEquals("whole", 0L, window.from.epochSeconds % 3600 + window.to.epochSeconds % 3600)
        }
    }

    @Test fun `moving one end takes the other along when it must`() {
        val day = DayAndHours(LocalDate(2026, 12, 31), 20, 26)
        fun DayAndHours.hours() = from to to
        assertEquals(10 to 26, day.startingAt(10).hours())
        assertEquals("no longer than a day", 0 to 24, day.startingAt(0).hours())
        assertEquals("never empty", 23 to 26, day.startingAt(30).hours())
        assertEquals(22 to 23, DayAndHours(day.date, 9, 17).startingAt(22).hours())
        assertEquals(20 to 21, day.endingAt(21).hours())
        assertEquals(4 to 5, day.endingAt(5).hours())
        assertEquals(6 to 30, DayAndHours(day.date, 0, 17).endingAt(30).hours())
        assertEquals(0 to 1, day.endingAt(-1).hours())
        for (hour in -1..31) { day.startingAt(hour); day.endingAt(hour) }
    }

    @Test fun `the light tells noon from midnight`() {
        val light = daylight(LocalDate(2027, 1, 1), CellPoint(51.48, 0.0), london, dark = false)
        assertEquals(31, light.size)
        assertTrue(light[12].luminance > 5 * light[24].luminance && light[0].luminance < light[9].luminance)
    }

    @Test fun `a day of their own starts as the next Saturday that can still be watched`() {
        fun after(at: String) = nextSaturday(Instant.parse(at), london).toString()
        assertEquals("tomorrow", "2026-12-26", after("2026-12-25T09:12:00Z"))
        assertEquals("today has begun", "2027-01-02", after("2026-12-26T09:12:00Z"))
        assertEquals("2027-01-02", after("2026-12-27T09:12:00Z"))
    }

    @Test fun `only what is to come within a year can be watched`() {
        fun starting(at: Instant) = Window(at, at + 1.hours)
        assertFalse(starting(FIXTURE_NOW).canBeWatched(FIXTURE_NOW))
        assertTrue(starting(FIXTURE_NOW + 1.hours).canBeWatched(FIXTURE_NOW))
        assertTrue(starting(FIXTURE_NOW + 365.days).canBeWatched(FIXTURE_NOW))
        assertFalse(starting(FIXTURE_NOW + 366.days).canBeWatched(FIXTURE_NOW))
    }
}
