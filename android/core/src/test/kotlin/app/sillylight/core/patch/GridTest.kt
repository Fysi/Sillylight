package app.sillylight.core.patch

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class GridTest {
    private val gap = Float.NaN

    @Test fun `smaller cells lie on straight lines between the old ones`() {
        val fine = Grid(2, 2, 1.0, floatArrayOf(0f, 4f, 0f, 4f)).finer(4)
        assertEquals(8, fine.width)
        assertEquals(0.25, fine.cellM, 0.0)
        assertArrayEquals(floatArrayOf(0f, 0f, 0.5f, 1.5f, 2.5f, 3.5f, 4f, 4f), FloatArray(8) { fine[it, 3] }, 1e-6f)
    }

    @Test fun `a gap keeps its size and spoils nothing beside it`() {
        val fine = Grid(3, 1, 1.0, floatArrayOf(2f, gap, 6f)).finer(2)
        assertArrayEquals(floatArrayOf(2f, 2f, gap, gap, 6f, 6f), FloatArray(6) { fine[it, 0] }, 0f)
    }

    @Test fun `blurring averages what is known and nothing else`() {
        val blurred = Grid(5, 1, 0.5, floatArrayOf(0f, 3f, 6f, gap, 10f)).blurred(0.5)
        assertArrayEquals(floatArrayOf(1.5f, 3f, 4.5f, gap, 10f), FloatArray(5) { blurred[it, 0] }, 1e-5f)
        val flat = Grid(20, 20, 1.0, FloatArray(400) { 7f }).blurred(3.0)
        assertTrue(flat.metres.all { it == 7f })
    }
}
