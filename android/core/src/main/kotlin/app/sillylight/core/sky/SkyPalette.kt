package app.sillylight.core.sky

import kotlin.math.pow

/**
 * The colours of one sky; [sun] is the disc and [seed] grows the app's theme. The shader, the Android 12 gradient and the theme all start
 * from this, so they can never disagree about what time of day it is.
 */
data class SkyPalette(val zenith: Rgb, val horizon: Rgb, val glow: Rgb, val sun: Rgb, val seed: Rgb) {

    /** The plain sky colour [t] of the way from the top of the screen to the horizon. */
    fun at(t: Double): Rgb = zenith.mix(horizon, skyBlend(t))
}

/**
 * How far from zenith to horizon colour the sky is, [t] of the way down to the horizon. It stays deep for a long way so
 * white text is always readable, then eases into the horizon without a crease. `sky.agsl` uses the same curve.
 */
fun skyBlend(t: Double): Double {
    val c = t.coerceIn(0.0, 1.0)
    return c.pow(9) * (10.0 - 9.0 * c)
}

fun skyPalette(state: SkyState): SkyPalette {
    val clear = clearSky(state.sun.altitude)
    // Not knowing is not good weather: without a cloud amount the sky is washed out, never a clear blue.
    val cloud = (state.cloudCover ?: UNKNOWN_CLOUD).coerceIn(0.0, 1.0)
    val rain = ((state.rainMmPerHour ?: 0.0) / 4.0).coerceIn(0.0, 1.0)
    // Cloud takes the colour out before it takes the light out. Rain does both.
    val drain = 0.80 * cloud * cloud + 0.10 * rain
    val dim = 1.0 - 0.18 * cloud - 0.22 * rain
    fun weather(colour: Rgb): Rgb {
        val slate = SLATE.scale(colour.luminance / SLATE.luminance)
        val drained = colour.mix(colour.grey.mix(slate, 0.5), drain).scale(dim)
        // Street lights keep a cloudy night from going fully black.
        return drained.mix(SLATE, 0.05 * cloud)
    }
    // Fog is as bright as the light it hides, but behind the text never too bright for white letters.
    val fog = fog(state.visibilityM)
    val daylight = clear.horizon.luminance
    fun inFog(colour: Rgb, brightness: Double): Rgb {
        // A little of the hour's own colour stays in it, or every fog would be the same grey.
        val tinted = MIST.scale(brightness / MIST.luminance).mix(colour.scale(brightness / colour.luminance), 0.22)
        return weather(colour).mix(tinted, 0.95 * fog)
    }
    return SkyPalette(
        zenith = inFog(clear.zenith, (0.30 * daylight).coerceAtMost(0.11)),
        horizon = inFog(clear.horizon, (0.95 * daylight).coerceAtMost(0.5)),
        glow = clear.glow.scale((1.0 - 0.8 * cloud) * (1.0 - 0.6 * fog)),
        sun = clear.sun,
        seed = if (cloud > 0.7) GREY_DAY_SEED else clear.seed,
    )
}

private class Stop(val altitude: Double, zenith: Int, horizon: Int, glow: Int, sun: Int, seed: Int) {
    val colours = SkyPalette(Rgb.srgb(zenith), Rgb.srgb(horizon), Rgb.srgb(glow), Rgb.srgb(sun), Rgb.srgb(seed))
}

private val NIGHT = Stop(-16.0, zenith = 0x060B1E, horizon = 0x111C3D, glow = 0x000000, sun = 0xFF9A5C, seed = 0x3D4FA3)

/** Clear skies by the sun's altitude in degrees, lowest first. */
private val STOPS = listOf(
    NIGHT,
    Stop(-9.0, zenith = 0x0B1537, horizon = 0x2F3F75, glow = 0x2A1E3C, sun = 0xFF9A5C, seed = 0x4A56B0),
    Stop(-4.0, zenith = 0x1A2B5E, horizon = 0xB0667C, glow = 0x7A3A3A, sun = 0xFFA263, seed = 0x9A4F86),
    Stop(0.0, zenith = 0x274584, horizon = 0xF0935E, glow = 0xE0703A, sun = 0xFFB878, seed = 0xC75B39),
    Stop(5.0, zenith = 0x26549A, horizon = 0xF5C48E, glow = 0xF2A65A, sun = 0xFFDFAE, seed = 0xB7791F),
    Stop(14.0, zenith = 0x184F9C, horizon = 0xA9D2F0, glow = 0xF7D9A0, sun = 0xFFF6E2, seed = 0x2C6FB8),
    Stop(40.0, zenith = 0x1452B2, horizon = 0x95CBF2, glow = 0xFFF0CC, sun = 0xFFFCF4, seed = 0x1668C7),
)

/** Enough to take most of the blue out. No clouds are drawn for it. */
private const val UNKNOWN_CLOUD = 0.75

private val SLATE = Rgb.srgb(0x5F7488)

private val MIST = Rgb.srgb(0xC6D2DA)

/** Bluer than the real sky, or the whole app would turn to concrete. */
private val GREY_DAY_SEED = Rgb.srgb(0x3F6A94)

private fun clearSky(altitude: Double): SkyPalette {
    val above = STOPS.firstOrNull { it.altitude >= altitude } ?: return STOPS.last().colours
    val below = STOPS.lastOrNull { it.altitude < altitude } ?: return NIGHT.colours
    val t = (altitude - below.altitude) / (above.altitude - below.altitude)
    val a = below.colours
    val b = above.colours
    return SkyPalette(
        zenith = a.zenith.mix(b.zenith, t),
        horizon = a.horizon.mix(b.horizon, t),
        glow = a.glow.mix(b.glow, t),
        sun = a.sun.mix(b.sun, t),
        // Picked, never mixed: half way between amber and blue is mauve, which no sky is.
        seed = if (t < 0.5) a.seed else b.seed,
    )
}
