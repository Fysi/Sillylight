package app.sillylight.core.receipts

import app.sillylight.core.api.Bin
import app.sillylight.core.api.RainEvent
import app.sillylight.core.api.Receipts
import app.sillylight.core.api.Reliability
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ReliableTest {
    private val region = decodeOrNull(Receipts.serializer(), fixture("receipts"))!!.region
    private fun reliability(days: Int, vararg bins: Bin, replayed: Boolean = false) =
        Reliability(RainEvent(0.2, 12), replayed, days, bins = bins.toList(), undecided = 0)

    private fun width(days: Int, bin: Bin, vararg others: Bin) =
        reliability(days, bin, *others).probably(bin)!!.let { it.endInclusive - it.start }

    @Test fun `our own record comes first once it means something`() {
        assertTrue("8 live days are too few", region.best()!!.replayed)
        assertEquals(false, listOf(reliability(120, replayed = true), reliability(30)).best()!!.replayed)
        assertEquals(29, listOf(reliability(5, replayed = true), reliability(29)).best()!!.days)
        assertNull(emptyList<Reliability>().best())
    }

    @Test fun `fewer days look less certain`() {
        assertTrue(width(120, Bin(70.0, 7, 10)) > 1.5 * width(120, Bin(70.0, 35, 50)))
        val all = region.single { it.replayed }
        for (bin in all.bins) assertTrue("$bin", bin.happenedPct!! in all.probably(bin)!!)
    }

    /** A hundred gauges in the same rain are not a hundred days. */
    @Test fun `many places on few days do not count as many days`() {
        assertTrue(width(30, Bin(70.0, 6300, 9000)) > 10.0)
        assertEquals(width(30, Bin(70.0, 21, 30)), width(30, Bin(70.0, 6300, 9000)), 0.01)
    }

    @Test fun `it stays between never and always`() {
        for (happened in listOf(0, 3)) {
            val range = reliability(40, Bin(5.0, happened, 3)).probably(Bin(5.0, happened, 3))!!
            assertTrue("$range", range.start >= 0.0 && range.endInclusive <= 100.0 && range.endInclusive - range.start > 20.0)
        }
        assertNull("nothing in it", reliability(40, Bin(5.0, 0, 0)).probably(Bin(5.0, 0, 0)))
        assertNull(Bin(5.0, 0, 0).happenedPct)
    }

    @Test fun `the question about 70 percent is answered from the nearest bin with anything in it`() {
        assertEquals(68.0, region.single { it.replayed }.nearestTo(70.0)!!.saidPct, 0.0)
        assertEquals(20.0, reliability(40, Bin(70.0, 0, 0), Bin(20.0, 1, 4)).nearestTo(70.0)!!.saidPct, 0.0)
        assertNull(reliability(40).nearestTo(70.0))
    }
}
