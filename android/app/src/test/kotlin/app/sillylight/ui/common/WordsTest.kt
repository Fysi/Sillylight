package app.sillylight.ui.common

import app.sillylight.app
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Input
import app.sillylight.core.api.Label
import app.sillylight.core.api.ProblemCode
import app.sillylight.core.time.DayLabel
import kotlin.time.Duration
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlinx.datetime.DayOfWeek
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class WordsTest {
    private val words get() = app.resources

    @Test fun `an age is never rounded down to nothing`() {
        val ages = mapOf(
            0.seconds to "Updated just now.",
            59.seconds to "Updated just now.",
            1.minutes to "Updated 1 minute ago.",
            59.minutes to "Updated 59 minutes ago.",
            1.hours to "Updated 1 hour ago.",
            47.hours to "Updated 47 hours ago.",
            3.days to "Updated 3 days ago.",
        )
        for ((age, text) in ages) assertEquals(text, words.updated(age))
    }

    @Test fun `days are called what people call them`() {
        assertEquals("Today", words.day(DayLabel.Today))
        assertEquals("Saturday", words.day(DayLabel.Weekday(DayOfWeek.SATURDAY)))
        assertEquals("Fri 1 Jan", words.day(DayLabel.OnDate(LocalDate(2027, 1, 1))))
    }

    private fun refused(code: ProblemCode, wait: Duration? = null) = words.error(ApiError.Refused(code, "raw detail", wait, "r"))

    @Test fun `every error is a sentence, and the wait is long enough`() {
        for (code in ProblemCode.entries) assertTrue(refused(code), refused(code).endsWith("."))
        assertTrue(refused(ProblemCode.RateLimited, 1.seconds).endsWith("Try again in 1 minute."))
        assertTrue(refused(ProblemCode.RateLimited, 61.seconds).endsWith("Try again in 2 minutes."))
        assertTrue(refused(ProblemCode.OverBudget, 601.minutes).endsWith("Try again in 11 hours."))
    }

    @Test fun `what is missing is named once`() {
        assertEquals(null, words.missing(emptyList()))
        assertEquals("Not available: rain, wind.", words.missing(listOf(Input.Rain, Input.Wind, Input.Rain)))
        for (input in Input.entries) assertTrue(words.missing(listOf(input))!!.length > "Not available: .".length)
        assertEquals(Label.entries.size, Label.entries.map(words::label).toSet().size)
    }
}
