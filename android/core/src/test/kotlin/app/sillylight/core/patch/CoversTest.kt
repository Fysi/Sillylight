package app.sillylight.core.patch

import app.sillylight.core.api.Survey
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.random.Random
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CoversTest {
    /** A pitched roof, a tree with a rough crown, a hedge and a car, seen in cells of [cellM]. */
    private fun street(cellM: Double): Scan {
        val size = (60 / cellM).toInt()
        val noise = Random(1)
        val above = FloatArray(size * size) {
            val (x, y) = (it % size + 0.5) * cellM to (it / size + 0.5) * cellM
            val crown = 9 - hypot(x - 40, y - 40).let { away -> away * away / 9 }
            when {
                x in 5.0..20.0 && y in 5.0..15.0 -> 5 + 4 * (1 - abs(y - 10) / 5) + noise.nextDouble(0.05)
                crown > 3 -> crown + noise.nextDouble(-1.0, 1.0)
                x in 30.0..45.0 && y in 10.0..11.0 -> 1.7
                x in 30.0..34.0 && y in 20.0..22.0 -> 1.5
                else -> noise.nextDouble(0.1)
            }.toFloat()
        }
        return Scan(
            Grid(size, size, cellM, above), Grid(size, size, cellM, FloatArray(size * size)), 0.0, Spot(30.0, 30.0),
            Survey("", "", "", cellM), emptyList(), listOf(0.0, 0.0, -1.0, 0.0, 1.0, 0.0),
        )
    }

    @Test fun `a roof is smooth and a tree is not, in English cells and in Scottish ones`() {
        for (cellM in listOf(1.0, 0.5)) {
            val covers = street(cellM).covers
            fun shareOf(cover: Cover, right: IntRange, down: IntRange) =
                right.flatMap { x -> down.map { y -> covers.at(Spot(x + 0.5, y + 0.5)) } }.let { all -> all.count { it == cover } / all.size.toDouble() }
            assertTrue("roof at $cellM", shareOf(Cover.Roof, 5..19, 5..14) == 1.0)
            assertTrue("tree at $cellM", shareOf(Cover.Tree, 37..42, 37..42) == 1.0)
            assertEquals("lawn at $cellM", Cover.Ground, covers.at(Spot(30.0, 30.0)))
            assertEquals("hedge at $cellM", Cover.Ground, covers.at(Spot(35.0, 10.5)))
            assertEquals("outside at $cellM", Cover.Unknown, covers.at(Spot(-1.0, 10.5)))
        }
    }

    @Test fun `the Royal Observatory has its roofs and its trees`() {
        val covers = Greenwich.scan.covers
        assertEquals("Flamsteed House", Cover.Roof, covers.at(Spot(17.0, 46.0)))
        assertEquals("the Meridian Building", Cover.Roof, covers.at(Spot(45.0, 60.0)))
        assertEquals("the trees on the terrace", Cover.Tree, covers.at(Spot(59.0, 40.0)))
        assertEquals("the lawn", Cover.Ground, covers.at(Greenwich.scan.pin))
    }

    @Test fun `what is nearest can be said in words`() {
        val garden = exampleGarden()
        val shed = garden.nearest(Cover.Roof, garden.pin)!!
        assertEquals("the extension of the house, to the north", Compass.North, shed.towards)
        assertEquals(8.0, shed.metres, 1.0)
        assertEquals(0.0, garden.above(garden.pin)!!, 0.01)
        assertEquals(null, garden.above(Spot(-1.0, 0.0)))
    }

    @Test fun `the invented garden shows some of each`() {
        val garden = exampleGarden()
        assertEquals(Cover.Ground, garden.covers.at(garden.pin))
        assertEquals("a house", Cover.Roof, garden.covers.at(Spot(20.0, 13.0)))
        assertEquals("a tree", Cover.Tree, garden.covers.at(Spot(41.0, 38.0)))
    }
}
