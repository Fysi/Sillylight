package app.sillylight.core.receipts

import app.sillylight.core.time.LocalTimes
import kotlin.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class QuestionsTest {
    private val london = LocalTimes("Europe/London")
    private fun asked(at: String, answered: Answered = Answered()) = questionNow(Instant.parse(at), london, answered)

    @Test fun `frost on winter mornings, washing on afternoons outside winter`() {
        assertEquals(HomeQuestion.Frost, asked("2026-12-25T09:12:00Z"))
        assertNull("the car has gone", asked("2026-12-25T11:00:00Z"))
        assertNull("nobody hangs washing out in December", asked("2026-12-25T15:00:00Z"))
        assertNull("no frost in July", asked("2026-07-10T06:00:00Z"))
        assertEquals("3pm by the clock there", HomeQuestion.Washing, asked("2026-07-10T13:00:00Z"))
        assertNull("still hanging", asked("2026-07-10T12:59:59Z"))
        assertNull("night", asked("2026-07-10T21:00:00Z"))
        assertEquals("April has both", listOf(HomeQuestion.Frost, HomeQuestion.Washing), listOf(asked("2027-04-10T06:00:00Z"), asked("2027-04-10T15:00:00Z")))
    }

    @Test fun `nobody is asked twice in a day`() {
        val answered = Answered(mapOf(HomeQuestion.Frost to Instant.parse("2026-12-25T07:00:00Z")))
        assertNull(asked("2026-12-25T09:12:00Z", answered))
        assertEquals(HomeQuestion.Frost, asked("2026-12-26T06:00:00Z", answered))
        assertEquals("another question", HomeQuestion.Washing, asked("2026-07-10T15:00:00Z", answered))
    }
}
