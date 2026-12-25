package app.sillylight.core.patch

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.GardenDay
import app.sillylight.core.api.GardenHour
import app.sillylight.core.api.Window
import app.sillylight.core.sky.SunPosition
import app.sillylight.core.sky.sunPosition
import app.sillylight.core.time.LocalTimes
import kotlin.math.cos
import kotlin.math.tan
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import kotlinx.datetime.DateTimeUnit
import kotlinx.datetime.LocalDate
import kotlinx.datetime.TimeZone
import kotlinx.datetime.atStartOfDayIn
import kotlinx.datetime.plus

/**
 * Where the sun seems to be: the air bends its light upwards, by half a degree at the horizon and a tenth at 9 degrees.
 *
 * `sunPosition` alone is not enough here. On a winter day the sun can graze a roof for half an hour, and then a tenth
 * of a degree is several minutes of sun. Same formula as the server's `solar.rs` (Bennett's, as NREL uses it).
 */
fun apparentSun(cell: CellPoint, at: Instant): SunPosition {
    val sun = sunPosition(cell.lat, cell.lon, at)
    val seenFromTheGround = sun.altitude - PARALLAX * cos(Math.toRadians(sun.altitude))
    if (seenFromTheGround < BELOW_THE_HORIZON) return sun.copy(altitude = seenFromTheGround)
    val bent = tan(Math.toRadians(seenFromTheGround + 10.3 / (seenFromTheGround + 5.11)))
    return sun.copy(altitude = seenFromTheGround + AIR * 1.02 / (60 * bent))
}

/** One local day of sun over a place, from midnight to midnight. */
class SunDay(private val cell: CellPoint, val date: LocalDate, times: LocalTimes) {
    val midnight: Instant = times.startOfDay(date)
    private val length = (times.endOfDay(midnight) - midnight).inWholeMinutes.toInt()

    /** To the nearest minute and for the top edge of the sun, as in any almanac. Null where it stays up or down. */
    val rises: Instant?
    val sets: Instant?

    /** When the sun is highest. */
    val noon: Instant

    init {
        val altitudes = DoubleArray(length + 1) { sunPosition(cell.lat, cell.lon, midnight + it.minutes).altitude }
        val top = altitudes.indices.maxBy { altitudes[it] }
        noon = midnight + top.minutes
        rises = (1..top).lastOrNull { altitudes[it - 1] <= HORIZON && altitudes[it] > HORIZON }?.let { midnight + it.minutes }
        sets = (top + 1..length).firstOrNull { altitudes[it] <= HORIZON }?.let { midnight + it.minutes }
    }

    /** From just before the sun rises until just after it sets. */
    val dawn: Instant = rises?.let { it - TWILIGHT } ?: midnight
    val dusk: Instant = sets?.let { it + TWILIGHT } ?: (midnight + length.minutes)

    fun sun(at: Instant): SunPosition = apparentSun(cell, at)

    /** Starts of the server's steps, and the moment in each that it looks at. */
    internal val steps: List<Instant> = (0 until length / STEP_MIN).map { midnight + (it * STEP_MIN).minutes }
    internal fun middleOf(step: Instant) = step + STEP_MIN.minutes / 2

    companion object {
        /** The server answers in steps of five minutes, because finer would be false. */
        const val STEP_MIN = 5
        private val TWILIGHT = 15.minutes

        /** Half the sun's width and what the air bends, by convention. */
        private const val HORIZON = -0.833
    }
}

/** The next day, [today] included, on which the sun climbs highest over [cell], or lowest. */
fun nextSolstice(today: LocalDate, cell: CellPoint, highest: Boolean): LocalDate {
    fun noon(day: LocalDate): Double {
        val twelve = day.atStartOfDayIn(TimeZone.UTC) + 12.hours - (cell.lon * 4).minutes
        return sunPosition(cell.lat, cell.lon, twelve).altitude
    }
    val year = (0..365).map { today.plus(it, DateTimeUnit.DAY) }
    return if (highest) year.maxBy(::noon) else year.minBy(::noon)
}

/** Of what is left of the day, the hour with most hope of sun on the patch. Null without a cloud forecast. */
fun GardenDay.bestHour(now: Instant): GardenHour? =
    hours.filter { it.at + 1.hours > now && it.litMin >= 30 && it.clearPct != null }.maxByOrNull { it.clearPct ?: 0 }

/** Something worth feeling under the finger. */
data class Turn(val at: Instant, val kind: Kind) {
    enum class Kind { SunRises, SunReaches, SunLeaves, SunSets }
}

/**
 * What one day does to a patch under a clear sky.
 *
 * The phone works this out from the patch itself, with the server's rule and steps, so it is there for any date and
 * without a signal. `SunDayTest` compares it with the server's own `litPct`.
 */
class LitDay(val day: SunDay, private val skylines: Skylines) {
    private val shares = IntArray(day.steps.size) { skylines.litPct(day.sun(day.middleOf(day.steps[it]))) }

    /** One for every five minutes from midnight. */
    val litPct: List<Int> get() = shares.asList()

    /** Share of the patch in sun, 0 to 100, for the five minutes that [at] is in. */
    fun litPct(at: Instant): Int = shares.getOrElse(((at - day.midnight).inWholeMinutes / SunDay.STEP_MIN).toInt()) { 0 }

    /** How high the skyline is where the sun is, in degrees. */
    fun skyline(at: Instant): Double = skylines.height(day.sun(at).azimuth)

    /** Minutes with most of the patch in sun. */
    val litMinutes: Int = shares.count(::isMost) * SunDay.STEP_MIN

    /** In order. The sun reaches the patch when most of it is lit, as in the server's `windows`. */
    val turns: List<Turn> = buildList {
        day.rises?.let { add(Turn(it, Turn.Kind.SunRises)) }
        for (step in 1 until shares.size) {
            val lit = isMost(shares[step])
            if (lit != isMost(shares[step - 1])) add(Turn(day.steps[step], if (lit) Turn.Kind.SunReaches else Turn.Kind.SunLeaves))
        }
        day.sets?.let { add(Turn(it, Turn.Kind.SunSets)) }
    }.sortedBy { it.at }

    /** What a finger passes on its way from one time to another, in either direction. */
    fun passed(from: Instant, to: Instant): List<Turn> = turns.filter { it.at > minOf(from, to) && it.at <= maxOf(from, to) }

    /** Stretches when most of the patch is lit, as the server's `windows`. */
    val windows: List<Window> = buildList {
        var from: Instant? = null
        for (step in 0..shares.size) {
            val lit = step < shares.size && isMost(shares[step])
            val at = day.midnight + (step * SunDay.STEP_MIN).minutes
            if (lit && from == null) from = at
            if (!lit && from != null) {
                add(Window(from, at))
                from = null
            }
        }
    }

    companion object {
        fun isMost(litPct: Int) = litPct > 50
    }
}

private const val PARALLAX = 8.794 / 3600
private const val BELOW_THE_HORIZON = -0.8334

/** 1000 mb and 10 degrees, against the 1010 mb and 10 degrees that the formula was made for. */
private const val AIR = 1000.0 / 1010.0
