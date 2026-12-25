package app.sillylight.core.patch

import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * A scan made ready to be drawn: smaller cells, and everything about them that stays the same while the sun moves.
 * Making one takes a few dozen shadow sweeps, so it belongs on a background thread.
 */
class Terrain(scan: Scan) {
    private val by = (scan.surface.cellM / DRAWN_CELL_M).roundToInt().coerceIn(1, 4)

    /**
     * The scan of a lawn is noise of a few centimetres, which a low sun would turn into a ploughed field. Blurred twice,
     * because once leaves ribs where the cells of the scan were.
     */
    val ground: Grid = scan.ground.finer(by).blurred(GROUND_BLUR_M).blurred(GROUND_BLUR_M)

    /** What throws the shade: everything the scan has, without specks. */
    private val tops: Grid = scan.surface.finer(by).let { scanned ->
        val above = Grid(
            scanned.width, scanned.height, scanned.cellM,
            FloatArray(scanned.metres.size) { max(scanned.metres[it] - ground.metres[it], 0f).let { up -> if (scanned.metres[it].isNaN()) Float.NaN else up } },
        )
        val around = above.blurred(SPECK_M)
        Grid(
            scanned.width, scanned.height, scanned.cellM,
            FloatArray(scanned.metres.size) {
                val keep = max(smooth((around.metres[it] - LAWN_M) / (SHRUB_M - LAWN_M)), smooth((above.metres[it] - SHRUB_M) / (WALL_M - SHRUB_M)))
                ground.metres[it] + above.metres[it] * keep
            },
        )
    }

    /** Share of each cell's colour that is a roof's, and that is a tree's. */
    val roof: FloatArray = shareOf(scan, Cover.Roof)
    val tree: FloatArray

    /**
     * The same as it is drawn, with rounder trees: a crown is not the spikes that a dozen laser hits make of it. It is
     * rounded a little beyond its edge too, or a tilted tree would end in a fringe.
     */
    val surface: Grid

    init {
        val trees = Grid(tops.width, tops.height, tops.cellM, shareOf(scan, Cover.Tree))
        val round = tops.blurred(CROWN_BLUR_M)
        val near = trees.blurred(CROWN_BLUR_M).metres
        surface = Grid(
            tops.width, tops.height, tops.cellM,
            FloatArray(tops.metres.size) { tops.metres[it] + (round.metres[it] - tops.metres[it]) * smooth(2 * near[it]) },
        )
        tree = FloatArray(tops.metres.size) {
            val above = surface.metres[it] - ground.metres[it]
            if (above.isNaN()) 0f else max(trees.metres[it], smooth(4 * near[it]) * smooth(above / SHRUB_M) * (1 - roof[it]))
        }
    }
    val width = surface.width
    val height = surface.height

    /** Where somebody standing looks from, or the top of whatever is taller than that. */
    private val eyes = FloatArray(surface.metres.size) {
        max(tops.metres[it] + JUST_ABOVE_M, ground.metres[it] + EYE_M).let { eye -> if (eye.isNaN()) 0f else eye }
    }

    // Which way each cell faces: a vector of length 1.
    val facesRight = FloatArray(surface.metres.size)
    val facesDown = FloatArray(surface.metres.size)
    val facesUp = FloatArray(surface.metres.size)

    private val shadows = Shadows(tops)

    /** How much of the sky lights each cell, 0 to 1. Corners and courtyards are darker. */
    val skylight = FloatArray(surface.metres.size)

    init {
        val metres = surface.metres
        val run = (2 * surface.cellM).toFloat()
        for (row in 0 until height) for (col in 0 until width) {
            val at = row * width + col
            fun slope(one: Int, other: Int) = ((metres[other] - metres[one]) / run * GENTLER).let { if (it.isNaN()) 0f else it }
            val right = slope(if (col > 0) at - 1 else at, if (col < width - 1) at + 1 else at)
            val down = slope(if (row > 0) at - width else at, if (row < height - 1) at + width else at)
            val length = sqrt(1 + right * right + down * down)
            facesRight[at] = -right / length
            facesDown[at] = -down / length
            facesUp[at] = 1 / length
        }
        val one = FloatArray(metres.size)
        var total = 0f
        for (altitude in SKY_ALTITUDES) for (bearing in 0 until 360 step 45) {
            // A level surface sees a band of sky in proportion to its size and to how far up it is.
            val weight = (sin(Math.toRadians(altitude)) * cos(Math.toRadians(altitude))).toFloat()
            shadows.sweep(eyes, bearing + altitude, altitude, one)
            for (at in one.indices) skylight[at] += one[at] * weight
            total += weight
        }
        for (at in skylight.indices) skylight[at] /= total
    }

    /** Fills [lit] with the share of the sun that reaches each cell. Not for two threads at once. */
    fun sweep(bearing: Double, altitude: Double, lit: FloatArray) = shadows.sweep(eyes, bearing, altitude, lit)

    /** The drawn cell that [spot] is in, or null outside. */
    fun cell(spot: Spot): Int? {
        val col = floor(spot.rightM / surface.cellM).toInt()
        val row = floor(spot.downM / surface.cellM).toInt()
        return if (col in 0 until width && row in 0 until height) row * width + col else null
    }

    /** Walls and trunks are part of what stands on them, so the colour goes down to the ground beside it. */
    private fun shareOf(scan: Scan, cover: Cover): FloatArray {
        val (cols, rows) = scan.surface.width to scan.surface.height
        fun beside(at: Int): Boolean {
            val (col, row) = at % cols to at / cols
            if (scan.covers[col, row] != Cover.Ground) return scan.covers[col, row] == cover
            val around = (max(row - 1, 0)..min(row + 1, rows - 1)).flatMap { y -> (max(col - 1, 0)..min(col + 1, cols - 1)).map { scan.covers[it, y] } }
            return cover == if (Cover.Roof in around) Cover.Roof else if (Cover.Tree in around) Cover.Tree else Cover.Ground
        }
        val marks = Grid(cols, rows, scan.surface.cellM, FloatArray(cols * rows) { if (beside(it)) 1f else 0f })
        return marks.finer(by).metres.also {
            for (at in it.indices) {
                val above = tops.metres[at] - ground.metres[at]
                it[at] = if (above.isNaN()) 0f else smooth((it[at] - 0.3f) / 0.4f) * smooth(above / SHRUB_M)
            }
        }
    }

    private companion object {
        /** Both surveys end up in cells of this size: 1 m in England and 0.5 m in Scotland. */
        const val DRAWN_CELL_M = 0.25
        const val GROUND_BLUR_M = 0.75
        const val CROWN_BLUR_M = 0.5

        // Grass is less than the first, and everything from the second up is kept if it is at least a metre wide.
        const val LAWN_M = 0.25f
        const val SHRUB_M = 0.6f

        /** Kept however narrow it is. */
        const val WALL_M = 1.2f
        const val SPECK_M = 0.75

        /** Keeps a surface out of its own shade. */
        const val JUST_ABOVE_M = 0.25f

        /** Walls and crowns are so much steeper than everything else that their true slope would hide the rest. */
        const val GENTLER = 0.8f
        val SKY_ALTITUDES = listOf(15.0, 35.0, 60.0)
    }
}

/** 0 up to 0, 1 from 1, and no corners between. NaN stays NaN. */
internal fun smooth(t: Float): Float = t.coerceIn(0f, 1f).let { it * it * (3 - 2 * it) }
