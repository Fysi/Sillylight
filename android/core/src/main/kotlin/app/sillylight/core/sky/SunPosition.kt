package app.sillylight.core.sky

import kotlin.math.asin
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.tan
import kotlin.time.Instant

/** Degrees: altitude above the horizon and azimuth clockwise from true north. */
data class SunPosition(val altitude: Double, val azimuth: Double)

/**
 * Low-precision solar position (Astronomical Almanac formula, about 0.01 degrees, no refraction).
 * Good enough to paint a sky. Your Patch uses the server's more careful version.
 */
fun sunPosition(latitude: Double, longitude: Double, at: Instant): SunPosition {
    val days = daysSince2000(at)
    val (altitude, azimuth) = overhead(sunLongitude(days), 0.0, days, latitude, longitude)
    return SunPosition(altitude, azimuth)
}

/** Along the ecliptic, in degrees. */
internal fun sunLongitude(days: Double): Double {
    val meanAnomaly = radians(357.528 + 0.9856003 * days)
    return 280.460 + 0.9856474 * days + 1.915 * sin(meanAnomaly) + 0.020 * sin(2 * meanAnomaly)
}

/** Altitude and azimuth of something at [longitude0] and [latitude0] on the ecliptic. Everything is in degrees. */
internal fun overhead(longitude0: Double, latitude0: Double, days: Double, latitude: Double, longitude: Double): Pair<Double, Double> {
    val along = radians(longitude0)
    val off = radians(latitude0)
    val obliquity = radians(23.439 - 0.0000004 * days)
    val declination = asin(sin(off) * cos(obliquity) + cos(off) * sin(obliquity) * sin(along))
    val rightAscension = atan2(cos(off) * cos(obliquity) * sin(along) - sin(off) * sin(obliquity), cos(off) * cos(along))
    val hourAngle = radians(280.46061837 + 360.98564736629 * days + longitude) - rightAscension
    val lat = radians(latitude)
    val altitude = asin(sin(lat) * sin(declination) + cos(lat) * cos(declination) * cos(hourAngle))
    val azimuth = atan2(sin(hourAngle), cos(hourAngle) * sin(lat) - tan(declination) * cos(lat))
    return degrees(altitude) to (degrees(azimuth) + 180.0).mod(360.0)
}

internal fun daysSince2000(at: Instant) = (at.epochSeconds - J2000_EPOCH_SECONDS) / 86_400.0

/** 2000-01-01T12:00:00Z */
private const val J2000_EPOCH_SECONDS = 946_728_000L

internal fun radians(degrees: Double) = Math.toRadians(degrees)
internal fun degrees(radians: Double) = Math.toDegrees(radians)
