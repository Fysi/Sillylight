package app.sillylight.core.patch

import app.sillylight.core.sky.Rgb
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * A square cut out of a relief and looked at from the south and from above, like a model on a table.
 *
 * The ground keeps its scale in both directions and heights go straight up on top of it, so a metre is as long to the
 * north as to the east, and turning the tilt to nothing gives back the plan. That also makes it cheap: every column of
 * the picture is one column of the scan, drawn from the back to the front.
 */
class Block(private val terrain: Terrain, around: Spot, sideM: Double, private val finer: Int) {
    private val cellM = terrain.surface.cellM
    private val cells = (sideM / cellM).roundToInt().coerceIn(2, minOf(terrain.width, terrain.height))
    private val firstCol = ((around.rightM / cellM).roundToInt() - cells / 2).coerceIn(0, terrain.width - cells)
    private val firstRow = ((around.downM / cellM).roundToInt() - cells / 2).coerceIn(0, terrain.height - cells)

    /** Pixels for one metre along the ground. */
    val scale = finer / cellM
    val width = cells * finer

    /** From the front edge of the plan down to the bottom of the block, at full tilt. */
    private val depth = (BASE_M * scale * TILT).toFloat()

    /** Of the ground along the front above its lowest point, in pixels at full tilt. */
    private val frontLifts: FloatArray

    /** Of each cell above that same point. What lies lower than the bottom of the block is drawn as low as that. */
    private val lifts: FloatArray
    private val headroom: Int

    init {
        val front = FloatArray(cells) { terrain.ground.metres[index(it, cells - 1)] }
        val low = front.filterNot { it.isNaN() }.minOrNull() ?: 0f
        fun lift(metres: Float) = if (metres.isNaN()) 0f else (metres - low) * (scale * TILT).toFloat()
        frontLifts = FloatArray(cells) { lift(front[it]) }
        lifts = FloatArray(cells * cells) {
            val row = it / cells
            max(lift(terrain.surface.metres[index(it % cells, row)]), ((row + 0.5f) - cells) * finer - depth)
        }
        headroom = ceil(max(lifts.indices.maxOf { lifts[it] - (it / cells) * finer }, 0f)).toInt()
    }

    /** The same however much it is tilted. */
    val height = headroom + width + ceil(depth).toInt()

    /**
     * @param flat the whole scan from above
     * @param base what the model stands on, seen where it is cut off at the front
     * @param tilt from 0, straight above, to 1
     */
    fun draw(flat: Picture, base: Rgb, tilt: Float, picture: Picture) {
        picture.argb.fill(0)
        val board = Board(base)
        for (x in 0 until width) {
            // Where this column runs between two columns of the scan.
            val place = ((x + 0.5f) / finer - 0.5f).coerceIn(0f, cells - 1f)
            val left = place.toInt().coerceAtMost(cells - 2)
            column(flat, picture, x, left, place - left, tilt, board)
        }
    }

    /** The upper edge catches the light, so that a dark green board does not run into a hedge in the shade. */
    private class Board(base: Rgb) {
        val edge = base.mix(Rgb(1.0, 1.0, 1.0), 0.5).toArgb()
        val top = base.toArgb()
        val bottom = base.scale(0.55).toArgb()
    }

