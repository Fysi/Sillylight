package app.sillylight.core.moments

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.SkyStep
import app.sillylight.core.api.SkyStep.Damp
import app.sillylight.core.api.SkyStep.Dry
import app.sillylight.core.api.SkyStep.Unknown
import app.sillylight.core.api.SkyStep.Washout
import app.sillylight.core.api.SkyStep.Wet
import app.sillylight.core.api.Window
import app.sillylight.core.sky.Rgb
import kotlin.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SmallSkyPainterTest {
    private val hours = listOf(-40.0, -8.0, -4.0, 0.0, 5.0, 15.0, 40.0, 62.0)
    private val greenwich = CellPoint(51.48, 0.0)
    private fun window(from: String, to: String) = Window(Instant.parse(from), Instant.parse(to))
    private val day = window("2027-01-01T06:00:00Z", "2027-01-01T18:00:00Z")

    private fun everyHour(check: (dark: Boolean, sun: Double) -> Unit) {
        for (dark in listOf(false, true)) for (sun in hours) check(dark, sun)
    }

    @Test fun `rain can be seen against its own sky at every hour`() = everyHour { dark, sun ->
        for (step in listOf(Damp, Wet, Washout)) {
            val look = stepLook(step, sun, dark)
            assertTrue("$step at $sun, dark $dark: ${look.rain.contrastWith(look.low)}", look.rain.contrastWith(look.low) >= 3.0)
        }
    }

    @Test fun `worse weather is darker and hangs lower, in black and white too`() = everyHour { dark, sun ->
        val looks = listOf(Dry, Damp, Wet, Washout).map { stepLook(it, sun, dark) }
        for ((better, worse) in looks.zipWithNext()) {
            assertTrue("at $sun: ${better.low.luminance} then ${worse.low.luminance}", worse.low.luminance < better.low.luminance)
            assertTrue(worse.cloudDepth > better.cloudDepth)
        }
    }

    private fun SmallSkyPainter.brightness(sky: SmallSky, from: Double, to: Double): Double {
        val pixels = paint(sky, seed = 1)
        val columns = (width * from).toInt() until (width * to).toInt()
        return columns.map { x -> Rgb.srgb(pixels[height * 3 / 4 * width + x]).luminance }.average()
    }

    @Test fun `each step is painted where its hours are`() {
        val painter = SmallSkyPainter(day, greenwich, steps = 2, dark = false)
        assertTrue(painter.brightness(listOf(Washout, Dry), 0.0, 0.3) < painter.brightness(listOf(Washout, Dry), 0.7, 1.0) / 2)
        assertTrue(painter.brightness(listOf(Dry, Washout), 0.7, 1.0) < painter.brightness(listOf(Dry, Washout), 0.0, 0.3) / 2)
        assertEquals("no picture without its pixels", painter.width * painter.height, painter.paint(listOf(Dry, Wet), 0).size)
    }

    @Test fun `the light is that of the hour`() {
        val evening = SmallSkyPainter(window("2027-07-01T17:00:00Z", "2027-07-02T01:00:00Z"), greenwich, steps = 8, dark = false)
        val dry = List(8) { Dry }
        assertTrue(evening.brightness(dry, 0.0, 0.2) > 4 * evening.brightness(dry, 0.8, 1.0))
    }

    @Test fun `a gap is hatched and nothing else is`() {
        val painter = SmallSkyPainter(day, greenwich, steps = 2, dark = false)
        fun row(sky: SmallSky) = painter.paint(sky, 0).slice(painter.width * (painter.height * 3 / 4) until painter.width * (painter.height * 3 / 4 + 1))
        fun jumps(pixels: List<Int>) = pixels.zipWithNext().count { (a, b) -> Rgb.srgb(a).contrastWith(Rgb.srgb(b)) > 1.4 }
        assertTrue(jumps(row(listOf(Unknown, Unknown))) >= 4)
        for (sky in listOf(listOf(Dry, Dry), listOf(Damp, Wet), listOf(Wet, Dry))) assertEquals("$sky", 0, jumps(row(sky)))
    }

    @Test fun `skies with the same weather are not copies of each other`() {
        val painter = SmallSkyPainter(day, greenwich, steps = 2, dark = false)
        assertFalse(painter.paint(listOf(Wet, Wet), 1).contentEquals(painter.paint(listOf(Wet, Wet), 2)))
    }
}
