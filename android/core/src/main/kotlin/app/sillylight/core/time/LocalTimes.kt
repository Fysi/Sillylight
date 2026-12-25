package app.sillylight.core.time

import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import kotlinx.datetime.DateTimeUnit
import kotlinx.datetime.DayOfWeek
import kotlinx.datetime.LocalDate
import kotlinx.datetime.TimeZone
import kotlinx.datetime.TimeZoneContext
import kotlinx.datetime.TransitionHandler.Companion.FIND_EARLIEST_VALID_TIME
import kotlinx.datetime.atStartOfDayIn
import kotlinx.datetime.atTime
import kotlinx.datetime.daysUntil
import kotlinx.datetime.plus
import kotlinx.datetime.toInstant
import kotlinx.datetime.toJavaZoneId
import kotlinx.datetime.toLocalDateTime

/** Clock times and days at the place being looked at, which need not be where the phone is. */
class LocalTimes(zoneName: String) {
    /** Null for a zone newer than this phone's list. The times then say that they are in UTC. */
    private val known: TimeZone? = TimeZoneContext.System.getOrNull(zoneName)
    private val zone = known ?: TimeZone.UTC

    fun date(at: Instant): LocalDate = at.toLocalDateTime(zone).date

    /** The hour on the clock, 0 to 23. */
    fun hour(at: Instant): Int = at.toLocalDateTime(zone).hour

    /** When the clock on [date] says [hour]. Hours past 24 are the morning after. */
    fun at(date: LocalDate, hour: Int): Instant =
        date.plus(hour / 24, DateTimeUnit.DAY).atTime(hour % 24, 0).toInstant(zone, FIND_EARLIEST_VALID_TIME)

    /** Like 3pm, 3:30pm or 15:30. */
    fun clock(at: Instant, hours24: Boolean): String {
        val local = at.toLocalDateTime(zone)
        val minutes = "%02d".format(Locale.ROOT, local.minute)
        val time = when {
            hours24 -> "%02d:%s".format(Locale.ROOT, local.hour, minutes)
            else -> "${(local.hour + 11) % 12 + 1}${if (local.minute == 0) "" else ":$minutes"}${if (local.hour < 12) "am" else "pm"}"
        }
        return time + when {
            known == null -> " UTC"
            // The hour that happens twice when the clocks go back: 1am BST, then 1am GMT.
            listOf(at - 1.hours, at + 1.hours).any { it.toLocalDateTime(zone) == local } ->
                " " + ZONE_LETTERS.format(java.time.Instant.ofEpochSecond(at.epochSeconds).atZone(zone.toJavaZoneId()))
            else -> ""
        }
    }

    fun day(at: Instant, now: Instant): DayLabel = day(date(at), now)

    fun day(date: LocalDate, now: Instant): DayLabel = when (val ahead = date(now).daysUntil(date)) {
        -1 -> DayLabel.Yesterday
        0 -> DayLabel.Today
        1 -> DayLabel.Tomorrow
        in 2..6 -> DayLabel.Weekday(date.dayOfWeek)
        else -> DayLabel.OnDate(date)
    }

    /** Local midnight at the start of a day. */
    fun startOfDay(date: LocalDate): Instant = date.atStartOfDayIn(zone)

    /** Local midnight at the end of the day that [at] is in, 23 to 25 hours after the one before. */
    fun endOfDay(at: Instant): Instant = date(at).plus(1, DateTimeUnit.DAY).atStartOfDayIn(zone)

    /** Sentences that say "today" stop being true at midnight, unless their reply gives a time of its own. */
    fun stillToday(saidAt: Instant, now: Instant): Boolean = date(saidAt) == date(now)

    private companion object {
        val ZONE_LETTERS: DateTimeFormatter = DateTimeFormatter.ofPattern("zzz", Locale.UK)
    }
}

/** What to call a day. The words are in the app's strings. */
sealed interface DayLabel {
    data object Yesterday : DayLabel
    data object Today : DayLabel
    data object Tomorrow : DayLabel

    /** Within the next week, so the name is enough. */
    data class Weekday(val day: DayOfWeek) : DayLabel
    data class OnDate(val date: LocalDate) : DayLabel
}
