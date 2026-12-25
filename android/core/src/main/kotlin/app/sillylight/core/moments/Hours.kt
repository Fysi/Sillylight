package app.sillylight.core.moments

import app.sillylight.core.api.Window
import app.sillylight.core.time.LocalTimes
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import kotlinx.datetime.daysUntil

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

/** The server watches what is still to come and starts within a year. */
fun Window.canBeWatched(now: Instant): Boolean = from > now && from - now <= FURTHEST

val FURTHEST = 365.days
