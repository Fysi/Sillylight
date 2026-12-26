package app.sillylight.core.moments

import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Mood
import app.sillylight.core.api.Window
import app.sillylight.core.load.Screen
import app.sillylight.core.now.stillSaid
import app.sillylight.core.sky.Rgb
import app.sillylight.core.store.Copy
import app.sillylight.core.widget.LONGEST_SHOWN
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant

/**
 * The moment that has the lock screen to itself, from an hour before it begins until it ends.
 *
 * Of several it is the one that began last, and one that is still to come waits for those that have begun. Once they
 * have sent it away, no other takes its place until it is over: nobody swipes one away to be shown the next.
 */
fun liveMoment(moments: List<Moment>, following: Following, now: Instant): Moment? {
    val (begun, soon) = moments.filter { now >= it.window.from - LIVE_BEFORE && !it.window.isOver(now) }.partition { it.window.from <= now }
    val order = compareBy<Moment>({ it.window.from }, { it.id })
    val one = begun.maxWithOrNull(order) ?: soon.minWithOrNull(order)
    return one?.takeUnless { following.moments[it.id]?.liveStopped == true }
}

/** When there will next be such a moment, or null if there will be none. */
fun nextLive(moments: List<Moment>, following: Following, now: Instant): Instant? =
    moments.flatMap { listOf(it.window.from - LIVE_BEFORE, it.window.from, it.window.to) }.filter { it > now }.sorted()
        .firstOrNull { liveMoment(moments, following, it) != null }

/** What stands on the lock screen. It may stand there for hours without a new look, so everything on it has to stay true. */
data class LiveSays(
    val sentence: String,
    /** When the oldest part of the forecast was made. */
    val madeAt: Instant,
    /** The way to the official warnings, when that has to come first. */
    val officialUrl: String?,
    /** The hours of the moment, or empty when there is a hazard or a gap in what we know. */
    val bar: List<Stretch>,
    /** From then on it must not be shown. */
    val until: Instant,
)

/** Neighbouring hours that look the same. [rain] goes from 0, unlikely, to 3, likely. It is null for hours that have passed. */
data class Stretch(val hours: Int, val rain: Int?)

/** Null when the copy is too old to put in front of somebody who did not ask. */
fun Copy<Forecast>.forLive(window: Window, now: Instant, plainWords: Boolean): LiveSays? {
    val shown = Screen.Stale(value, at, now, error = null)
    if (!shown.stillSaid || shown.age >= LONGEST_SHOWN || window.isOver(now)) return null
    val official = value.officialFirst || value.mood == Mood.Hazard
    return LiveSays(
        sentence = value.headline.shown(plainWords || official || value.mood != Mood.Witty || shown.isOld),
        madeAt = value.oldestAt,
        officialUrl = value.warnings.url.takeIf { official },
        bar = if (official) emptyList() else value.bar(window, now),
        // A sentence may still be shown at `validUntil` itself.
        until = minOf(window.to, at + LONGEST_SHOWN, value.validUntil + 1.milliseconds),
    )
}

private fun Forecast.bar(window: Window, now: Instant): List<Stretch> {
    val chances = hours.associate { it.at to it.rainPct }
    val all = List((window.to - window.from).inWholeHours.toInt()) { window.from + it.hours }
    val ahead = all.filter { it + 1.hours > now }.map { chances[it] ?: return emptyList() }
    val steps = List(all.size - ahead.size) { null } + ahead.map { (it / 25).coerceAtMost(3) }
    // If it changes too often for Android, two or more hours share the higher of their chances.
    return generateSequence(1) { it + 1 }.map { steps.inStretches(it) }.first { it.size <= MOST_STRETCHES }
}

private fun List<Int?>.inStretches(together: Int): List<Stretch> = buildList {
    val passed = this@inStretches.count { it == null }
    if (passed > 0) add(Stretch(passed, null))
    for (some in this@inStretches.drop(passed).chunked(together)) {
        val rain = some.maxOf { it!! }
        val before = lastOrNull()?.takeIf { it.rain == rain }?.also { removeLast() }
        add(Stretch(some.size + (before?.hours ?: 0), rain))
    }
}

/**
 * The darker, the likelier rain, so that it can be read without seeing colours. Android draws the bar on its own
 * light or [dark] ground, and changes any colour that has less than three times its contrast.
 */
fun liveColour(rain: Int?, dark: Boolean): Rgb = when {
    rain == null -> if (dark) PASSED_DARK else PASSED
    dark -> DRY_DARK.mix(WET_DARK, rain / 3.0)
    else -> DRY.mix(WET, rain / 3.0)
}

/** Google's rules for these allow something that is about to begin, and no earlier. */
val LIVE_BEFORE = 1.hours

/** Our forecasts change about once an hour, and nobody knows when in it. */
val LIVE_LOOK = 30.minutes

/** With more, Android draws the whole bar in one colour. */
const val MOST_STRETCHES = 10

private val DRY = Rgb.srgb(0x4F8DC4)
private val WET = Rgb.srgb(0x0E2A47)
private val PASSED = Rgb.srgb(0x8A8F95)
private val DRY_DARK = Rgb.srgb(0xDCEBFA)
private val WET_DARK = Rgb.srgb(0x5A7898)
private val PASSED_DARK = Rgb.srgb(0x7B8086)
