package app.sillylight.core.patch

import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.tan

/** From the sun's middle to its edge, in degrees. */
const val SUN_HALF_WIDTH = 0.267

/**
 * Which cells of [tops] the sun reaches.
 *
 * Shade is a ceiling that starts at the top of whatever throws it and comes down as it gets further away, as steeply as
 * the sun is high. Lines that run away from the sun carry that ceiling across the grid, so every cell is looked at once
 * however long the shadows are. The lines lie between the cells, so heights are read, and light is written, as a share
 * of the two cells beside them.
 *
 * Gaps throw no shade, as on the server. Not for use by two threads at once.
 */
class Shadows(private val tops: Grid) {
    private val width = tops.width
    private val height = tops.height
    private val blocks = tops.metres.filledWith(-FAR)

    /**
     * Fills [lit] with the share of the sun, 0 to 1, that reaches [eyes], which are heights on the same grid.
     *
     * @param bearing of the sun in degrees clockwise from the top of the grid, which is not quite true north
     */
    fun sweep(eyes: FloatArray, bearing: Double, altitude: Double, lit: FloatArray) {
        // The part of the sun that is over a level horizon.
        val risen = ((altitude + SUN_HALF_WIDTH) / (2 * SUN_HALF_WIDTH)).coerceIn(0.0, 1.0).toFloat()
        lit.fill(0f)
        if (risen == 0f) return

        val right = sin(Math.toRadians(bearing))
        val down = -cos(Math.toRadians(bearing))
        // `along` is whichever way the sun is closer to. Step 0 is the edge nearest to it.
        val byColumn = abs(right) >= abs(down)
        val sunIsAtTheEnd = if (byColumn) right > 0 else down > 0
        val steps = if (byColumn) width else height
        val lanes = if (byColumn) height else width
        val along = (if (byColumn) 1 else width) * (if (sunIsAtTheEnd) -1 else 1)
        val across = if (byColumn) width else 1
        val start = if (sunIsAtTheEnd) -along * (steps - 1) else 0
        val drift = if (byColumn) -down / abs(right) else -right / abs(down)

        val stepM = (tops.cellM * hypot(1.0, drift)).toFloat()
        val slope = tan(Math.toRadians(max(altitude, LOWEST)))
        val fall = (stepM * slope).toFloat()
        // A small change in slope, as a share of the width of the sun.
        val softness = (cos(Math.toRadians(altitude)).let { it * it } / Math.toRadians(2 * SUN_HALF_WIDTH)).toFloat()

        val furthest = drift * (steps - 1)
        val firstLine = floor(min(0.0, -furthest)).toInt() - 1
        val lastLine = ceil(max(lanes - 1.0, lanes - 1 - furthest)).toInt()
        for (line in firstLine..lastLine) {
            var ceiling = -FAR
            var distance = 0f
            var at = start
            for (step in 0 until steps) {
                val lane = line + drift * step
                val below = floor(lane).toInt()
                val toNext = (lane - below).toFloat()
                if (below >= -1 && below < lanes) {
                    val here = at + max(below, 0) * across
                    val next = at + min(below + 1, lanes - 1) * across
                    ceiling -= fall
                    distance += stepM
                    val eye = eyes[here] * (1 - toNext) + eyes[next] * toNext
                    val hidden = 0.5f + (ceiling - eye) / distance * softness
                    val light = risen * (1 - hidden.coerceIn(0f, 1f))
                    if (below >= 0) lit[here] += light * (1 - toNext)
                    if (below + 1 < lanes) lit[next] += light * toNext
                    val top = blocks[here] * (1 - toNext) + blocks[next] * toNext
                    if (top > ceiling) {
                        ceiling = top
                        distance = 0f
                    }
                }
                at += along
            }
        }
    }

    private companion object {
        /** Far below everything, so that it never throws shade. Not infinite, which would turn into NaN. */
        const val FAR = 1e6f

        /** A level sun would throw shade for ever. */
        const val LOWEST = 0.05
    }
}

/** The same heights with something else in the gaps. */
internal fun FloatArray.filledWith(gap: Float) = FloatArray(size) { if (this[it].isNaN()) gap else this[it] }