    private fun column(flat: Picture, picture: Picture, x: Int, left: Int, toRight: Float, tilt: Float, board: Board) {
        val out = picture.argb
        // Bottom edge of what has been drawn, its colour, the first pixel that is still to come, and the topmost one.
        var edge = 0f
        var colour = 0
        var next = -1
        var back = Int.MAX_VALUE
        for (row in 0 until cells) {
            val lift = (lifts[row * cells + left] * (1 - toRight) + lifts[row * cells + left + 1] * toRight) * tilt
            val y = headroom + (row + 0.5f) * finer - lift
            val at = index(left, row)
            val here = blend(flat.argb[at], flat.argb[at + 1], toRight)
            if (row == 0) {
                edge = y - finer * 0.5f
                colour = here
            }
            if (y <= edge && row > 0) {
                // Goes up faster than it comes nearer, so its front hides what was behind.
                next = -1
            } else {
                if (next < 0) {
                    // The edge runs through this pixel. Behind it is what was drawn before, or nothing at the very back.
                    next = floor(edge).toInt()
                    val pixel = next * width + x
                    val share = next + 1 - edge
                    out[pixel] = if (next > back) blend(out[pixel], colour, share) else seeThrough(colour, max(share, (out[pixel] ushr 24) / 255f))
                    back = min(back, next)
                    next++
                }
                while (next + 0.5f <= y) {
                    out[next * width + x] = blend(colour, here, (next + 0.5f - edge) / (y - edge))
                    next++
                }
            }
            edge = y
            colour = here
        }
        // The front, down to a level bottom: first whatever stands on the edge, cut through, and then the ground.
        val end = headroom + width.toFloat()
        val floor = max(end - (frontLifts[left] * (1 - toRight) + frontLifts[left + 1] * toRight) * tilt, edge)
        val bottom = end + depth * tilt
        if (next < 0) next = floor(edge).toInt()
        while (next + 0.5f <= floor && next < height) out[next++ * width + x] = blend(colour, SHADE, 0.35f)
        while (next + 0.5f <= bottom && next < height) {
            val down = (next + 0.5f - floor) / (bottom - floor)
            out[next * width + x] = if (down < 0.12f) board.edge else blend(board.top, board.bottom, down)
            next++
        }
    }

    /**
     * How far this can be tilted, up to 1, before something in front hides what is within [radiusM] of [spot]. A
     * garden on the north side of a house would otherwise be behind it.
     */
    fun tiltThatShows(spot: Spot, radiusM: Double): Float {
        val col = floor(spot.rightM / cellM).toInt() - firstCol
        val row = floor(spot.downM / cellM).toInt() - firstRow
        val reach = (radiusM / cellM).toInt()
        val inside = 0 until cells
        var most = 1f
        for (x in col - reach..col + reach) for (y in row - reach..row + reach step 2) if (x in inside && y in inside) {
            for (front in max(y + 1, row + reach) until cells) {
                val rise = lifts[front * cells + x] - lifts[y * cells + x]
                if (rise > 0) most = min(most, (front - y) * finer / rise)
            }
        }
        return if (most < 1f) most * 0.9f else 1f
    }

    /** The topmost row with anything in it at this tilt. Above that the picture is empty. */
    fun top(tilt: Float): Int = (headroom - max(lifts.indices.maxOf { lifts[it] * tilt - (it / cells) * finer }, 0f)).toInt()

    /** Where something at [spot], [upM] above what is there, is in the picture. In pixels, to the right and down. */
    fun place(spot: Spot, tilt: Float, upM: Double = 0.0): Pair<Float, Float> {
        val col = floor(spot.rightM / cellM).toInt().coerceIn(firstCol, firstCol + cells - 1) - firstCol
        val row = floor(spot.downM / cellM).toInt().coerceIn(firstRow, firstRow + cells - 1) - firstRow
        val lift = (lifts[row * cells + col] + upM * scale * TILT) * tilt
        return ((spot.rightM / cellM - firstCol) * finer).toFloat() to
            (headroom + (spot.downM / cellM - firstRow) * finer - lift).toFloat()
    }

    private fun index(col: Int, row: Int) = (firstRow + row) * terrain.width + firstCol + col

    private companion object {
        /** Metres up for each metre along the ground: steep enough to stand up, flat enough to see the garden. */
        const val TILT = 0.55

        /** How thick the block is under the lowest point of its front. */
        const val BASE_M = 3.0

        /** Between two opaque colours, all channels at once. */
        fun blend(one: Int, other: Int, share: Float): Int {
            val t = (share * 256).toInt().coerceIn(0, 256)
            val redBlue = ((one and RB) * (256 - t) + (other and RB) * t) ushr 8 and RB
            val green = ((one and G) * (256 - t) + (other and G) * t) ushr 8 and G
            return OPAQUE or redBlue or green
        }

        fun seeThrough(colour: Int, share: Float): Int = colour and 0xFFFFFF or ((share * 255).roundToInt() shl 24)

        const val OPAQUE = 0xFF shl 24
        const val SHADE = OPAQUE
        const val RB = 0xFF00FF
        const val G = 0x00FF00
    }
}
