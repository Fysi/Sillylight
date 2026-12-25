package app.sillylight.core.moments

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.SkyStep
import app.sillylight.core.api.Window
import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.SunPosition
import app.sillylight.core.sky.ramp
import app.sillylight.core.sky.skyPalette
import app.sillylight.core.sky.sunPosition
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.sin

/**
 * How one kind of weather looks in the light of one hour.
 *
 * The versions only tell us about rain, so there is no sun and there are no stars: both would promise a clear sky. The
 * light is that of the hour. What tells the steps apart without colour is how deep the cloud hangs and how much falls.
 */
data class StepLook(val high: Rgb, val low: Rgb, val cloud: Rgb, val rain: Rgb, val cloudDepth: Double)

/** [sunAltitude] is in degrees. [dark] turns the light down for the dark theme. */
fun stepLook(step: SkyStep, sunAltitude: Double, dark: Boolean): StepLook {
    if (step == SkyStep.Unknown) return if (dark) UNKNOWN_DARK else UNKNOWN
    val weather = WEATHER.getValue(step)
    val light = if (dark) weather.lightInDarkTheme else weather.light
    fun weathered(colour: Rgb): Rgb {
        val slate = STORM.scale(colour.luminance / STORM.luminance)
        // Some light always gets through, or a downpour at night would be a hole in the wall.
        return colour.mix(slate, weather.storm).scale(light).mix(STORM, 0.12 * weather.storm)
    }
    // Night is painted as late dusk, or every hour of a winter evening would be the same black square.
    val palette = skyPalette(SkyState(SunPosition(sunAltitude.coerceAtLeast(DARKEST), 180.0), weather.cover, weather.rainMmPerHour))
    val high = weathered(palette.at(0.62))
    val low = weathered(palette.at(1.0))
    return StepLook(
        high = high,
        low = low,
        cloud = high.scale(0.7),
        rain = if (low.luminance > 0.18) INK else PALE,
        cloudDepth = weather.cloudDepth,
    )
}

/**
 * Paints the small skies of one wall. They all show the same hours, so they share the light, and it is worked out once.
 * The pictures are small on purpose: clouds are soft, and a phone scales them up.
 */
class SmallSkyPainter(private val covers: Window, private val cell: CellPoint, private val steps: Int, private val dark: Boolean) {
    val width = (steps * 8).coerceIn(48, 128)
    val height = 48

    /** Every kind of weather in the light at the middle of every step. */
    private val looks: List<Map<SkyStep, StepLook>> = List(steps) { step ->
        val sun = sunPosition(cell.lat, cell.lon, covers.from + (covers.to - covers.from) * ((step + 0.5) / steps))
        SkyStep.entries.associateWith { stepLook(it, sun.altitude, dark) }
    }

    /** What falls in [step] is drawn over the picture, because it moves. */
    fun look(sky: SmallSky, step: Int): StepLook = looks[step].getValue(sky[step])

    /** Opaque 0xAARRGGBB, row by row. Skies with the same weather and another [seed] have other clouds and hills. */
    fun paint(sky: SmallSky, seed: Int): IntArray {
        val pixels = IntArray(width * height)
        for (x in 0 until width) {
            val look = blended(sky, x)
            val unknown = sky[(x * steps / width).coerceAtMost(steps - 1)] == SkyStep.Unknown
            val cloudEnd = look.cloudDepth * (0.72 + 0.5 * billow((x + 0.5) / height, seed))
            val land = 1.0 - 0.07 - 0.09 * billow((x + 0.5) / height * 0.45, seed + 5)
            for (y in 0 until height) {
                val down = (y + 0.5) / height
                var colour = look.high.mix(look.low, ramp(down, 0.05, 1.0))
                // Lighter towards its belly, so that it has a shape and is not a lid.
                val cloud = look.cloud.scale(0.62 + 0.45 * (down / cloudEnd.coerceAtLeast(0.01)).coerceAtMost(1.0))
                colour = colour.mix(cloud, 1.0 - ramp(down, cloudEnd - 0.05, cloudEnd + 0.05))
                // Some land to rain on, or a clear sky would be a coloured button.
                if (!unknown) colour = colour.mix(look.low.scale(0.3), ramp(down, land - 0.02, land + 0.02))
                // Hatched, as on any map with a gap in it.
                if (unknown && (x + y).mod(12) < 3) colour = colour.scale(0.55)
                pixels[y * width + x] = colour.toArgb()
            }
        }
        return pixels
    }

    /** One step melts into the next around the hour where they meet. */
    private fun blended(sky: SmallSky, x: Int): StepLook {
        val along = (x + 0.5) / width * steps
        val here = along.toInt().coerceAtMost(steps - 1)
        val fromMiddle = along - here - 0.5
        val next = (if (fromMiddle < 0) here - 1 else here + 1).coerceIn(0, steps - 1)
        val a = look(sky, here)
        if (sky[here] == SkyStep.Unknown || sky[next] == SkyStep.Unknown) return a // A gap in what we know has a hard edge.
        return a.mix(look(sky, next), 0.5 * ramp(abs(fromMiddle), 0.1, 0.5))
    }

    /** 0 to 1: the round undersides of clouds, a few to a sky. */
    private fun billow(along: Double, seed: Int): Double {
        val shift = seed * 0.37
        return 0.65 * abs(sin(PI * (along * 1.7 + shift))) + 0.35 * abs(sin(PI * (along * 3.9 + shift * 2.3)))
    }
}

private fun StepLook.mix(other: StepLook, amount: Double) = StepLook(
    high.mix(other.high, amount), low.mix(other.low, amount), cloud.mix(other.cloud, amount), rain,
    cloudDepth + (other.cloudDepth - cloudDepth) * amount,
)

/** [storm] is how much of the colour is the blue-grey of heavy cloud. */
private class Weather(
    val cover: Double, val rainMmPerHour: Double, val light: Double, val lightInDarkTheme: Double, val storm: Double, val cloudDepth: Double,
)

private val WEATHER = mapOf(
    SkyStep.Dry to Weather(cover = 0.1, rainMmPerHour = 0.0, light = 1.0, lightInDarkTheme = 0.68, storm = 0.0, cloudDepth = 0.0),
    SkyStep.Damp to Weather(cover = 0.72, rainMmPerHour = 0.3, light = 0.8, lightInDarkTheme = 0.56, storm = 0.3, cloudDepth = 0.24),
    SkyStep.Wet to Weather(cover = 0.92, rainMmPerHour = 2.5, light = 0.42, lightInDarkTheme = 0.32, storm = 0.8, cloudDepth = 0.42),
    SkyStep.Washout to Weather(cover = 1.0, rainMmPerHour = 9.0, light = 0.13, lightInDarkTheme = 0.12, storm = 1.0, cloudDepth = 0.56),
)

private fun unknown(grey: Int) = Rgb.srgb(grey).let { StepLook(it, it, it, INK, cloudDepth = 0.0) }

private val STORM = Rgb.srgb(0x4A6785)
private val INK = Rgb.srgb(0x0E2A47)
private val PALE = Rgb.srgb(0xDCEBFA)
private val UNKNOWN = unknown(0xB9BDC2)
private val UNKNOWN_DARK = unknown(0x7B8086)
private const val DARKEST = -7.0
