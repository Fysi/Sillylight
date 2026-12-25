package app.sillylight.core.sky

import kotlin.math.acos
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.sin
import kotlin.time.Instant

/**
 * The moon as it stands in the sky, in degrees like [SunPosition].
 *
 * [lit] is the share of its face in sunlight. [sunward] is where its lit side points: clockwise from straight up, for
 * someone who looks at it.
 */
data class Moon(val altitude: Double, val azimuth: Double, val lit: Double, val sunward: Double)

/**
 * The Astronomical Almanac's low-precision formula for the moon, about 0.3 degrees, which is half its width. `MoonTest`
 * compares it with a full ephemeris.
 */
fun moon(latitude: Double, longitude: Double, at: Instant): Moon {
    val days = daysSince2000(at)
    val t = days / 36_525.0
    fun wave(size: Double, start: Double, speed: Double) = size * sin(radians(start + speed * t))
    val along = 218.32 + 481_267.881 * t +
        wave(6.29, 135.0, 477_198.87) - wave(1.27, 259.3, -413_335.36) + wave(0.66, 235.7, 890_534.22) +
        wave(0.21, 269.9, 954_397.74) - wave(0.19, 357.5, 35_999.05) - wave(0.11, 186.5, 966_404.03)
    val off = wave(5.13, 93.3, 483_202.02) + wave(0.28, 228.2, 960_400.89) - wave(0.28, 318.3, 6_003.15) -
        wave(0.17, 217.6, -407_332.21)
    val parallax = 0.9508 + 0.0518 * cos(radians(135.0 + 477_198.87 * t))
    val (fromTheCentre, azimuth) = overhead(along, off, days, latitude, longitude)
    // It is near enough to stand lower for us than it does from the middle of the earth.
    val altitude = fromTheCentre - parallax * cos(radians(fromTheCentre))

    val apart = acos((cos(radians(off)) * cos(radians(along - sunLongitude(days)))).coerceIn(-1.0, 1.0))
    val sun = sunPosition(latitude, longitude, at)
    val round = radians(sun.azimuth - azimuth)
    val (moonUp, sunUp) = radians(altitude) to radians(sun.altitude)
    val sunward = atan2(sin(round) * cos(sunUp), cos(moonUp) * sin(sunUp) - sin(moonUp) * cos(sunUp) * cos(round))
    return Moon(altitude, azimuth, lit = (1.0 - cos(apart)) / 2.0, sunward = degrees(sunward).mod(360.0))
}
