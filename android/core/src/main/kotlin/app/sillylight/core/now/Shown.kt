package app.sillylight.core.now

import app.sillylight.core.api.Answer
import app.sillylight.core.api.Answers
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Mood
import app.sillylight.core.api.Warnings
import app.sillylight.core.api.Window
import app.sillylight.core.load.Screen
import app.sillylight.core.time.LocalTimes
import kotlin.time.Instant

/** The replies come one by one, so one of them can know about a hazard while the others still joke. */
fun mostSerious(moods: List<Mood>): Mood = when {
    Mood.Hazard in moods -> Mood.Hazard
    moods.any { it != Mood.Witty } -> Mood.Plain
    else -> Mood.Witty
}

/**
 * Whether the way to the official warnings goes above everything else. That is for the server to say. Without a forecast
 * nobody can rule anything out, so then the [mood] of its other replies decides.
 */
fun Screen<Forecast>.officialFirst(mood: Mood): Boolean = when (this) {
    is Screen.Shown -> value.officialFirst
    is Screen.Failed -> mood == Mood.Hazard
    Screen.Loading -> false
}

/** Whether the sentences may still be shown. The hours outlive them. */
val Screen.Shown<Forecast>.stillSaid: Boolean get() = now <= value.validUntil

/** Titles that may still be shown. An old copy knows when the last of them ended. */
fun Warnings.inForce(now: Instant): List<String> = if (activeUntil?.let { it <= now } == true) emptyList() else active

/**
 * The answers worth showing. One without a line and with nothing missing was held back because of a hazard, and one
 * about a time that has passed is no longer advice.
 */
fun Screen.Shown<Answers>.worthShowing(): List<Answer> =
    if (!LocalTimes(value.timeZone).stillToday(at, now)) emptyList()
    else value.answers.filter { it.line != null && !it.window.isOver(now) }

private fun Window?.isOver(now: Instant) = this?.isOver(now) == true

/** 5 is the lowest that the server says, so it can mean next to nothing. */
fun isNews(percent: Int?): Boolean = percent != null && percent > 5

/** To which of eight points of the compass, clockwise from north, a direction is nearest. */
fun compassPoint(degrees: Double): Int = Math.floorMod(Math.round(degrees / 45.0).toInt(), 8)
