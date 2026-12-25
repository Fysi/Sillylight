package app.sillylight.core.patch

import app.sillylight.core.api.StandingOn
import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.SunPosition
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/** 0xAARRGGBB, row by row from the top left. */
class Picture(val width: Int, val height: Int) {
    val argb = IntArray(width * height)
}

/**
 * Draws a scan under the sun, as often as somebody moves it.
 *
 * What the scan cannot see is taken from the patch, if there is one: the server looked 500 m around every point of it
 * and at the hills beyond that, and the picture ends after 50 m. [agree] says how. Not for two threads at once.
 */
class Relief(private val scan: Scan, private val terrain: Terrain, private val paint: ReliefPaint) {
    private val lit = FloatArray(terrain.width * terrain.height)

    // Each cell's own colour, and what the sky alone makes of it. Red, green and blue after each other.
    private val own = FloatArray(lit.size * 3)
    private val shaded = FloatArray(lit.size * 3)
    private var truth: Truth? = null

    init {
        for (at in lit.indices) {
            val colour = paint.ground.mix(paint.tree, terrain.tree[at].toDouble()).mix(paint.roof, terrain.roof[at].toDouble())
            // The sky is brightest towards the top left, where drawn light comes from by custom, or shade would be flat.
            val shape = (1 + 0.35f * (-terrain.facesRight[at] - terrain.facesDown[at])).coerceIn(0.6f, 1.4f)
            put(own, at, colour)
            put(shaded, at, colour * paint.sky, (0.3f + 0.7f * terrain.skylight[at]) * shape)
        }
    }

    /** From now on the picture says the same as this patch, which was made around [middle]. */
    fun agreeWith(skylines: Skylines, middle: Spot, standingOn: StandingOn) {
        truth = Truth(skylines, scan.skylines(middle, skylines.points.map { it.eastM to it.northM }, standingOn), middle, standingOn)
    }

    /** How much of the sun something takes away that is not in the picture, 0 to 1. 0 while there is no patch. */
    fun fromOutside(sun: SunPosition): Double = truth?.fromOutside(sun) ?: 0.0

    /** The share of the sun that reached [spot] in the last picture, 0 to 1. Null outside the scan. */
    fun light(spot: Spot): Float? = terrain.cell(spot)?.let { lit[it] }

    /** Seen from straight above. [picture] is as wide and high as the terrain. */
    fun draw(sun: SunPosition, picture: Picture) {
        val bearing = Math.toRadians(scan.gridBearing(sun.azimuth))
        val altitude = Math.toRadians(max(sun.altitude, 0.0))
        terrain.sweep(scan.gridBearing(sun.azimuth), sun.altitude, lit)
        soften(lit)
        truth?.let { agree(it, sun) }

        val up = sin(altitude).toFloat()
        val right = (cos(altitude) * sin(bearing)).toFloat()
        val down = (-cos(altitude) * cos(bearing)).toFloat()
        // Eyes and cameras get used to a low sun. Without this a winter day would be all shade.
        val exposure = 1 / max(up, 0.3f)
        val warm = paint.lowSun.mix(paint.highSun, sun.altitude / 25)
        val dusk = (0.72 + 0.28 * ((sun.altitude + 4) / 8).coerceIn(0.0, 1.0)).toFloat()
        val (red, green, blue) = Triple(warm.red.toFloat(), warm.green.toFloat(), warm.blue.toFloat())
        val argb = picture.argb
        for (at in lit.indices) {
            val facing = terrain.facesUp[at] * up + terrain.facesRight[at] * right + terrain.facesDown[at] * down
            val light = lit[at] * min(max(facing, 0f) * exposure, 1.35f)
            val rgb = at * 3
            argb[at] = OPAQUE or
                (screen(shaded[rgb] * dusk + own[rgb] * red * light) shl 16) or
                (screen(shaded[rgb + 1] * dusk + own[rgb + 1] * green * light) shl 8) or
                screen(shaded[rgb + 2] * dusk + own[rgb + 2] * blue * light)
        }
        hatchHoles(argb)
    }

    /**
     * Brings the light that was just worked out into line with the patch, in two steps.
     *
     * If the patch is in shade and nothing on the scan throws it, then the shade comes from outside. Such a thing is
     * tens of metres away and shades more than one garden, so the whole picture goes dark, by the share of the patch
     * that it shades. After that every point of the patch that can be seen from above gets what the patch says about it,
     * fading out over a metre and a half.
     */
    private fun agree(truth: Truth, sun: SunPosition) {
        val left = (1 - truth.fromOutside(sun)).toFloat()
        if (left < 1f) for (at in lit.indices) lit[at] *= left
        val wrongBy = FloatArray(truth.visible.size) { n ->
            val (point, at) = truth.visible[n]
            point.share(sun) - lit[at]
        }
        for ((n, at) in truth.near.withIndex()) {
            var change = 0f
            for (point in wrongBy.indices) change += truth.weights[n * wrongBy.size + point] * wrongBy[point]
            lit[at] = (lit[at] + change).coerceIn(0f, 1f)
        }
    }

