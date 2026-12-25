package app.sillylight.core.now

import app.sillylight.core.api.CellPoint
import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.skyPalette
import app.sillylight.core.sky.sunPosition
import kotlin.time.Instant

/**
 * The colour of one moment in a strip of sky that is read from left to right. It is the upper sky with some of the
 * horizon in it, or dawn and dusk would not show, and dark enough for white words and for [RAIN_ON_STRIP].
 */
fun stripColour(cell: CellPoint, at: Instant, cloud: Double?): Rgb {
    val palette = skyPalette(SkyState(sunPosition(cell.lat, cell.lon, at), cloud, rainMmPerHour = 0.0, windMs = null))
    val colour = palette.zenith.mix(palette.horizon, 0.32)
    return colour.scale((BRIGHTEST_STRIP / colour.luminance).coerceAtMost(1.0))
}

/** The same in both themes, because the strip is too. */
val RAIN_ON_STRIP = Rgb.srgb(0xA6E3FF)

private const val BRIGHTEST_STRIP = 0.17
