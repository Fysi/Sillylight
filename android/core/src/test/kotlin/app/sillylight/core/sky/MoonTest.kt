package app.sillylight.core.sky

import kotlin.math.abs
import kotlin.math.cos
import kotlin.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MoonTest {
    private class Known(val lat: Double, val lon: Double, val at: String, val altitude: Double, val azimuth: Double, val lit: Double)

    /** From the npm package astronomy-engine 2.1.19, which is good to about a minute of arc. */
    private val known = listOf(
        Known(51.48, 0.0, "2026-12-25T20:00:00Z", 17.76, 77.58, 0.952),
        Known(51.48, 0.0, "2026-12-24T01:28:00Z", 60.15, 223.00, 0.999),
        Known(51.48, 0.0, "2026-06-21T21:00:00Z", 22.84, 231.71, 0.497),
        Known(51.48, 0.0, "2027-01-10T17:00:00Z", 14.07, 221.56, 0.072),
        Known(51.48, 0.0, "2026-10-01T04:00:00Z", 64.02, 193.54, 0.763),
        Known(60.15, -1.15, "2027-03-15T22:00:00Z", 40.46, 253.03, 0.528),
        Known(60.15, -1.15, "2030-05-09T20:30:00Z", 33.19, 233.84, 0.413),
        Known(49.92, -6.3, "2026-12-25T20:00:00Z", 13.48, 72.56, 0.952),
        Known(49.92, -6.3, "2027-08-02T09:00:00Z", 36.96, 108.00, 0.000), // A partial eclipse of the sun.
    )

    @Test fun `the moon is where a full ephemeris puts it`() {
        for (k in known) {
            val moon = moon(k.lat, k.lon, Instant.parse(k.at))
            assertEquals("${k.at} altitude", k.altitude, moon.altitude, 0.5)
            assertEquals("${k.at} azimuth", 0.0, abs(moon.azimuth - k.azimuth) * cos(radians(k.altitude)), 0.5)
            assertEquals("${k.at} lit", k.lit, moon.lit, 0.01)
        }
    }

    @Test fun `its lit side faces the sun`() {
        // Half a moon on a June evening, with the sun down to its right in the north-west: lit on the right, and a bit below.
        assertTrue(moon(51.48, 0.0, Instant.parse("2026-06-21T21:00:00Z")).sunward in 90.0..135.0)
        // Waning, before a dawn in October: lit on the left.
        assertTrue(moon(51.48, 0.0, Instant.parse("2026-10-01T04:00:00Z")).sunward in 225.0..300.0)
    }
}
