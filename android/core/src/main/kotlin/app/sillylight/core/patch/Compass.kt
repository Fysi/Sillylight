package app.sillylight.core.patch

import kotlin.math.atan2
import kotlin.math.hypot
import kotlin.math.roundToInt

enum class Compass {
    North, NorthEast, East, SouthEast, South, SouthWest, West, NorthWest;

    companion object {
        /** Of a bearing in degrees clockwise from true north. */
        fun of(bearing: Double): Compass = entries[(bearing.mod(360.0) / 45).roundToInt() % 8]
    }
}

/** Where a seat is, as somebody would say it: to the nearest half metre, which is as well as the scan knows. */
data class Way(val metres: Double, val towards: Compass) {
    companion object {
        /** Null for the middle itself. The offsets are along the grid, which is a little off true north. */
        fun to(eastM: Double, northM: Double, gridNorthDeg: Double): Way? {
            val metres = (hypot(eastM, northM) * 2).roundToInt() / 2.0
            if (metres == 0.0) return null
            return Way(metres, Compass.of(Math.toDegrees(atan2(eastM, northM)) + gridNorthDeg))
        }
    }
}
