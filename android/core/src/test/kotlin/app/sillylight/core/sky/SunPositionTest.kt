package app.sillylight.core.sky

import kotlin.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SunPositionTest {
    private fun greenwich(at: String) = sunPosition(51.4769, 0.0, Instant.parse(at))

    /** At local noon the altitude is 90 minus latitude plus declination, which the calendar fixes. */
    @Test fun `noon altitude matches the solstices and equinox`() {
        assertEquals(90 - 51.4769 + 23.436, greenwich("2026-06-21T12:02:00Z").altitude, 0.05)
        assertEquals(90 - 51.4769 - 23.436, greenwich("2026-12-21T11:58:00Z").altitude, 0.05)
        assertEquals(90 - 51.4769, greenwich("2026-03-20T12:07:00Z").altitude, 0.2)
    }

    @Test fun `the sun is due south at noon and moves east to west`() {
        assertEquals(180.0, greenwich("2026-12-21T11:58:00Z").azimuth, 0.5)
        assertTrue(greenwich("2026-12-21T09:00:00Z").azimuth in 125.0..145.0)
        assertTrue(greenwich("2026-12-21T15:00:00Z").azimuth in 215.0..235.0)
    }

    @Test fun `it is dark at midnight`() {
        assertTrue(greenwich("2026-12-25T00:00:00Z").altitude < -50)
    }

    @Test fun `the southern hemisphere sees the noon sun in the north`() {
        val sydney = sunPosition(-33.8568, 151.2153, Instant.parse("2026-06-21T02:00:00Z"))
        assertTrue(sydney.azimuth < 5 || sydney.azimuth > 355)
    }
}
