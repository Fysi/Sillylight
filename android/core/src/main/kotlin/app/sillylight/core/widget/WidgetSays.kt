package app.sillylight.core.widget

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Mood
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.load.Screen
import app.sillylight.core.load.statusIn
import app.sillylight.core.now.inForce
import app.sillylight.core.now.stillSaid
import app.sillylight.core.store.Copy
import kotlin.math.roundToInt
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Instant

/** The few things that fit on a home screen. Nobody taps it to ask again, so it has to know when it goes out of date. */
class WidgetSays(
    val cell: CellPoint,
    val timeZone: String,
    /** Quoted word for word. */
    val warning: String?,
    /** The way to the official warnings goes first in the app, and nothing here may look cheerful. */
    val isSevere: Boolean,
    val sentence: String,
    /** This hour. Null when we do not know. */
    val tempC: Int?,
    val rainPct: Int?,
    /** When the phone got it. */
    val at: Instant,
    /** From then on something here is no longer true, or no longer to be said. */
    val until: Instant,
)

/** Null when the copy is too old to put in front of somebody who did not ask, or has nothing about this hour. */
fun Copy<Forecast>.forWidget(now: Instant, plainWords: Boolean): WidgetSays? {
    val shown = Screen.Stale(value, at, now, error = null)
    val hour = value.hoursFrom(now).firstOrNull { it.at <= now }
    if (hour == null || !shown.stillSaid || shown.age >= LONGEST_SHOWN) return null
    val warnings = value.warnings
    return WidgetSays(
        cell = value.cell,
        timeZone = value.timeZone,
        warning = if (warnings.statusIn(shown) == WarningStatus.Active) warnings.inForce(now).firstOrNull() else null,
        isSevere = value.officialFirst || warnings.inForce(now).isNotEmpty(),
        sentence = if (plainWords || value.mood != Mood.Witty || shown.isOld) value.headline.plain else value.headline.text,
        tempC = hour.tempC?.p50?.roundToInt(),
        rainPct = hour.rainPct,
        at = at,
        // A sentence may still be shown at `validUntil` itself.
        until = listOfNotNull(hour.at + 1.hours, at + OLD, at + LONGEST_SHOWN, value.validUntil + 1.milliseconds, warnings.activeUntil)
            .filter { it > now }.min(),
    )
}

/** Nobody asked for what is on a home screen, and an old forecast there would pass for a new one. */
internal val LONGEST_SHOWN = 3.hours

/** As `Screen.Stale.isOld` has it. */
private val OLD = 1.hours
