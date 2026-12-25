package app.sillylight.core.patch

import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.sqrt

enum class Cover {
    Ground,

    /** Smooth on top, so probably a roof. */
    Roof,

    /** Rough or small: a tree, a hedge, a van. */
    Tree,

    /** The scan has a hole here. */
    Unknown,
}

/**
 * What stands on each cell, guessed from the scan alone. It is there to make the picture readable and is wrong about
 * some things: a large flat hedge is a roof to it, and a very small shed is a tree.
 *
 * A scan of a roof is flat within a few centimetres however steep the roof is, and a scan of a tree is not. So this
 * lays a small plane through the heights around every cell and looks at how far they are from it.
 */
class Covers(scan: Scan) {
    private val surface = scan.surface
    private val ground = scan.ground
    private val width = surface.width
    private val height = surface.height
    private val tall = BooleanArray(width * height) { surface.metres[it] - ground.metres[it] > OVERHEAD_M }
    private val roof = roofs()

    operator fun get(col: Int, row: Int): Cover = (row * width + col).let { at ->
        when {
            surface.metres[at].isNaN() -> Cover.Unknown
            roof[at] -> Cover.Roof
            tall[at] -> Cover.Tree
            else -> Cover.Ground
        }
    }

    fun at(spot: Spot): Cover {
        val col = floor(spot.rightM / surface.cellM).toInt()
        val row = floor(spot.downM / surface.cellM).toInt()
        return if (col in 0 until width && row in 0 until height) this[col, row] else Cover.Unknown
    }

    private fun roofs(): BooleanArray {
        val gutter = floor(GUTTER_M / surface.cellM).toInt()
        val grown = BooleanArray(width * height)
        for (kind in listOf(HOUSE, SHED)) {
            val reach = floor(kind.planeM / 2 / surface.cellM).toInt().coerceAtLeast(1)
            val middles = BooleanArray(width * height)
            for (row in reach until height - reach) for (col in reach until width - reach) {
                middles[row * width + col] = liesFlat(col, row, reach, kind.withinM)
            }
            dropSmall(middles, kind.leastM2)
            // The plane does not fit over a gutter or a chimney, so what is tall right beside a roof, or between two
            // parts of one, belongs to it: grow by more than that, and then shrink back.
            val parts = grow(middles, reach + floor(EAVES_M / surface.cellM).toInt() + gutter)
            for (at in grown.indices) grown[at] = grown[at] || parts[at]
        }
        val outside = grow(BooleanArray(grown.size) { !grown[it] }, gutter)
        return BooleanArray(grown.size) { tall[it] && !outside[it] }
    }

    private fun grow(marks: BooleanArray, reach: Int): BooleanArray {
        val grown = BooleanArray(marks.size)
        for (row in 0 until height) for (col in 0 until width) {
            if (marks[row * width + col]) around(col, row, reach) { grown[it] = true }
        }
        return grown
    }

    /** Whether everything within [reach] cells is tall and close to one plane that is no steeper than a roof. */
    private fun liesFlat(col: Int, row: Int, reach: Int, withinM: Double): Boolean {
        var (count, squares) = 0 to 0
        var (sum, right, down) = Triple(0.0, 0.0, 0.0)
        for (dy in -reach..reach) for (dx in -reach..reach) {
            val at = (row + dy) * width + col + dx
            if (!tall[at]) return false
            val z = surface.metres[at].toDouble()
            count++
            squares += dx * dx
            sum += z
            right += z * dx
            down += z * dy
        }
        val middle = sum / count
        right /= squares
        down /= squares
        if (hypot(right, down) / surface.cellM > STEEPEST_ROOF) return false
        var off = 0.0
        for (dy in -reach..reach) for (dx in -reach..reach) {
            val miss = surface.metres[(row + dy) * width + col + dx] - (middle + right * dx + down * dy)
            off += miss * miss
        }
        return sqrt(off / count) < withinM
    }

    /** The top of a big tree can be smooth for a few metres. */
    private fun dropSmall(smooth: BooleanArray, leastM2: Double) {
        val seen = BooleanArray(smooth.size)
        val piece = IntArray(smooth.size)
        for (first in smooth.indices) {
            if (!smooth[first] || seen[first]) continue
            var (size, next) = 1 to 0
            piece[0] = first
            seen[first] = true
            while (next < size) {
                val at = piece[next++]
                val (col, row) = at % width to at / width
                fun touch(there: Boolean, neighbour: Int) {
                    if (there && smooth[neighbour] && !seen[neighbour]) {
                        seen[neighbour] = true
                        piece[size++] = neighbour
                    }
                }
                touch(col > 0, at - 1)
                touch(col < width - 1, at + 1)
                touch(row > 0, at - width)
                touch(row < height - 1, at + width)
            }
            if (size * surface.cellM * surface.cellM < leastM2) for (i in 0 until size) smooth[piece[i]] = false
        }
    }

    private inline fun around(col: Int, row: Int, reach: Int, visit: (Int) -> Unit) {
        for (y in maxOf(row - reach, 0)..minOf(row + reach, height - 1)) {
            for (x in maxOf(col - reach, 0)..minOf(col + reach, width - 1)) visit(y * width + x)
        }
    }

    companion object {
        /** The server also calls something overhead from this height. */
        const val OVERHEAD_M = 2.0f

        /**
         * @property planeM side of the plane
         * @property withinM how close to it everything has to be on average
         * @property leastM2 how much room the middles of such planes take together, which is less than the roof does
         */
        private class Kind(val planeM: Double, val withinM: Double, val leastM2: Double)

        // Chosen by looking at two places: Princes Street Gardens in Edinburgh, where every one of these would be a
        // tree, and the Royal Observatory in Greenwich, whose roofs are known. The largest smooth part of a tree in
        // Edinburgh has a third of the room that these ask for.
        private val HOUSE = Kind(planeM = 3.0, withinM = 0.2, leastM2 = 8.0)
        private val SHED = Kind(planeM = 2.0, withinM = 0.08, leastM2 = 1.0)
        private const val EAVES_M = 1.0
        private const val GUTTER_M = 2.0

        /** Metres up for each metre along: about 55 degrees. */
        private const val STEEPEST_ROOF = 1.4
    }
}
