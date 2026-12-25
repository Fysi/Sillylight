package app.sillylight.core.now

import app.sillylight.core.api.CellPoint
import app.sillylight.core.sky.Rgb
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import org.junit.Assert.assertTrue
import org.junit.Test

class StripColoursTest {
    private val greenwich = CellPoint(51.48, 0.0)

    @Test fun `words and rain can be read on every hour of every kind of day`() {
        for (day in listOf("2026-03-20", "2026-06-21", "2026-12-25")) for (cloud in listOf(null, 0.0, 0.5, 1.0)) {
            for (minutes in 0 until 24 * 60 step 10) {
                val strip = stripColour(greenwich, Instant.parse("${day}T00:00:00Z") + minutes.minutes, cloud)
                assertTrue("words on $day at $minutes, cloud $cloud", strip.contrastWith(Rgb.White) >= 4.5)
                assertTrue("rain on $day at $minutes, cloud $cloud", strip.contrastWith(RAIN_ON_STRIP) >= 3.0)
            }
        }
    }

    @Test fun `night and day are easy to tell apart`() {
        fun at(time: String, cloud: Double) = stripColour(greenwich, Instant.parse(time), cloud).luminance
        for (cloud in listOf(0.0, 1.0)) assertTrue(at("2026-12-25T12:00:00Z", cloud) > 4 * at("2026-12-25T23:00:00Z", cloud))
    }
}