    /** Each cell with a little of its neighbours, or the edge of a shadow across the grid would be a staircase. */
    private fun soften(light: FloatArray) {
        val width = terrain.width
        for (row in 0 until terrain.height) smear(light, row * width, 1, width)
        for (col in 0 until width) smear(light, col, width, terrain.height)
    }

    private fun smear(light: FloatArray, first: Int, step: Int, count: Int) {
        var before = light[first]
        var here = before
        for (n in 0 until count) {
            val at = first + n * step
            val after = if (n < count - 1) light[at + step] else here
            light[at] = (before + 2 * here + after) / 4
            before = here
            here = after
        }
    }

    private inner class Truth(
        private val patch: Skylines, private val scanOnly: Skylines, middle: Spot, standingOn: StandingOn,
    ) {
        /** Points whose own height is what the picture shows, with their cells. Not what is under a tree. */
        val visible: List<Pair<Lookout, Int>> = patch.points.mapNotNull { point ->
            val spot = middle.moved(point.eastM, point.northM)
            val covered = scan.surface.at(spot) - scan.ground.at(spot) > Covers.OVERHEAD_M
            terrain.cell(spot)?.takeIf { covered == (standingOn == StandingOn.Roof) }?.let { point to it }
        }

        /** The cells within [FADE_M] of any of them, and what each of them has to say about each cell. */
        val near: IntArray
        val weights: FloatArray

        init {
            val centre = terrain.cell(middle)
            val away = lit.indices.filter { centre != null && distance(it, centre) < REACH_M + FADE_M }
                .associateWith { at -> visible.map { (_, point) -> distance(at, point) } }
                .filterValues { distances -> distances.any { it < FADE_M } }
            near = away.keys.toIntArray()
            weights = away.values.flatMap { distances ->
                val pulls = distances.map { max(1 - it / FADE_M, 0.0) / (it + 0.1) }
                val fade = smooth((1.5 * (1 - distances.min() / FADE_M)).toFloat())
                pulls.map { (it / pulls.sum()).toFloat() * fade }
            }.toFloatArray()
        }

        private fun distance(one: Int, other: Int) = terrain.surface.cellM *
            hypot((one % terrain.width - other % terrain.width).toDouble(), (one / terrain.width - other / terrain.width).toDouble())

        /**
         * Of the points that would be in sun if the world ended with the scan, the share that is not. When that is
         * less than half of the patch, the few that are left count for less, or the picture would flash as they go.
         */
        fun fromOutside(sun: SunPosition): Double {
            val lit = scanOnly.points.indices.filter { scanOnly.points[it].sees(sun) }
            return lit.count { !patch.points[it].sees(sun) } / max(lit.size.toDouble(), patch.points.size / 2.0)
        }
    }

    private fun hatchHoles(argb: IntArray) {
        for (at in argb.indices) if (terrain.surface.metres[at].isNaN()) {
            val stripe = (at % terrain.width + at / terrain.width) / HATCH % 2 == 0
            argb[at] = (if (stripe) paint.hole else paint.hole.mix(paint.ground, 0.5)).toArgb()
        }
    }

    private fun put(into: FloatArray, at: Int, colour: Rgb, times: Float = 1f) {
        into[at * 3] = colour.red.toFloat() * times
        into[at * 3 + 1] = colour.green.toFloat() * times
        into[at * 3 + 2] = colour.blue.toFloat() * times
    }

    private operator fun Rgb.times(other: Rgb) = Rgb(red * other.red, green * other.green, blue * other.blue)

    private companion object {
        const val FADE_M = 1.5

        /** From the middle of a patch to its outermost points, and a little more. */
        const val REACH_M = 3.0
        const val HATCH = 5
        const val OPAQUE = 0xFF shl 24

        /** From linear light to what a screen wants, without a power for every channel of every cell. */
        val SCREEN = ByteArray(4096) { Rgb(it / 4095.0, 0.0, 0.0).toArgb().shr(16).toByte() }
        fun screen(light: Float): Int = SCREEN[(min(light, 1f) * 4095 + 0.5f).toInt()].toInt() and 0xFF
    }
}
