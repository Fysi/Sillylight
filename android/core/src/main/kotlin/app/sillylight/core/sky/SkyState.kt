package app.sillylight.core.sky

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.LiveSky
import app.sillylight.core.api.Sky
import app.sillylight.core.load.Screen
import kotlin.math.abs
import kotlin.math.log10
import kotlin.math.pow
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant

/** What the shader, the gradient and the theme are drawn from. Null means not known, and is not drawn. */
data class SkyState(
    val sun: SunPosition,
    val cloudCover: Double? = null,
    val rainMmPerHour: Double? = null,
    val windMs: Double? = null,
    /** How much of what falls is snow, 0 to 1. */
    val snow: Double = 0.0,
    val visibilityM: Double? = null,
    val moon: Moon? = null,
)

/** [live] must be about [now], as [liveAt] gives it. Without it, only the time of day is drawn. */
fun skyState(cell: CellPoint, now: Instant, live: LiveSky?): SkyState = SkyState(
    sun = sunPosition(cell.lat, cell.lon, now),
    cloudCover = live?.cloudPct?.div(100.0),
    rainMmPerHour = live?.rainMmH,
    windMs = live?.windMs,
    snow = if ((live?.snowPct ?: 0) >= 50) 1.0 else 0.0,
    visibilityM = live?.visibilityM,
    moon = moon(cell.lat, cell.lon, now),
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
    val fog: Double,
    /** Null when it is down, or when we do not know whether cloud hides it. */
    val moon: DrawnMoon?,
)

/** [sunward] is in degrees, clockwise from straight up. */
data class DrawnMoon(val x: Double, val y: Double, val lit: Double, val sunward: Double, val strength: Double)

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
    fun across(azimuth: Double) = (0.5 + (azimuth - 180.0) / 300.0).coerceIn(0.08, 0.92)
    fun up(altitude: Double): Double {
        val height = (abs(altitude).coerceAtMost(HIGHEST_UK_SUN) / HIGHEST_UK_SUN).pow(LOW_SKY)
        return horizonY - (if (altitude < 0) -height else height) * (horizonY - highest)
    }
    val rate = state.rainMmPerHour ?: 0.0
    val falling = ramp(rate, 0.0, 0.2)
    // Stars, a moon and a bright sun all promise a clear sky, so there are none when the cloud is not known.
    val seen = if (state.cloudCover == null) 0.0 else 1.0
    return SkyGeometry(
        textBottom = bottom,
        horizonY = horizonY,
        sunX = across(state.sun.azimuth),
        sunY = up(state.sun.altitude),
        sunlight = seen * ramp(state.sun.altitude, -6.0, 1.0),
        cloud = (state.cloudCover ?: 0.0).coerceIn(0.0, 1.0),
        // 4 mm in an hour is already heavy for the UK.
        rain = (rate / 4.0).coerceIn(0.0, 1.0) * (1.0 - state.snow),
        night = seen * (1.0 - ramp(state.sun.altitude, -14.0, -4.0)),
        // Even light snow fills the air.
        snow = falling * (0.35 + rate / 3.0).coerceIn(0.0, 1.0) * state.snow,
        drift = (0.15 + (state.windMs ?: 0.0) / 14.0).coerceIn(0.15, 1.6),
        fog = fog(state.visibilityM),
        moon = state.moon?.takeIf { it.altitude > -2.0 && seen > 0.0 }?.let {
            // By day it is pale, and lost in the bright haze over the horizon.
            val pale = ramp(state.sun.altitude, -8.0, 1.0) * (1.0 - 0.25 * ramp(it.altitude, 3.0, 15.0))
            DrawnMoon(across(it.azimuth), up(it.altitude), it.lit, it.sunward, strength = 1.0 - pale)
        },
    )
}

/**
 * How thick to draw it, from nothing at 6 km to all of it at 200 m. The Met Office calls it fog below 1 km. An eye
 * notices each halving about the same, hence the logarithm.
 */
internal fun fog(visibilityM: Double?): Double =
    if (visibilityM == null) 0.0 else 1.0 - ramp(log10(visibilityM.coerceAtLeast(1.0)), log10(200.0), log10(6000.0))

/** Bare text may use this much of the sky between the top of the screen and the horizon. */
const val TEXT_BAND = 0.70

/** As a fraction of the screen's height. `sky.agsl` uses the same. */
const val SUN_RADIUS = 0.036

private const val HIGHEST_UK_SUN = 62.0

/** Below 1 stretches the bottom of the sky, or the winter sun would hardly leave the horizon in this narrow strip. */
private const val LOW_SKY = 0.6

/** 0 at or below [from], 1 at or above [to], smooth between. */
internal fun ramp(value: Double, from: Double, to: Double): Double {
    val t = ((value - from) / (to - from)).coerceIn(0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)
}
