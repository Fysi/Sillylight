package app.sillylight.core.time

import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import kotlinx.datetime.DayOfWeek
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Test

class LocalTimesTest {
    private val london = LocalTimes("Europe/London")
    private fun utc(text: String) = Instant.parse(text)
    private fun LocalTimes.clocks(from: String, count: Int) = List(count) { clock(utc(from) + it.hours, hours24 = false) }

    @Test fun `clock times are short in twelve hours and even in twenty-four`() {
        val times = mapOf(
            "2026-12-25T00:00:00Z" to ("12am" to "00:00"),
            "2026-12-25T09:12:00Z" to ("9:12am" to "09:12"),
            "2026-12-25T12:00:00Z" to ("12pm" to "12:00"),
            "2026-12-25T15:05:00Z" to ("3:05pm" to "15:05"),
            "2026-07-01T15:00:00Z" to ("4pm" to "16:00"),
        )
        for ((at, spoken) in times) {
            assertEquals(spoken.first, london.clock(utc(at), hours24 = false))
            assertEquals(spoken.second, london.clock(utc(at), hours24 = true))
        }
    }

    @Test fun `the clock skips an hour in March`() {
        assertEquals(listOf("12am", "2am", "3am"), london.clocks("2027-03-28T00:00:00Z", 3))
        assertEquals(23.hours, london.endOfDay(utc("2027-03-28T12:00:00Z")) - utc("2027-03-28T00:00:00Z"))
    }

    @Test fun `the hour that happens twice in October says which one it is`() {
        assertEquals(listOf("12am", "1am BST", "1am GMT", "2am"), london.clocks("2026-10-24T23:00:00Z", 4))
        assertEquals("01:30 BST", london.clock(utc("2026-10-25T00:30:00Z"), hours24 = true))
        assertEquals("01:30 GMT", london.clock(utc("2026-10-25T01:30:00Z"), hours24 = true))
        assertEquals(25.hours, london.endOfDay(utc("2026-10-25T12:00:00Z")) - utc("2026-10-24T23:00:00Z"))
    }

    @Test fun `days are named from where the forecast is`() {
        val now = utc("2026-12-25T09:12:00Z")
        val names = mapOf(
            "2026-12-24T23:59:59Z" to DayLabel.Yesterday,
            "2026-12-25T00:00:00Z" to DayLabel.Today,
            "2026-12-25T23:59:59Z" to DayLabel.Today,
            "2026-12-26T00:00:00Z" to DayLabel.Tomorrow,
            "2026-12-27T00:00:00Z" to DayLabel.Weekday(DayOfWeek.SUNDAY),
            "2026-12-31T23:00:00Z" to DayLabel.Weekday(DayOfWeek.THURSDAY),
            // A week on has the same name as today, so it gets a date.
            "2027-01-01T00:00:00Z" to DayLabel.OnDate(LocalDate(2027, 1, 1)),
            "2026-12-23T12:00:00Z" to DayLabel.OnDate(LocalDate(2026, 12, 23)),
        )
        for ((at, name) in names) assertEquals(at, name, london.day(utc(at), now))
        val sydney = LocalTimes("Australia/Sydney")
        assertEquals(DayLabel.Tomorrow, sydney.day(utc("2026-12-25T13:00:00Z"), now))
    }

    @Test fun `days are right on both days the clocks change`() {
        for (change in listOf("2027-03-28", "2026-10-25")) {
            val noon = utc("${change}T12:00:00Z")
            val midnight = london.endOfDay(noon)
            assertEquals(DayLabel.Today, london.day(midnight - 1.minutes, noon))
            assertEquals(DayLabel.Tomorrow, london.day(midnight, noon))
            assertEquals(DayLabel.Yesterday, london.day(london.endOfDay(noon - 24.hours) - 1.minutes, noon))
        }
    }

    @Test fun `a sentence about today is out of date at local midnight`() {
        val said = utc("2026-07-01T20:00:00Z")
        assertEquals(true, london.stillToday(said, utc("2026-07-01T22:59:00Z")))
        assertEquals(false, london.stillToday(said, utc("2026-07-01T23:00:00Z")))
    }

    @Test fun `a zone this phone has never heard of is shown in UTC and says so`() {
        assertEquals("9:12am UTC", LocalTimes("Europe/Atlantis").clock(utc("2026-12-25T09:12:00Z"), hours24 = false))
    }
}
