package app.sillylight.core.moments

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.SkyStep
import app.sillylight.core.api.Window
import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.sunPosition
import app.sillylight.core.time.LocalTimes
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import kotlinx.datetime.DateTimeUnit
import kotlinx.datetime.DayOfWeek
import kotlinx.datetime.LocalDate
import kotlinx.datetime.daysUntil
import kotlinx.datetime.isoDayNumber
import kotlinx.datetime.plus

/** A day and whole hours by the clock there. [to] is past 24 when it goes on after midnight. */
data class DayAndHours(val date: LocalDate, val from: Int, val to: Int) {
    init {
        require(from in 0..23 && to > from && to <= LATEST_HOUR) { "not a stretch of one day" }
    }

    /** What to ask the server for. It takes 1 to 24 real hours, and a day on which the clocks change can have 25. */
    fun window(times: LocalTimes): Window {
        val start = times.at(date, from)
        return Window(start, times.at(date, to).coerceIn(start + 1.hours, start + 24.hours))
    }

    /**
     * After one end has been moved to a new hour. The other end follows when they would meet, or when the server would
     * find the stretch too long.
     */
    fun startingAt(hour: Int): DayAndHours = hour.coerceIn(0, 23).let { copy(from = it, to = to.coerceIn(it + 1, minOf(it + 24, LATEST_HOUR))) }
    fun endingAt(hour: Int): DayAndHours = hour.coerceIn(1, LATEST_HOUR).let { copy(from = from.coerceIn(maxOf(it - 24, 0), minOf(it - 1, 23)), to = it) }

    companion object {
        /** 6 in the morning after: late enough for any party. */
        const val LATEST_HOUR = 30

        fun of(window: Window, times: LocalTimes): DayAndHours {
            val date = times.date(window.from)
            val from = times.hour(window.from)
            val to = times.hour(window.to) + 24 * date.daysUntil(times.date(window.to))
            return DayAndHours(date, from, to.coerceIn(from + 1, LATEST_HOUR))
        }
    }
}

/** What to offer for a day of their own before they have picked one. */
fun nextSaturday(now: Instant, times: LocalTimes): LocalDate {
    val tomorrow = times.date(now).plus(1, DateTimeUnit.DAY)
    return tomorrow.plus((DayOfWeek.SATURDAY.isoDayNumber - tomorrow.dayOfWeek.isoDayNumber).mod(7), DateTimeUnit.DAY)
}

/** The light at every hour of a dry day up to [DayAndHours.LATEST_HOUR], so that hours can be picked by eye. */
fun daylight(date: LocalDate, cell: CellPoint, times: LocalTimes, dark: Boolean): List<Rgb> =
    List(DayAndHours.LATEST_HOUR + 1) { hour ->
        stepLook(SkyStep.Dry, sunPosition(cell.lat, cell.lon, times.at(date, hour)).altitude, dark).low
    }

/** The server watches what is still to come and starts within a year. */
fun Window.canBeWatched(now: Instant): Boolean = from > now && from - now <= FURTHEST

val FURTHEST = 365.days
