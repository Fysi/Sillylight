package app.sillylight.core.patch

import kotlin.math.abs
import kotlin.math.pow
import kotlin.math.sin
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Scenes whose shade can be worked out by hand. Eyes are on the ground unless a test says otherwise. */
class ShadowsTest {
    private val size = 61

    /** Flat ground with cells of 1 m and [height] on top of it. */
    private fun scene(cellM: Double = 1.0, height: (col: Int, row: Int) -> Float) =
        Grid(size, size, cellM, FloatArray(size * size) { height(it % size, it / size) })

    private fun Grid.lit(bearing: Double, altitude: Double): Grid {
        val lit = FloatArray(metres.size)
        Shadows(this).sweep(FloatArray(metres.size), bearing, altitude, lit)
        return Grid(width, height, cellM, lit)
    }

    /** A wall along row 40, which is south of the middle, seen from column 30. */
    private val wall = scene { _, row -> if (row == 40) 10f else 0f }

    @Test fun `a wall ten metres high shades ten metres when the sun is at 45 degrees`() {
        val lit = wall.lit(bearing = 180.0, altitude = 45.0)
        for (metres in 1..9) assertEquals("$metres m north", 0f, lit[30, 40 - metres], 0.01f)
        assertEquals("the edge of the shade is half the sun", 0.5f, lit[30, 30], 0.05f)
        for (metres in 11..30) assertEquals("$metres m north", 1f, lit[30, 40 - metres], 0.01f)
        assertEquals("on the sunny side", 1f, lit[30, 41], 0f)
    }

    @Test fun `half as high a sun throws the shade further`() {
        val lit = wall.lit(bearing = 180.0, altitude = 26.565) // Rises one metre in two.
        assertEquals(0f, lit[30, 21], 0.01f)
        assertEquals(1f, lit[30, 19], 0.01f)
    }

    @Test fun `it does not matter which way the scene is turned`() {
        val south = wall.lit(180.0, 30.0)
        val east = scene { col, _ -> if (col == 40) 10f else 0f }.lit(90.0, 30.0)
        val north = scene { _, row -> if (row == 20) 10f else 0f }.lit(0.0, 30.0)
        val west = scene { col, _ -> if (col == 20) 10f else 0f }.lit(270.0, 30.0)
        for (away in 1..20) {
            val expected = south[30, 40 - away]
            assertEquals("east, $away m", expected, east[40 - away, 30], 0.001f)
            assertEquals("north, $away m", expected, north[30, 20 + away], 0.001f)
            assertEquals("west, $away m", expected, west[20 + away, 30], 0.001f)
        }
    }

    @Test fun `the shade of a tower points away from the sun and is as wide as the tower`() {
        val tower = scene { col, row -> if (col in 35..44 && row in 35..44) 20f else 0f }
        val lit = tower.lit(bearing = 135.0, altitude = 45.0)
        // 20 m long towards the north-west, measured from the corner of the tower.
        fun away(metres: Int) = lit[35 - metres, 35 - metres]
        assertEquals("14 m from the corner", 0f, away(10), 0.02f)
        assertEquals("25 m from the corner", 1f, away(18), 0.02f)
        assertEquals("beside it to the north", 1f, lit[46, 25], 0f)
        assertEquals("beside it to the west", 1f, lit[25, 46], 0f)
        // Seen from a corner a tower of 10 m by 10 m is 14.1 m wide. Up to half a cell is lost along each edge.
        val shade = (0 until size * size).filter { tower.metres[it] == 0f }.sumOf { 1.0 - lit.metres[it] }
        assertEquals(14.14 * 20, shade, 0.08 * 14.14 * 20)
    }

    @Test fun `a cell can be any size`() {
        val fine = scene(cellM = 0.5) { _, row -> if (row == 40) 10f else 0f }.lit(180.0, 45.0)
        assertEquals("9 m away", 0f, fine[30, 22], 0.01f)
        assertEquals("11 m away", 1f, fine[30, 18], 0.01f)
    }

    @Test fun `the edge is as soft as half a degree of sun makes it`() {
        // Rows of 10 cm, so that the soft part can be measured. The wall is along the last row.
        fun softM(height: Float): Double {
            val strip = Grid(3, 500, 0.1, FloatArray(3 * 500) { if (it / 3 == 499) height else 0f })
            val lit = FloatArray(3 * 500)
            Shadows(strip).sweep(FloatArray(3 * 500) { EYE }, 180.0, 20.0, lit)
            return 0.1 * (0 until 499).count { lit[3 * it + 1] > 0.01f && lit[3 * it + 1] < 0.99f }
        }
        // The end of the shade is height / tan(altitude) away, so it moves by height / sin² for every radian of sun.
        for (height in listOf(4f, 14f)) {
            val expected = (height - EYE) * Math.toRadians(2 * SUN_HALF_WIDTH) / sin(Math.toRadians(20.0)).pow(2)
            assertEquals("behind $height m", expected, softM(height), 0.15)
        }
    }

    @Test fun `a gap throws no shade and swallows none`() {
        val gap = scene { col, row -> if (row == 40) (if (col == 30) Float.NaN else 10f) else 0f }.lit(180.0, 45.0)
        assertEquals("behind the gap", 1f, gap[30, 35], 0.01f)
        assertEquals("behind the wall", 0f, gap[25, 35], 0.01f)
        val behind = scene { _, row -> if (row == 40) 10f else if (row == 38) Float.NaN else 0f }.lit(180.0, 45.0)
        assertEquals("the shade goes on past a gap", 0f, behind[30, 35], 0.01f)
    }

    @Test fun `there is no light before sunrise and all of it after`() {
        val head = FloatArray(size * size) { EYE }
        fun lit(altitude: Double) = FloatArray(size * size).also { Shadows(scene { _, _ -> 0f }).sweep(head, 120.0, altitude, it) }
        assertEquals(0f, lit(-1.0).max(), 0f)
        assertEquals("the sun is half way up", 0.5f, lit(0.0).average().toFloat(), 0.01f)
        for (altitude in listOf(0.5, 3.0, 40.0, 61.0)) assertEquals("$altitude", 1f, lit(altitude).min(), 0.001f)
    }

    @Test fun `every direction gives every cell its light once`() {
        val flat = scene { _, _ -> 0f }
        for (bearing in 0 until 360 step 7) {
            val lit = flat.lit(bearing.toDouble(), 20.0).metres
            assertTrue("$bearing", lit.all { abs(it - 1f) < 0.001f })
        }
    }

    private companion object {
        /** Somebody standing. */
        const val EYE = 1.5f
    }
}
