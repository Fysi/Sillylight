package app.sillylight.core.patch

import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.SunPosition
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class BlockTest {
    private val garden = exampleGarden()
    private val terrain = Terrain(garden)
    private val flat = Picture(terrain.width, terrain.height).also {
        Relief(garden, terrain, ReliefPaint.Light).draw(SunPosition(40.0, 180.0), it)
    }
    private val block = Block(terrain, garden.pin, 40.0, finer = 2)

    private fun drawn(tilt: Float) = Picture(block.width, block.height).also { block.draw(flat, Rgb.srgb(0x3B4A6B), tilt, it) }
    private fun Picture.at(place: Pair<Float, Float>) = argb[place.second.toInt() * width + place.first.toInt()]

    @Test fun `without a tilt it is the plan`() {
        val plan = drawn(0f)
        for (spot in listOf(garden.pin, Spot(20.0, 13.0), Spot(31.0, 40.0), Spot(41.0, 33.0))) {
            val expected = flat.argb[terrain.cell(spot)!!]
            val actual = plan.at(block.place(spot, 0f))
            for (shift in listOf(0, 8, 16)) assertEquals("$spot", (expected shr shift and 0xFF).toDouble(), (actual shr shift and 0xFF).toDouble(), 24.0)
        }
    }

    @Test fun `tilted, high things go up and the ground keeps its scale`() {
        val (roof, lawn) = Spot(20.0, 13.5) to garden.pin
        assertTrue(block.place(roof, 0f).second - block.place(roof, 1f).second > block.place(lawn, 0f).second - block.place(lawn, 1f).second + 5)
        assertEquals(block.scale.toFloat(), block.place(lawn.moved(1.0, 0.0), 1f).first - block.place(lawn, 1f).first, 0.01f)
        assertEquals(block.place(lawn, 1f).first, block.place(lawn, 0f).first, 0f)
    }

    @Test fun `there is nothing to see through below its back edge`() {
        for (tilt in listOf(0f, 0.4f, 1f)) {
            val picture = drawn(tilt)
            for (x in 0 until block.width) {
                val column = (0 until block.height).map { picture.argb[it * block.width + x] ushr 24 }
                val first = column.indexOfFirst { it > 0 }
                val last = column.indexOfLast { it > 0 }
                assertTrue("column $x at $tilt", column.subList(first + 1, last + 1).all { it == 0xFF })
                assertTrue("column $x at $tilt", last - first > block.width / 2)
            }
        }
    }

    /** The garden on a slope, [metres] higher at its front than at its back, with a pit of ten metres just behind the front. */
    private fun onASlope(metres: Double): Block {
        fun Grid.sloping() = Grid(width, height, cellM, FloatArray(this.metres.size) {
            val row = it / width
            val pit = if (row in 90..93 && it % width in 40..60) 10 else 0
            this.metres[it] + (metres * row / height).toFloat() - pit
        })
        val scan = Scan(
            garden.surface.sloping(), garden.ground.sloping(), garden.gridNorthDeg, garden.pin, garden.survey, garden.sources, List(6) { 0.0 },
        )
        return Block(Terrain(scan), garden.pin, 40.0, finer = 2)
    }

    @Test fun `it stands on the bottom of the picture on any slope`() {
        for (slope in listOf(-12.0, 0.0, 12.0)) for (tilt in listOf(0.5f, 1f)) {
            val block = onASlope(slope)
            val picture = Picture(block.width, block.height).also { block.draw(flat, Rgb.srgb(0x3B4A6B), tilt, it) }
            val lowest = (0 until block.width).minOf { x -> (0 until block.height).last { picture.argb[it * block.width + x] ushr 24 > 0 } }
            val spare = (block.height - 1 - lowest) / block.scale
            assertTrue("$spare m at $slope and $tilt", spare <= 3.0 * 0.55 * (1 - tilt) + 0.6)
        }
    }

    @Test fun `it is tilted less where a house would hide the garden behind it`() {
        assertEquals("the lawn has only a fence and trees in front", 1f, block.tiltThatShows(garden.pin, 2.0), 0f)
        val behindTheHouses = Spot(20.0, 7.0)
        val whole = Block(terrain, behindTheHouses, 40.0, finer = 2)
        val tilt = whole.tiltThatShows(behindTheHouses, 1.0)
        assertTrue("$tilt", tilt in 0.02f..0.6f)
        // Nothing nearer is drawn on top of any of it, not even of the part that is closest to the wall.
        for (closer in listOf(0.0, 1.0)) {
            val here = whole.place(behindTheHouses.moved(0.0, -closer), tilt).second
            for (quarter in 1..80) {
                assertTrue("$closer, $quarter", whole.place(behindTheHouses.moved(0.0, -closer - quarter / 4.0), tilt).second > here)
            }
        }
    }

    @Test fun `near an edge it stays on the scan`() {
        val corner = Block(terrain, Spot(1.0, 1.0), 40.0, finer = 2)
        val (x, y) = corner.place(Spot(1.0, 1.0), 0f)
        assertEquals(1.0 * corner.scale, x.toDouble(), 0.01)
        assertTrue(y < corner.height / 2)
    }

    @Test fun `the colour of the board touches nothing but the board`() {
        fun on(base: Int) = Picture(block.width, block.height).also { block.draw(flat, Rgb.srgb(base), 1f, it) }.argb
        val (blue, pink) = on(0x3B4A6B) to on(0x6B3B4A)
        for (x in 0 until block.width) {
            val rows = (0 until block.height).filter { blue[it * block.width + x] != pink[it * block.width + x] }
            assertTrue("a strip along the front in column $x", rows.isNotEmpty() && rows.last() - rows.first() == rows.size - 1)
            assertTrue("and nowhere above the front", rows.first() >= block.height / 2)
        }
    }
}
