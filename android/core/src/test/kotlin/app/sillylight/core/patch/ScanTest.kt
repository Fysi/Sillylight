package app.sillylight.core.patch

import app.sillylight.core.api.Pin
import app.sillylight.core.api.Preview
import app.sillylight.core.api.PreviewReply
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Base64
import kotlin.math.abs
import kotlin.math.hypot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ScanTest {
    private val invented = (decodeOrNull(PreviewReply.serializer(), fixture("preview")) as PreviewReply.Ready).preview
    private val garden = invented.unpack()!!

    @Test fun `rows run from the north and columns from the west`() {
        fun above(eastM: Double, northM: Double) = garden.pin.moved(eastM, northM).let { garden.surface.at(it) - garden.ground.at(it) }
        assertEquals("the house, to the south-west", 8f, above(-10.0, -10.0), 0.02f)
        assertEquals("the neighbours, to the north", 7.5f, above(0.0, 17.0), 0.02f)
        assertEquals("the lawn", 0f, above(0.0, 0.0), 0.02f)
        assertTrue("outside", garden.surface.at(garden.pin.moved(-60.0, 0.0)).isNaN())
    }

    @Test fun `a pin and its place on the scan are the same place`() {
        val pin = Pin(51.4779, -0.0015) // The Royal Observatory.
        for (scan in listOf(Greenwich.scan, garden)) {
            val corner = scan.pinAt(Spot(0.0, 0.0))
            val there = scan.spotOf(corner)
            assertEquals(0.0, hypot(there.rightM, there.downM), 0.001)
        }
        val spot = Greenwich.scan.spotOf(pin)
        val back = Greenwich.scan.pinAt(spot)
        assertTrue(abs(back.lat - pin.lat) < 1e-9 && abs(back.lon - pin.lon) < 1e-9)
        assertEquals("ten metres north is ten metres north", 10.0 / 111_250, Greenwich.scan.pinAt(spot.moved(0.0, 10.0)).lat - back.lat, 2e-6)
        assertTrue(Greenwich.scan.pinAt(spot.moved(10.0, 0.0)).lon > back.lon)
    }

    @Test fun `the middle of the server's patch is the pin of its preview`() {
        assertEquals(Greenwich.scan.pin.rightM, Greenwich.scan.surface.widthM / 2, 1.0)
        assertEquals(49.0, Greenwich.scan.roomAround(Greenwich.scan.pin), 2.0)
        assertTrue(Greenwich.scan.roomAround(Spot(-3.0, 20.0)) < 0)
    }

    @Test fun `the grid is not quite turned to true north`() {
        // Grid north is a little east of true north here, so true south is a little further round on the grid.
        assertEquals(180 - invented.gridNorthDeg, garden.gridBearing(180.0), 1e-9)
        assertTrue(garden.gridNorthDeg > 0)
    }

    @Test fun `65535 is a gap and not a mountain`() {
        val scan = changed(heightsCm = numbers(IntArray(80 * 80) { if (it == 81) 65_535 else 1_200 })).unpack()!!
        assertTrue(scan.surface[1, 1].isNaN())
        assertEquals(12f, scan.surface[2, 1], 0f)
        assertEquals(Cover.Unknown, scan.covers[1, 1])
    }

    @Test fun `a scan that does not add up is refused and not drawn`() {
        assertNotNull(changed().unpack())
        assertNull("too few heights", changed(heightsCm = numbers(IntArray(80 * 79))).unpack())
        assertNull("half a number", changed(groundCm = Base64.getEncoder().encodeToString(ByteArray(80 * 80 * 2 + 1))).unpack())
        assertNull("not base64", changed(groundCm = "%%%").unpack())
        assertNull("no size", changed(cellM = 0.0).unpack())
        assertNull("a size that does not exist", changed(width = 70_000).unpack())
        assertNull("nowhere", changed(toLatLon = listOf(51.0, 0.0, 0.0, 0.0, 0.0, 0.0)).unpack())
    }

    @Test fun `nothing that knows where the pin is prints it`() {
        val spot = garden.pin
        for (words in listOf(garden.toString(), Greenwich.patch.skylines().toString())) {
            assertFalse(words, words.contains("51.") || words.contains(spot.rightM.toString()))
        }
    }

    private fun numbers(values: IntArray): String {
        val bytes = ByteBuffer.allocate(values.size * 2).order(ByteOrder.LITTLE_ENDIAN)
        for (value in values) bytes.putShort(value.toShort())
        return Base64.getEncoder().encodeToString(bytes.array())
    }

    private fun changed(
        width: Int = invented.width, cellM: Double = invented.cellM, heightsCm: String = invented.heightsCm,
        groundCm: String = invented.groundCm, toLatLon: List<Double> = invented.toLatLon,
    ) = Preview(
        invented.survey, invented.sources, width, invented.height, cellM, heightsCm, groundCm, invented.baseM,
        invented.pinCol, invented.pinRow, toLatLon, invented.gridNorthDeg, invented.reliefPng,
    )
}
