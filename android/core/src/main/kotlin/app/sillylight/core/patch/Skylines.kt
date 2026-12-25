package app.sillylight.core.patch

import app.sillylight.core.api.Patch
import app.sillylight.core.api.StandingOn
import app.sillylight.core.sky.SunPosition
import kotlin.math.abs
import kotlin.math.atan
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

/** One point of a patch, in metres from its middle, and how high the view around it is blocked. */
class Lookout(
    val eastM: Double,
    val northM: Double,
    /** Degrees above level, every half degree clockwise from true north. */
    private val heights: FloatArray,
) {
    init {
        require(heights.size == BEARINGS) { "not a whole horizon" }
    }

    /** In degrees, between two readings on a straight line. */
    fun height(bearing: Double): Double {
        val place = bearing.mod(360.0) * PER_DEGREE
        val first = place.toInt() % BEARINGS
        val share = place - floor(place)
        return heights[first] * (1 - share) + heights[(first + 1) % BEARINGS] * share
    }

    /** Whether the middle of the sun clears everything, which is the server's rule for every time it gives. */
    fun sees(sun: SunPosition) = sun.altitude > 0.0 && sun.altitude > height(sun.azimuth)

    /** The share of the sun's disc that clears it, 0 to 1. The same thing for the eye, without the sudden step. */
    fun share(sun: SunPosition): Float {
        val over = sun.altitude - max(height(sun.azimuth), 0.0)
        return ((over + SUN_HALF_WIDTH) / (2 * SUN_HALF_WIDTH)).coerceIn(0.0, 1.0).toFloat()
    }

    companion object {
        const val BEARINGS = 720
        private const val PER_DEGREE = BEARINGS / 360.0
    }
}

/** The points of one patch, the middle first. They give away where it is, so they never print themselves. */
class Skylines(val points: List<Lookout>) {
    init {
        require(points.isNotEmpty()) { "a patch of nothing" }
    }

    /** Share of the points in sun under a clear sky, as in `litPct`. */
    fun litPct(sun: SunPosition): Int = (100.0 * points.count { it.sees(sun) } / points.size).roundToInt()

    /** What the sun has to clear before most of the patch is lit. */
    fun height(bearing: Double): Double = points.map { it.height(bearing) }.sorted()[points.size / 2]

    override fun toString() = "Skylines(hidden)"
}

/** Null for a patch that cannot be drawn. The server would refuse it too, and the way out is to make it again. */
fun Patch.skylines(): Skylines? {
    val lookouts = points.map { point ->
        val hundredths = shorts(point.skyline) ?: return null
        if (hundredths.size != Lookout.BEARINGS || hundredths.any { it > STRAIGHT_UP }) return null
        Lookout(point.eastM, point.northM, FloatArray(hundredths.size) { hundredths[it] / 100f })
    }
    return Skylines(lookouts)
}

/**
 * The same, from nothing but this scan. The server looks 500 m in every direction and at hills beyond that, so on its
 * own this is only right for a made-up scene. Beside the server's skylines it tells what they owe to things outside.
 */
fun Scan.skylines(middle: Spot, offsets: List<Pair<Double, Double>>, standingOn: StandingOn): Skylines = Skylines(
    offsets.map { (eastM, northM) -> lookout(middle, eastM, northM, if (standingOn == StandingOn.Roof) surface else ground) },
)

private fun Scan.lookout(middle: Spot, eastM: Double, northM: Double, floor: Grid): Lookout {
    val spot = middle.moved(eastM, northM)
    val eye = floor.at(spot).let { if (it.isNaN()) 0f else it } + EYE_M
    return Lookout(
        eastM, northM,
        FloatArray(Lookout.BEARINGS) { step ->
            val slope = steepestSlope(surface, spot, eye, gridBearing(step * 360.0 / Lookout.BEARINGS))
            Math.toDegrees(atan(max(slope, 0.0))).toFloat()
        },
    )
}

/**
 * The steepest way up from [eye] to anything along [bearing], visiting every cell on the way and measuring to where the
 * line enters it, as the server does. The cell the eye is in never counts: what the scan saw there is at the eye.
 */
private fun steepestSlope(heights: Grid, from: Spot, eye: Float, bearing: Double): Double {
    val right = sin(Math.toRadians(bearing))
    val down = -cos(Math.toRadians(bearing))
    val x = from.rightM / heights.cellM
    val y = from.downM / heights.cellM
    var col = floor(x).toInt()
    var row = floor(y).toInt()
    // In cells along the line: to the next edge, and from one edge to the next.
    fun toEdge(place: Double, cell: Int, way: Double) =
        if (abs(way) < 1e-12) Double.POSITIVE_INFINITY else ((if (way > 0) cell + 1 else cell) - place) / way
    var nextCol = toEdge(x, col, right)
    var nextRow = toEdge(y, row, down)
    var steepest = Double.NEGATIVE_INFINITY
    while (true) {
        val distance = min(nextCol, nextRow)
        if (nextCol < nextRow) {
            nextCol += 1 / abs(right)
            col += if (right > 0) 1 else -1
        } else {
            nextRow += 1 / abs(down)
            row += if (down > 0) 1 else -1
        }
        if (col !in 0 until heights.width || row !in 0 until heights.height) return steepest
        val touchesOnlyACorner = min(nextCol, nextRow) - distance < 1e-9
        val top = heights[col, row]
        if (!top.isNaN() && !touchesOnlyACorner) {
            steepest = max(steepest, (top - eye) / (max(distance, 0.002) * heights.cellM))
        }
    }
}

/** Somebody standing. The server looks from the same height, so times and picture agree about what shade is. */
const val EYE_M = 1.5f

private const val STRAIGHT_UP = 9_000
