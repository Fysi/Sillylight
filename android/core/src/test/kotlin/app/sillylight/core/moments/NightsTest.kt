package app.sillylight.core.moments

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.time.LocalTimes
import kotlin.math.abs
import kotlin.time.Duration.Companion.days
import kotlin.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class NightsTest {
    /** One eclipse of the sun and two of the moon, which only happen when it is new and when it is full. */
    @Test fun `the moon was new or full at three eclipses`() {
        val eclipses = mapOf("2024-04-08T18:21:00Z" to 0.0, "2024-09-18T02:34:00Z" to 0.5, "2025-03-14T06:55:00Z" to 0.5)
        for ((at, phase) in eclipses) {
            val off = abs(moonPhase(Instant.parse(at)) - phase).let { minOf(it, 1 - it) }
            assertTrue("$at is ${moonPhase(Instant.parse(at))}", off < 0.03)
        }
    }

    @Test fun `there is one moon for every night, counted where the moment is`() {
        val london = LocalTimes("Europe/London")
        assertEquals(37, moonsUntil(Instant.parse("2027-01-31T18:00:00Z"), FIXTURE_NOW, london).size)
        assertEquals("tonight", 1, moonsUntil(Instant.parse("2026-12-26T00:00:00Z"), FIXTURE_NOW, london).size)
        assertEquals("later today", 0, moonsUntil(Instant.parse("2026-12-25T18:00:00Z"), FIXTURE_NOW, london).size)
        assertEquals("a late server", 0, moonsUntil(FIXTURE_NOW - 3.days, FIXTURE_NOW, london).size)
        assertEquals(1, moonsUntil(Instant.parse("2026-12-25T14:00:00Z"), FIXTURE_NOW, LocalTimes("Australia/Sydney")).size)
    }

    @Test fun `moons and words can be read on the night sky`() = with(NightPalette) {
        for (sky in listOf(high, low)) assertTrue("${moon.contrastWith(sky)}", moon.contrastWith(sky) >= 7.0)
        assertTrue("a new moon is dark, not lit", moon.contrastWith(earthshine) >= 7.0)
    }
}
