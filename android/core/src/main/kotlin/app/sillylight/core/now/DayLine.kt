package app.sillylight.core.now

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Hour
import app.sillylight.core.api.LiveSky
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.moon
import app.sillylight.core.sky.sunPosition
import app.sillylight.core.time.LocalTimes
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant

/**
 * The hours ahead as one line that a finger can move along, from the hour that [now] is in to the end of tomorrow.
 *
 * A place on it is a time. [stops] are the places that buttons, arrow keys and TalkBack go to: now, and then every full
 * hour.
 */
class DayLine private constructor(
    private val forecast: Forecast,
    val now: Instant,
    private val live: LiveSky?,
    /** The start of the hour that [now] is in. */
    val from: Instant,
    val to: Instant,
) {
    val cell: CellPoint get() = forecast.cell

    /** With gaps where the forecast has some. */
    val hours: List<Hour> = forecast.hoursFrom(now).filter { it.at < to }

    val stops: List<Instant> = List(((to - from) / 1.hours).toInt()) { if (it == 0) now else from + it.hours }

    private val byTime = hours.associateBy { it.at }

    /** What to draw at a few times, in order. Between them the weather changes evenly. */
    private val marks: List<Pair<Instant, Weather>> = buildList {
        if (live != null) add(now to Weather(live))
        for (hour in forecast.hours) if (live == null || hour.at > now) add(hour.at to Weather(hour))
    }

    fun fraction(at: Instant): Float = ((at - from) / (to - from)).toFloat().coerceIn(0f, 1f)

    /** Never before now, where nothing is left to forecast, and never past the last hour. */
    fun time(fraction: Float): Instant = (from + (to - from) * fraction.toDouble()).coerceIn(now, to - LAST_BIT)

    /** Which of [stops] a time belongs to. */
    fun stop(at: Instant): Int = ((at - from) / 1.hours).toInt().coerceIn(stops.indices)

    /** The numbers for the clock hour that [at] is in. */
    fun hour(at: Instant): Hour? = byTime[from + stop(at).hours]

    /** The sun and the moon where they will be, and the weather of the hours around. */
    fun sky(at: Instant): SkyState {
        val before = marks.lastOrNull { it.first <= at }
        val after = marks.firstOrNull { it.first > at }
        val weather = when {
            before == null || at - before.first >= 1.hours -> Weather.UNKNOWN
            after == null || after.first - before.first > 1.hours -> before.second
            else -> before.second.towards(after.second, (at - before.first) / (after.first - before.first))
        }
        return SkyState(
            sun = sunPosition(cell.lat, cell.lon, at),
            cloudCover = weather.cloud,
            rainMmPerHour = weather.rainMmH,
            windMs = weather.windMs,
            snow = weather.snow ?: 0.0,
            visibilityM = weather.visibilityM,
            moon = moon(cell.lat, cell.lon, at),
        )
    }

    /** What the sky is drawn from. Null means not known. */
    private class Weather(val cloud: Double?, val rainMmH: Double?, val snow: Double?, val windMs: Double?, val visibilityM: Double?) {
        constructor(live: LiveSky) : this(live.cloudPct?.div(100.0), live.rainMmH, live.snowPct?.let(::isSnow), live.windMs, live.visibilityM)

        constructor(hour: Hour) : this(
            hour.cloudPct?.p50?.div(100.0), hour.rainPct?.let(::drawnRain), hour.snowPct?.let(::isSnow), hour.windMs?.p50, hour.visibilityM?.p50,
        )

        fun towards(next: Weather, t: Double) = Weather(
            between(cloud, next.cloud, t),
            between(rainMmH, next.rainMmH, t),
            between(snow, next.snow, t),
            between(windMs, next.windMs, t),
            between(visibilityM, next.visibilityM, t),
        )

        /** Where only one side is known, that side goes half way and no further. */
        private fun between(a: Double?, b: Double?, t: Double): Double? =
            if (a != null && b != null) a + (b - a) * t else if (t < 0.5) a else b

        companion object {
            val UNKNOWN = Weather(null, null, null, null, null)
        }
    }

    companion object {
        /** So that the right-hand end still belongs to the last hour. */
        private val LAST_BIT = 1.hours / 3600

        /** Null when the copy has no hours left. [live] is what the server says to draw now. */
        fun of(forecast: Forecast, now: Instant, live: LiveSky?): DayLine? {
            val from = forecast.hoursFrom(now).firstOrNull()?.at?.takeIf { it <= now } ?: return null
            val times = LocalTimes(forecast.timeZone)
            val endOfTomorrow = times.endOfDay(times.endOfDay(now))
            return DayLine(forecast, now, live, from, minOf(forecast.hours.last().at + 1.hours, endOfTomorrow))
        }

        private fun isSnow(percent: Int): Double = if (percent >= 50) 1.0 else 0.0

        /**
         * An hour comes with a chance of rain and no amount. Its middle forecast is dry below 50%, and from there has
         * at least the 0.2 mm that counts as rain. More rain for a higher chance is only for the picture.
         */
        internal fun drawnRain(percent: Int): Double = if (percent < 50) 0.0 else 0.2 + (percent - 50) / 45.0 * 0.8
    }
}
