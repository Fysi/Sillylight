package app.sillylight.ui.patch

import android.content.res.Resources
import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.MotionDurationScale
import app.sillylight.R
import app.sillylight.core.api.Season
import app.sillylight.core.patch.Compass
import app.sillylight.core.patch.LitDay
import app.sillylight.core.patch.Way
import app.sillylight.core.sky.SunPosition
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.datetime.LocalDate
import kotlinx.datetime.toJavaLocalDate

/** Like "2.5 m north-east". */
fun Resources.way(way: Way): String = getString(R.string.patch_way, metres(way.metres), compass(way.towards))

/** Like "2.5 m", to half a metre. */
fun Resources.metres(metres: Double): String {
    val halves = (metres * 2).roundToInt()
    return getString(R.string.patch_metres, if (halves % 2 == 0) "${halves / 2}" else "${halves / 2}.5")
}

fun Resources.compass(towards: Compass): String = getString(
    when (towards) {
        Compass.North -> R.string.patch_compass_north
        Compass.NorthEast -> R.string.patch_compass_north_east
        Compass.East -> R.string.patch_compass_east
        Compass.SouthEast -> R.string.patch_compass_south_east
        Compass.South -> R.string.patch_compass_south
        Compass.SouthWest -> R.string.patch_compass_south_west
        Compass.West -> R.string.patch_compass_west
        Compass.NorthWest -> R.string.patch_compass_north_west
    },
)

/** Like "3 h 40 min". */
fun Resources.length(minutes: Int): String = when {
    minutes == 0 -> getString(R.string.patch_no_sun)
    minutes < 60 -> getString(R.string.patch_minutes, minutes)
    minutes % 60 == 0 -> getString(R.string.patch_hours, minutes / 60)
    else -> getString(R.string.patch_hours_minutes, minutes / 60, minutes % 60)
}

/** Whether the patch is in the sun, in the words that go with the picture. */
fun Resources.light(sun: SunPosition, litPct: Int): String = getString(
    when {
        sun.altitude <= 0 -> R.string.patch_sun_down
        litPct == 100 -> R.string.patch_lit_all
        LitDay.isMost(litPct) -> R.string.patch_lit_most
        litPct > 0 -> R.string.patch_lit_some
        else -> R.string.patch_lit_none
    },
)

/** Like "Sun 15° up in the south". Null at night, when there is nothing to add. */
fun Resources.height(sun: SunPosition): String? =
    if (sun.altitude <= 0) null else getString(R.string.patch_sun_up, sun.altitude.roundToInt(), compass(Compass.of(sun.azimuth)))

/** Only for when the server's own sentence about it is not there. */
fun Resources.season(season: Season, today: LocalDate): String = when (season) {
    Season.AllYear -> getString(R.string.patch_all_year)
    Season.Never -> getString(R.string.patch_never)
    is Season.Leaves -> days(R.string.patch_leaves, R.string.patch_leaves_on, season.earliest, season.latest, today)
    is Season.Returns -> days(R.string.patch_returns, R.string.patch_returns_on, season.earliest, season.latest, today)
    Season.TooManyGaps, Season.Unknown -> getString(R.string.patch_season_unknown)
}

private fun Resources.days(@StringRes between: Int, @StringRes on: Int, first: LocalDate, last: LocalDate, today: LocalDate): String =
    if (first == last) getString(on, longDate(first, today)) else getString(between, longDate(first, today), longDate(last, today))

/** Like "Friday 25 December", with the year if it is another one. */
fun longDate(date: LocalDate, today: LocalDate): String =
    (if (date.year == today.year) LONG_DATE else LONG_DATE_AND_YEAR).format(date.toJavaLocalDate())

/** Whether the user has switched off animations in the phone's accessibility settings. */
@Composable
fun animationsAreOff(): Boolean = rememberCoroutineScope().coroutineContext[MotionDurationScale]?.scaleFactor == 0f

private val LONG_DATE = DateTimeFormatter.ofPattern("EEEE d MMMM", Locale.UK)
private val LONG_DATE_AND_YEAR = DateTimeFormatter.ofPattern("EEEE d MMMM yyyy", Locale.UK)
