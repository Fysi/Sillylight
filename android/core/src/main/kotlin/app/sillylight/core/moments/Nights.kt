package app.sillylight.core.moments

import app.sillylight.core.time.LocalTimes
import kotlin.time.Duration.Companion.days
import kotlin.time.Instant
import kotlinx.datetime.daysUntil

/** The nights between now and the day of [until], each as the phase its moon has at the end of that day. */
fun moonsUntil(until: Instant, now: Instant, times: LocalTimes): List<Double> {
    val nights = times.date(now).daysUntil(times.date(until)).coerceAtLeast(0)
    val first = times.endOfDay(now)
    return List(nights) { moonPhase(first + it.days) }
}

/**
 * 0 is new, 0.5 is full and it grows towards the next new moon. From the average length of a month, so it can be half a
 * day out, which nobody can see in a picture this small.
 */
fun moonPhase(at: Instant): Double = ((at - NEW_MOON) / MONTH).mod(1.0)

/** Jean Meeus, Astronomical Algorithms, chapter 49: the first mean new moon of 2000, and the mean time between two. */
private val NEW_MOON = Instant.parse("2000-01-06T14:20:00Z")
private val MONTH = 29.530588861.days
