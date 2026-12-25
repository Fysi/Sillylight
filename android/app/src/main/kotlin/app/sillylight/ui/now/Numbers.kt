package app.sillylight.ui.now

import android.content.res.Resources
import androidx.compose.ui.text.TextStyle
import app.sillylight.R
import app.sillylight.core.api.Hour
import app.sillylight.core.api.Range
import app.sillylight.core.now.compassPoint
import app.sillylight.core.now.isNews
import kotlin.math.roundToInt
import kotlin.time.Duration
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours

/** Digits of one width, so that a number does not jump about while it changes. */
val TextStyle.steady: TextStyle get() = copy(fontFeatureSettings = "tnum")

fun Resources.degrees(celsius: Int?): String = celsius?.let { getString(R.string.degrees, it) } ?: getString(R.string.unknown)

fun Resources.percent(percent: Int?): String = percent?.let { getString(R.string.percent, it) } ?: getString(R.string.unknown)

fun Resources.speed(ms: Range?): String =
    ms?.let { getString(R.string.miles_an_hour, (it.p50 * MPH_IN_ONE_MS).roundToInt()) } ?: getString(R.string.unknown)

/** The middle of a range, rounded. */
val Range?.middle: Int? get() = this?.p50?.roundToInt()

/** Like "7 degrees", for reading aloud. */
fun Resources.spokenDegrees(celsius: Int?): String =
    celsius?.let { getQuantityString(R.plurals.now_degrees, it, it) } ?: getString(R.string.now_temperature_unknown)

fun Resources.rainChance(percent: Int?): String =
    percent?.let { getString(R.string.now_rain_chance, it) } ?: getString(R.string.now_rain_unknown)

/** Like "Saturday, 3pm: 7 degrees, 35% chance of rain". */
fun Resources.spokenHour(time: String, hour: Hour?): String =
    (listOf(getString(R.string.now_spoken, time, spokenDegrees(hour?.tempC.middle), rainChance(hour?.rainPct))) + snowAndLightning(hour))
        .joinToString()

/** Like "80% chance of snow", or "snow 80%" for a row of numbers. Nothing about what next to never happens. */
fun Resources.snowAndLightning(hour: Hour?, short: Boolean = false): List<String> = listOf(
    (if (short) R.string.now_snow_short else R.string.now_snow_chance) to hour?.snowPct,
    (if (short) R.string.now_lightning_short else R.string.now_lightning_chance) to hour?.lightningPct,
).filter { isNews(it.second) }.map { (words, percent) -> getString(words, percent) }

fun Resources.compass(degrees: Double): String = getStringArray(R.array.now_compass)[compassPoint(degrees)]

/** Like "14 km", "300 m" or, in thick fog, "40 m". */
fun Resources.distance(metres: Double?): String = when {
    metres == null -> getString(R.string.unknown)
    metres < 95 -> getString(R.string.now_metres, (metres / 10).roundToInt() * 10)
    metres < 950 -> getString(R.string.now_metres, (metres / 100).roundToInt() * 100)
    else -> getString(R.string.now_kilometres, (metres / 1000).roundToInt())
}

/** Like "The oldest number here is 3 hours old". */
fun Resources.oldest(age: Duration): String = when {
    age < 1.hours -> getString(R.string.now_oldest_recent)
    age < 2.days -> age.inWholeHours.toInt().let { getQuantityString(R.plurals.now_oldest_hours, it, it) }
    else -> age.inWholeDays.toInt().let { getQuantityString(R.plurals.now_oldest_days, it, it) }
}

private const val MPH_IN_ONE_MS = 2.236936
