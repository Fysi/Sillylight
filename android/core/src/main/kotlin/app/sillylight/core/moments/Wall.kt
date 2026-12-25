package app.sillylight.core.moments

import app.sillylight.core.api.SkyStep
import app.sillylight.core.api.Versions
import app.sillylight.core.api.Window
import kotlin.math.ceil
import kotlin.time.Duration.Companion.hours

/** One version of the day: what the weather does in each step. */
typealias SmallSky = List<SkyStep>

/** What a version is remembered for. One with a hole in it can only be called dry if somebody knows about the hole. */
val SmallSky.worst: SkyStep
    get() {
        val worstKnown = filter { it != SkyStep.Unknown }.maxOrNull()
        return if (worstKnown == null || worstKnown == SkyStep.Dry && SkyStep.Unknown in this) SkyStep.Unknown else worstKnown
    }

/** How many steps every sky has. Null when there is nothing to hang: no skies, or rows that do not match. */
val Versions.steps: Int? get() = skies.map { it.size }.distinct().singleOrNull()?.takeIf { it > 0 }

/**
 * How much of a sentence about these versions is the count it opens with, like "13 of 18" or "None of the 18", so that
 * it can be set larger. 0 when it opens with something else.
 */
fun Versions.countAtTheStart(sentence: String): Int {
    val end = Regex("""\b$of\b""").find(sentence)?.range?.endInclusive ?: return 0
    return if (end < LONGEST_COUNT) end + 1 else 0
}

/** How many versions there are of each kind, glorious first and those we know too little about last. */
fun Versions.tally(): List<Pair<SkyStep, Int>> = skies.groupingBy { it.worst }.eachCount().toList().sortedBy { it.first }

/** A stretch of the day with the same weather. */
data class Spell(val window: Window, val step: SkyStep)

/** The hours of one version, with neighbours that are the same put together. */
fun Versions.spells(sky: Int): List<Spell> {
    val spells = mutableListOf<Spell>()
    skies[sky].forEachIndexed { n, step ->
        val from = covers.from + (n * stepH).hours
        // Taken off to be put back longer.
        val same = spells.lastOrNull()?.takeIf { it.step == step }?.also { spells.removeAt(spells.lastIndex) }
        spells += Spell(Window(same?.window?.from ?: from, from + stepH.hours), step)
    }
    return spells
}

/**
 * Where each sky of a new wall was hanging on the old one. Null for one that has only just arrived.
 *
 * The server sends the skies in order and not by name, so this is about movement and not about truth. A sky that is
 * still on the wall keeps its look and slides to its new place. The others change into what is new, grimmest first.
 */
fun placesBefore(old: List<SmallSky>, new: List<SmallSky>): List<Int?> {
    val before = arrayOfNulls<Int>(new.size)
    // From the glorious end, because that is where the most skies are alike and none of them has to move.
    val hanging = old.indices.groupByTo(mutableMapOf()) { old[it] }
    for (place in new.indices.reversed()) before[place] = hanging[new[place]]?.removeLastOrNull()
    val changing = hanging.values.flatten().sorted().iterator()
    for (place in new.indices) if (before[place] == null && changing.hasNext()) before[place] = changing.next()
    return before.toList()
}

/** How the skies hang. Sizes are in the unit of the width that was asked for. */
data class WallGrid(val columns: Int, val rows: Int, val skyWidth: Float, val skyHeight: Float, val gap: Float) {
    val height: Float get() = rows * (skyHeight + gap) - gap

    fun left(place: Int): Float = place % columns * (skyWidth + gap)
    fun top(place: Int): Float = place / columns * (skyHeight + gap)

    /** The place nearest to a finger, because a small sky is smaller than a finger. */
    fun nearest(x: Float, y: Float, count: Int): Int {
        val column = (x / (skyWidth + gap)).toInt().coerceIn(0, columns - 1)
        val row = (y / (skyHeight + gap)).toInt().coerceIn(0, rows - 1)
        return (row * columns + column).coerceAtMost(count - 1)
    }
}

/**
 * The largest skies that fit in [width] by [tallest]. All sizes are in dp.
 *
 * A sky with many steps needs room for every one of them, so it is wide. If they do not all fit at the smallest size
 * that can still be read, the wall grows taller instead.
 */
fun wallGrid(count: Int, steps: Int, width: Float, tallest: Float): WallGrid {
    val gap = if (count > 60) 3f else 6f
    val narrowest = maxOf(NARROWEST, steps * NARROWEST_STEP)
    val shape = 0.95f + (steps - 1) * 0.05f // Width over height.
    fun grid(columns: Int): WallGrid {
        val skyWidth = (width - gap * (columns - 1)) / columns
        return WallGrid(columns, ceil(count / columns.toFloat()).toInt(), skyWidth, skyWidth / shape, gap)
    }
    val most = ((width + gap) / (narrowest + gap)).toInt().coerceIn(1, count.coerceAtLeast(1))
    val first = (1..most).firstOrNull { grid(it).height <= tallest } ?: most
    // A last row that is full, or nearly, looks meant, so see if one of the next two gives that.
    return grid((first..minOf(first + 2, most)).maxBy { columns -> (count - 1).mod(columns) / (columns - 1f).coerceAtLeast(1f) })
}

/** "None of the 133" */
private const val LONGEST_COUNT = 15

private const val NARROWEST = 22f
private const val NARROWEST_STEP = 4.5f
