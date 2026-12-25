package app.sillylight.core.sky

import kotlin.math.asin
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.tan
import kotlin.time.Instant

/** Degrees. Azimuth runs clockwise from north. */
data class SunPosition(val altitude: Double, val azimuth: Double)

/**
 * Low-precision solar position (Astronomical Almanac formula, about 0.01 degrees, no refraction).
 * Good enough to paint a sky. Your Patch uses the server's more careful version.
 */
fun sunPosition(latitude: Double, longitude: Double, at: Instant): SunPosition {
    val days = (at.epochSeconds - J2000_EPOCH_SECONDS) / 86_400.0
    val meanLongitude = 280.460 + 0.9856474 * days
    val meanAnomaly = radians(357.528 + 0.9856003 * days)
    val eclipticLongitude = radians(meanLongitude + 1.915 * sin(meanAnomaly) + 0.020 * sin(2 * meanAnomaly))
    val obliquity = radians(23.439 - 0.0000004 * days)
    val declination = asin(sin(obliquity) * sin(eclipticLongitude))
    val rightAscension = atan2(cos(obliquity) * sin(eclipticLongitude), cos(eclipticLongitude))
    val siderealDegrees = 280.46061837 + 360.98564736629 * days + longitude
    val hourAngle = radians(siderealDegrees) - rightAscension
    val lat = radians(latitude)
    val altitude = asin(sin(lat) * sin(declination) + cos(lat) * cos(declination) * cos(hourAngle))
    val azimuth = atan2(sin(hourAngle), cos(hourAngle) * sin(lat) - tan(declination) * cos(lat))
    return SunPosition(degrees(altitude), (degrees(azimuth) + 180.0).mod(360.0))
}

/** 2000-01-01T12:00:00Z */
private const val J2000_EPOCH_SECONDS = 946_728_000L

private fun radians(degrees: Double) = Math.toRadians(degrees)
private fun degrees(radians: Double) = Math.toDegrees(radians)
