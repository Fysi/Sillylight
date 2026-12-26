package app.sillylight.core.now

import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Hour
import app.sillylight.core.api.Outlook
import app.sillylight.core.api.OutlookPart
import app.sillylight.core.time.LocalTimes
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import kotlinx.datetime.LocalDate

/** One day as a strip of sky with the chance of rain in it. */
data class DayStrip(
    val date: LocalDate,
    val from: Instant,
    val to: Instant,
    val lowC: Int?,
    val highC: Int?,
    /** The chance for the whole day. The outlook has none: see [wettest]. */
    val rainPct: Int?,
    val slots: List<Slot>,
    /** The chance of snow is at least this. Null when it is not worth a word. */
    val snowPct: Int? = null,
    /** Whether rain is worth a word. It is not when nearly all of [rainPct] would come down as snow. */
    val rains: Boolean = true,
    /** The likeliest part of the day to be wet, when there are only parts. Their chances cannot be added up. */
    val wettest: OutlookPart? = null,
) {
    /** Part of a strip. Null means not known. */
    data class Slot(val from: Instant, val to: Instant, val rainPct: Int?, val cloud: Double?, val snowPct: Int? = null)

    /** When rain is likeliest, or snow if that is all there is to say. Null when it never is likely. */
    val likeliest: Slot?
        get() {
            fun Slot.chance() = (if (rains) rainPct else snowPct) ?: 0
            return slots.maxByOrNull { it.chance() }?.takeIf { it.chance() >= 30 }
        }
}

/** What is left of today, and the days after it that the forecast has numbers for. */
fun Forecast.strips(now: Instant): List<DayStrip> = daysFrom(now)
    .filter { day -> listOf(day.lowC, day.highC, day.rainPct).any { it != null } }
    .map { day ->
        val hours = hours.filter { it.at >= day.from && it.at < day.to }
        val snow = day.snowPct?.takeIf(::isNews)
        DayStrip(
            day.date, day.from, day.to, day.lowC, day.highC, day.rainPct,
            hours.map { DayStrip.Slot(it.at, it.at + 1.hours, it.rainPct, it.cloudPct?.p50?.div(100.0), it.snowPct) },
            snow, rains = snow == null || day.rainPct != null && (4 * snow < 3 * day.rainPct || hours.any { it.mayRain }),
        )
    }

/** Whether more could fall than snow. The server draws the same line for its headline. */
private val Hour.mayRain: Boolean get() = rainPct != null && rainPct - (snowPct ?: 0) > 20

/** The days after [last], from the parts of them. */
fun Outlook.strips(now: Instant, last: LocalDate?): List<DayStrip> {
    val times = LocalTimes(timeZone)
    val ahead = parts.filter { it.to > now }
    return ahead.filter { last == null || times.date(it.from) > last }
        .groupBy { times.date(it.from) }
        .map { (date, parts) ->
            val from = times.startOfDay(date)
            val to = times.endOfDay(from)
            DayStrip(
                date, from, to,
                parts.mapNotNull { it.lowC }.minOrNull(), parts.mapNotNull { it.highC }.maxOrNull(), rainPct = null,
                // In summer time the evening goes on until 1am.
                ahead.filter { it.to > from && it.from < to }.map { DayStrip.Slot(it.from, it.to, it.rainPct, it.cloudPct?.div(100.0)) },
                wettest = parts.filter { it.rainPct != null }.maxByOrNull { it.rainPct!! },
            )
        }
}

enum class PartOfDay { EarlyHours, Morning, Afternoon, Evening }

/** What to call six hours that begin at [at]. They start at 12, 6, 12 and 6, or an hour later in summer time. */
fun LocalTimes.partOfDay(at: Instant): PartOfDay = when (hour(at)) {
    in 0..4 -> PartOfDay.EarlyHours
    in 5..11 -> PartOfDay.Morning
    in 12..16 -> PartOfDay.Afternoon
    else -> PartOfDay.Evening
}
