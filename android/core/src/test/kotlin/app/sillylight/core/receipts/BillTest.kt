package app.sillylight.core.receipts

import app.sillylight.core.api.Check
import app.sillylight.core.api.MeasuredBy
import app.sillylight.core.api.RainEvent
import app.sillylight.core.api.Receipts
import app.sillylight.core.api.Window
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import app.sillylight.core.time.LocalTimes
import kotlin.time.Duration.Companion.hours
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BillTest {
    private val receipts = decodeOrNull(Receipts.serializer(), fixture("receipts"))!!
    private val times = LocalTimes(receipts.timeZone)
    private fun check(said: Int, happened: Boolean?, pending: Boolean = false) =
        receipts.here[1].copy(saidPct = said, happened = happened, pending = pending)

    @Test fun `the four ways a day can end`() {
        assertEquals(Outcome.Rained, check(20, true).outcome)
        assertEquals(Outcome.StayedDry, check(20, false).outcome)
        assertEquals(Outcome.CannotTell, check(20, null).outcome)
        assertEquals(Outcome.NotMeasuredYet, check(20, null, pending = true).outcome)
        assertEquals("not until it is sure", Outcome.NotMeasuredYet, check(20, true, pending = true).outcome)
    }

    @Test fun `only a measured day can be a miss`() {
        assertTrue(check(45, true).missed && check(55, false).missed)
        assertFalse(check(55, true).missed || check(45, false).missed)
        assertFalse("a coin toss is nobody's fault", check(50, true).missed || check(50, false).missed)
        assertFalse(check(95, null).missed || check(95, null, pending = true).missed || check(95, false, pending = true).missed)
    }

    @Test fun `the worst miss is the one furthest out, and the newest of equals`() {
        assertEquals(receipts.here.single { it.saidPct == 15 }, receipts.here.worst())
        val monday = check(90, false).copy(date = LocalDate(2026, 12, 14))
        val tuesday = check(10, true).copy(date = LocalDate(2026, 12, 15))
        assertEquals(tuesday, listOf(tuesday, monday, check(80, false)).worst())
        assertEquals(tuesday, listOf(monday, tuesday).worst())
        assertNull(listOf(check(5, false), check(95, null), check(95, false, pending = true)).worst())
    }

    @Test fun `the small print is what most days have in common`() {
        val print = SmallPrint(receipts.here, times)
        assertEquals(MeasuredBy.Gauge("Example gauge", 3.2), print.measuredBy)
        assertEquals(receipts.here[0].event, print.rain)
        val radar = receipts.here.single { it.measuredBy == MeasuredBy.Radar }
        assertEquals(MeasuredBy.Radar, print.measuredByIfOdd(radar))
        assertNull(print.measuredByIfOdd(receipts.here[1]))
        assertNull("nothing measured it, which the line says itself", print.measuredByIfOdd(receipts.here[0]))
        assertEquals("the radar cannot see a drizzle", RainEvent(0.5, 12), print.rainIfOdd(radar))
        assertNull(print.hoursIfOdd(radar) ?: print.rainIfOdd(receipts.here[1]))
    }

    @Test fun `a day with other hours or another limit says so`() {
        val odd = receipts.here[1].let { it.copy(window = Window(it.window.from - 1.hours, it.window.to - 1.hours), event = RainEvent(0.5, 12)) }
        val print = SmallPrint(receipts.here + odd, times)
        assertEquals(HoursOfDay(7, 19), print.hoursIfOdd(odd))
        assertEquals(RainEvent(0.5, 12), print.rainIfOdd(odd))
    }

    @Test fun `an empty bill has no small print`() {
        val print = SmallPrint(emptyList<Check>(), times)
        assertNull(print.rain)
        assertNull(print.measuredBy)
        assertNull("not something without a name", SmallPrint(listOf(check(20, true).copy(measuredBy = MeasuredBy.Unknown)), times).measuredBy)
    }

    @Test fun `ink can be read on both papers`() {
        for (paper in listOf(Paper.Light, Paper.Dark)) {
            assertTrue(paper.ink.contrastWith(paper.paper) >= 7.0)
            assertTrue("${paper.faint.contrastWith(paper.paper)}", paper.faint.contrastWith(paper.paper) >= 4.5)
        }
    }
}
