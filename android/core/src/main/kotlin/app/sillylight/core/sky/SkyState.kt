package app.sillylight.core.sky

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.LiveSky
import app.sillylight.core.api.Sky
import app.sillylight.core.load.Screen
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant

/** What the shader, the gradient and the theme are drawn from. Null means not known, and is not drawn. */
data class SkyState(
    val sun: SunPosition,
    val cloudCover: Double? = null,
    val rainMmPerHour: Double? = null,
    val windMs: Double? = null,
    val snow: Boolean = false,
)

/** [live] must be about [now], as [liveAt] gives it. Without it, only the time of day is drawn. */
fun skyState(cell: CellPoint, now: Instant, live: LiveSky?): SkyState = SkyState(
    sun = sunPosition(cell.lat, cell.lon, now),
    cloudCover = live?.cloudPct?.div(100.0),
    rainMmPerHour = live?.rainMmH,
    windMs = live?.windMs,
    snow = (live?.snowPct ?: 0) >= 50,
)

/** What the server says to draw, for the hour it said it about. An older copy says nothing about the sky now. */
fun Screen<Sky>.liveAt(now: Instant): LiveSky? =
    (this as? Screen.Shown)?.takeIf { now - it.at < 1.hours }?.value?.live

/** Shader inputs that are not colours. Fractions of the screen's width and height, or 0 to 1. */
data class SkyGeometry(
    val textBottom: Double,
    val horizonY: Double,
    val sunX: Double,
    val sunY: Double,
    val sunlight: Double,
    val cloud: Double,
    val rain: Double,
    val night: Double,
    val snow: Double,
    val drift: Double,
)

/**
 * [textBottom] is where white text on the bare sky ends, as a fraction of the screen height. The layout measures it,
 * so the sky stays readable at any font size: the sun and its glow live in the strip between the text and the horizon,
 * and that strip moves down as the text grows.
 *
 * The view faces south, as the sun does in the UK, with east on the left.
 */
fun skyGeometry(state: SkyState, textBottom: Double): SkyGeometry {
    val bottom = textBottom.coerceIn(0.14, 1.4)
    val horizonY = bottom / TEXT_BAND
    val highest = bottom + SUN_RADIUS + 0.01
    val altitude = state.sun.altitude.coerceAtMost(HIGHEST_UK_SUN)
    val rate = state.rainMmPerHour ?: 0.0
    val snow = state.snow && rate > 0.0
    return SkyGeometry(
        textBottom = bottom,
        horizonY = horizonY,
        sunX = (0.5 + (state.sun.azimuth - 180.0) / 300.0).coerceIn(0.08, 0.92),
        sunY = horizonY - altitude / HIGHEST_UK_SUN * (horizonY - highest),
        // A bright sun would promise a clear sky, so there is none when the cloud is not known.
        sunlight = if (state.cloudCover == null) 0.0 else ramp(state.sun.altitude, -6.0, 1.0),
        cloud = (state.cloudCover ?: 0.0).coerceIn(0.0, 1.0),
        // 4 mm in an hour is already heavy for the UK.
        rain = if (snow) 0.0 else (rate / 4.0).coerceIn(0.0, 1.0),
        // Stars promise a clear sky too.
        night = if (state.cloudCover == null) 0.0 else 1.0 - ramp(state.sun.altitude, -14.0, -4.0),
        snow = if (snow) (0.35 + rate / 3.0).coerceIn(0.0, 1.0) else 0.0,
        drift = (0.15 + (state.windMs ?: 0.0) / 14.0).coerceIn(0.15, 1.6),
    )
}

/** Bare text may use this much of the sky between the top of the screen and the horizon. */
const val TEXT_BAND = 0.70

/** As a fraction of the screen's height. `sky.agsl` uses the same. */
const val SUN_RADIUS = 0.036

private const val HIGHEST_UK_SUN = 62.0

/** 0 at or below [from], 1 at or above [to], smooth between. */
internal fun ramp(value: Double, from: Double, to: Double): Double {
    val t = ((value - from) / (to - from)).coerceIn(0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)
}
