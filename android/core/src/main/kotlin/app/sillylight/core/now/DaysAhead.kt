package app.sillylight.core.now

import app.sillylight.core.api.Forecast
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
    /** The likeliest part of the day to be wet, when there are only parts. Their chances cannot be added up. */
    val wettest: OutlookPart? = null,
) {
    /** Part of a strip. Null means not known. */
    data class Slot(val from: Instant, val to: Instant, val rainPct: Int?, val cloud: Double?)
}

/** What is left of today, and the days after it that the forecast has numbers for. */
fun Forecast.strips(now: Instant): List<DayStrip> = daysFrom(now)
    .filter { day -> listOf(day.lowC, day.highC, day.rainPct).any { it != null } }
    .map { day ->
        DayStrip(
            day.date, day.from, day.to, day.lowC, day.highC, day.rainPct,
            hours.filter { it.at >= day.from && it.at < day.to }
                .map { DayStrip.Slot(it.at, it.at + 1.hours, it.rainPct, it.cloudPct?.p50?.div(100.0)) },
        )
    }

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
