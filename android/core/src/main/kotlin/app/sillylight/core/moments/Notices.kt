package app.sillylight.core.moments

import app.sillylight.core.api.Moment
import app.sillylight.core.api.Notice
import app.sillylight.core.api.Versions
import kotlin.time.Duration
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import kotlinx.datetime.DateTimeUnit
import kotlinx.datetime.LocalTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.TransitionHandler.Companion.FIND_EARLIEST_VALID_TIME
import kotlinx.datetime.atTime
import kotlinx.datetime.plus
import kotlinx.datetime.toInstant
import kotlinx.datetime.toLocalDateTime
import kotlinx.serialization.Serializable

/** What this phone knows about the moments it is watching, by the server's id, and that the server need not know. */
@Serializable
data class Following(
    val moments: Map<String, Followed> = emptyMap(),
    /** Whether they have said if they want notifications. The question comes with the first moment and never again. */
    val answeredAboutNews: Boolean = false,
)

@Serializable
data class Followed(
    /** How many of its notices have been shown. The server's list is only ever added to. */
    val shown: Int = 0,
    /** The wall as it was when they last looked, so that they can watch it change. */
    val seen: Versions? = null,
    /** They sent it away from the lock screen, and it must not come back. */
    val liveStopped: Boolean = false,
)

/** The [number]th notice of a moment, counted from 0. */
data class News(val moment: Moment, val number: Int, val notice: Notice)

/** What to show now, oldest first, and when to come back for what has to wait. */
data class ToTell(val now: List<News>, val laterAt: Instant?)

/**
 * Which notices nobody has shown yet.
 *
 * Between 10 in the evening and 7 in the morning, by the phone's own clock, they wait for the morning, unless that is
 * too late. Once a moment has begun there is nothing left to say about it.
 */
fun toTell(moments: List<Moment>, following: Following, now: Instant, phoneZone: TimeZone): ToTell {
    val morning = endOfNight(now, phoneZone)
    val news = moments.filter { it.window.from > now }.flatMap { moment ->
        val shown = following.moments[moment.id]?.shown ?: 0
        moment.notices.mapIndexed { number, notice -> News(moment, number, notice) }.drop(shown)
    }
    val (canWait, cannot) = news.partition { morning != null && it.moment.window.from > morning }
    return ToTell(cannot.sortedBy { it.notice.at }, morning.takeIf { canWait.isNotEmpty() })
}

/** 7 in the morning if it is night now, and null by day. */
private fun endOfNight(now: Instant, zone: TimeZone): Instant? {
    val local = now.toLocalDateTime(zone)
    return when {
        local.time < WAKING -> local.date
        local.time >= BEDTIME -> local.date.plus(1, DateTimeUnit.DAY)
        else -> return null
    }.atTime(WAKING).toInstant(zone, FIND_EARLIEST_VALID_TIME)
}

/**
 * When the phone should ask the server again, or null when nothing is left to wait for. Once a moment has begun the
 * server has no more news about it.
 */
fun nextLook(moments: List<Moment>, now: Instant): Instant? =
    moments.filter { it.window.from > now }.minOfOrNull { it.nextLookAt }?.coerceAtLeast(now + SHORTEST_WAIT)

/**
 * Whether an open screen should ask again already, instead of when its copy gets old. The server names the time of its
 * next look, but the job that takes it can be a few minutes late.
 */
fun shouldAskAgain(moments: List<Moment>, askedAt: Instant, now: Instant): Boolean = moments.any {
    val late = now - it.nextLookAt
    it.window.from > now && late >= Duration.ZERO &&
        (askedAt < it.nextLookAt || late < LATEST_JOB && now - askedAt >= BETWEEN_TRIES)
}

private val LATEST_JOB = 10.minutes
private val BETWEEN_TRIES = 2.minutes

/** Android runs work like this no more often, and the server has nothing new sooner. */
val SHORTEST_WAIT = 15.minutes

/** The server shows a moment for this long after it has passed. */
val KEPT_AFTER = 7.days

private val WAKING = LocalTime(7, 0)
private val BEDTIME = LocalTime(22, 0)
