package app.sillylight.core.patch

import app.sillylight.core.api.Pin
import app.sillylight.core.api.Preview
import app.sillylight.core.api.Source
import app.sillylight.core.api.Survey
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Base64

/**
 * The surroundings of a pin, unpacked: heights with and without what stands on the ground. It shows where the pin is,
 * so it never prints itself.
 */
class Scan internal constructor(
    /** Metres above an arbitrary level, buildings and trees included. */
    val surface: Grid,
    /** The same level, without them. */
    val ground: Grid,
    /** Degrees clockwise from true north to the top of the grid. */
    val gridNorthDeg: Double,
    /** Where the pin landed. */
    val pin: Spot,
    val survey: Survey,
    val sources: List<Source>,
    /** `lat = a + b*col + c*row`, then the same three for `lon`. */
    private val toLatLon: List<Double>,
) {
    val covers: Covers by lazy { Covers(this) }

    fun pinAt(spot: Spot): Pin {
        val (col, row) = spot.rightM / surface.cellM to spot.downM / surface.cellM
        val (a, b, c) = toLatLon
        val (d, e, f) = toLatLon.drop(3)
        return Pin(a + b * col + c * row, d + e * col + f * row)
    }

    /** Can be outside the scan. */
    fun spotOf(pin: Pin): Spot {
        val (a, b, c) = toLatLon
        val (d, e, f) = toLatLon.drop(3)
        val (lat, lon) = pin.lat - a to pin.lon - d
        val turn = b * f - c * e
        return Spot((lat * f - c * lon) / turn * surface.cellM, (b * lon - lat * e) / turn * surface.cellM)
    }

    /** The way to [trueBearing], in degrees clockwise from the top of the grid. */
    fun gridBearing(trueBearing: Double) = trueBearing - gridNorthDeg

    /** How high the scan is above the ground at [spot]. Null for a gap and outside. */
    fun above(spot: Spot): Double? = (surface.at(spot) - ground.at(spot)).toDouble().takeUnless { it.isNaN() }

    /** The way from [spot] to the nearest cell with [cover] on it, to say what the picture shows. */
    fun nearest(cover: Cover, spot: Spot): Way? {
        var best: Pair<Double, Double>? = null
        var least = Double.POSITIVE_INFINITY
        for (row in 0 until surface.height) for (col in 0 until surface.width) {
            if (covers[col, row] != cover) continue
            val eastM = (col + 0.5) * surface.cellM - spot.rightM
            val northM = spot.downM - (row + 0.5) * surface.cellM
            val squared = eastM * eastM + northM * northM
            if (squared < least) {
                least = squared
                best = eastM to northM
            }
        }
        return best?.let { (eastM, northM) -> Way.to(eastM, northM, gridNorthDeg) }
    }

    /** How far [spot] is from the nearest edge. Below zero outside. */
    fun roomAround(spot: Spot): Double =
        minOf(spot.rightM, spot.downM, surface.widthM - spot.rightM, surface.heightM - spot.downM)

    override fun toString() = "Scan(hidden)"
}

/** Null when the numbers do not add up, which counts as an answer that this version cannot read. */
fun Preview.unpack(): Scan? {
    val cells = width.toLong() * height
    if (width < 2 || height < 2 || cells > MOST_CELLS || cellM !in SENSIBLE_CELLS) return null
    val surface = heights(heightsCm, cells.toInt()) ?: return null
    val ground = heights(groundCm, cells.toInt()) ?: return null
    if (toLatLon.size != 6 || toLatLon[1] * toLatLon[5] == toLatLon[2] * toLatLon[4]) return null
    return Scan(
        Grid(width, height, cellM, surface),
        Grid(width, height, cellM, ground),
        gridNorthDeg,
        Spot(pinCol * cellM, pinRow * cellM),
        survey,
        sources,
        toLatLon,
    )
}

private fun heights(base64: String, cells: Int): FloatArray? {
    val numbers = shorts(base64)?.takeIf { it.size == cells } ?: return null
    return FloatArray(cells) { if (numbers[it] == GAP) Float.NaN else numbers[it] / 100f }
}

/** Little-endian 16-bit numbers without a sign. */
internal fun shorts(base64: String): IntArray? {
    val bytes = try {
        Base64.getDecoder().decode(base64)
    } catch (_: IllegalArgumentException) {
        return null
    }
    if (bytes.size % 2 != 0) return null
    val numbers = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer()
    return IntArray(bytes.size / 2) { numbers[it].toInt() and 0xFFFF }
}

private const val GAP = 65_535

/** Many times what the server sends. */
private const val MOST_CELLS = 1_000_000L
private val SENSIBLE_CELLS = 0.1..10.0
