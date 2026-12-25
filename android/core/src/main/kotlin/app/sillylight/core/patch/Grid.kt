package app.sillylight.core.patch

import kotlin.math.floor
import kotlin.math.roundToInt

/** Heights in metres seen from above, row by row from the north-west corner. NaN is a gap in the scan. */
class Grid(val width: Int, val height: Int, val cellM: Double, val metres: FloatArray) {
    init {
        require(metres.size == width * height) { "not a full grid" }
    }

    val widthM get() = width * cellM
    val heightM get() = height * cellM

    operator fun get(col: Int, row: Int): Float = metres[row * width + col]

    /** The height of the cell that [spot] is in. NaN for a gap and for anywhere outside. */
    fun at(spot: Spot): Float {
        val col = floor(spot.rightM / cellM).toInt()
        val row = floor(spot.downM / cellM).toInt()
        return if (col in 0 until width && row in 0 until height) this[col, row] else Float.NaN
    }

    /**
     * The same heights in cells [by] times smaller, on straight lines between the old ones, so that edges look like
     * edges and not like stairs. A gap stays exactly as large as it was.
     */
    fun finer(by: Int): Grid {
        val across = Between(width, by)
        val down = Between(height, by)
        val fine = FloatArray(width * by * height * by)
        for (row in 0 until height * by) {
            val north = down.first[row] * width
            val south = down.second[row] * width
            val t = down.share[row]
            for (col in 0 until width * by) {
                val nearest = metres[(row / by) * width + col / by]
                if (nearest.isNaN()) {
                    fine[row * width * by + col] = Float.NaN
                    continue
                }
                fun known(at: Int) = metres[at].let { if (it.isNaN()) nearest else it }
                val s = across.share[col]
                val top = known(north + across.first[col]) * (1 - s) + known(north + across.second[col]) * s
                val bottom = known(south + across.first[col]) * (1 - s) + known(south + across.second[col]) * s
                fine[row * width * by + col] = top * (1 - t) + bottom * t
            }
        }
        return Grid(width * by, height * by, cellM / by, fine)
    }

    /** Each cell averaged with its neighbours up to [reachM] away in both directions. Gaps stay out of it and stay gaps. */
    fun blurred(reachM: Double): Grid {
        val reach = (reachM / cellM).roundToInt()
        if (reach == 0) return this
        val across = FloatArray(metres.size)
        val both = FloatArray(metres.size)
        for (row in 0 until height) average(metres, across, row * width, 1, width, reach)
        for (col in 0 until width) average(across, both, col, width, height, reach)
        return Grid(width, height, cellM, both)
    }

    private fun average(from: FloatArray, to: FloatArray, first: Int, step: Int, count: Int, reach: Int) {
        var sum = 0.0
        var known = 0
        fun add(at: Int, sign: Int) {
            if (at in 0 until count && !from[first + at * step].isNaN()) {
                sum += sign * from[first + at * step]
                known += sign
            }
        }
        for (at in 0 until reach) add(at, 1)
        for (at in 0 until count) {
            add(at + reach, 1)
            add(at - reach - 1, -1)
            to[first + at * step] = if (from[first + at * step].isNaN()) Float.NaN else (sum / known).toFloat()
        }
    }

    /** For each small cell, the two old ones whose middles it lies between and how far it is towards the second. */
    private class Between(cells: Int, by: Int) {
        private val places = FloatArray(cells * by) { ((it + 0.5f) / by - 0.5f).coerceIn(0f, cells - 1f) }
        val first = IntArray(cells * by) { places[it].toInt() }
        val second = IntArray(cells * by) { minOf(first[it] + 1, cells - 1) }
        val share = FloatArray(cells * by) { places[it] - first[it] }
    }
}

/** A place on a scan: metres to the right of its left edge and down from its top edge. */
data class Spot(val rightM: Double, val downM: Double) {
    fun moved(eastM: Double, northM: Double) = Spot(rightM + eastM, downM - northM)
}
