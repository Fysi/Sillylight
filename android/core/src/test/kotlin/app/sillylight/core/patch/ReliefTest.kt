package app.sillylight.core.patch

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.StandingOn
import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.SunPosition
import app.sillylight.core.time.LocalTimes
import kotlin.math.abs
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ReliefTest {
    private val scan = Greenwich.scan
    private val terrain = Terrain(scan)
    private val picture = Picture(terrain.width, terrain.height)
    private val skylines = Greenwich.patch.skylines()!!
    private val london = LocalTimes("Europe/London")

    private fun relief(paint: ReliefPaint = ReliefPaint.Light) = Relief(scan, terrain, paint)
    private fun day(date: String) = SunDay(CellPoint(51.48, 0.0), LocalDate.parse(date), london)

    /** Every five minutes of three days, and the share of the patch in sun: the server's, and what the picture shows. */
    private fun compare(relief: Relief): List<Pair<Int, Int>> = listOf("2026-12-25", "2027-03-20", "2027-06-21").flatMap { date ->
        val lit = LitDay(day(date), skylines)
        lit.day.steps.indices.filter { lit.day.steps[it] in lit.day.dawn..lit.day.dusk }.map { step ->
            relief.draw(lit.day.sun(lit.day.middleOf(lit.day.steps[step])), picture)
            val shown = skylines.points.map { relief.light(scan.pin.moved(it.eastM, it.northM))!! }.average()
            lit.litPct[step] to (shown * 100).toInt()
        }
    }

    /**
     * How far apart two methods are that look at the same scan. The server follows a line from each point over every
     * cell for 500 m, with hills beyond. The picture sweeps 100 m in cells of 25 cm with straight lines between the
     * heights, softens the edge, and knows no hills. In Greenwich they are 7 points in 100 apart on average, and on
     * two steps in a hundred by more than 40.
     */
    @Test fun `the scan alone comes close to the server`() {
        val pairs = compare(relief())
        val apart = pairs.map { (server, shown) -> abs(server - shown) }
        assertTrue("${apart.average()}", apart.average() < 8)
        assertTrue("${apart.count { it > 40 }} of ${apart.size}", apart.count { it > 40 } < apart.size / 50)
    }

    /** One point of 25 more or less in sun is 4. */
    @Test fun `with the patch it says what the server says`() {
        val pairs = compare(relief().apply { agreeWith(skylines, scan.pin, StandingOn.Ground) })
        val apart = pairs.map { (server, shown) -> abs(server - shown) }
        assertTrue("${apart.max()}", apart.max() <= 5)
    }

    /** A wall of ten metres shades the ground for ten metres at 45 degrees, and a face at 1.5 m for one and a half less. */
    @Test fun `shade is what somebody standing there has on their face, as on the server`() {
        val ground = Grid(60, 60, 1.0, FloatArray(3600) { 5f })
        val wall = Grid(60, 60, 1.0, FloatArray(3600) { if (it / 60 in 40..42) 15f else 5f })
        val scene = Scan(wall, ground, 0.0, Spot(30.0, 20.0), scan.survey, emptyList(), listOf(0.0, 0.0, -1.0, 0.0, 1.0, 0.0))
        val drawn = Terrain(scene)
        val relief = Relief(scene, drawn, ReliefPaint.Light)
        relief.draw(SunPosition(45.0, 180.0), Picture(drawn.width, drawn.height))
        assertEquals("7 m from the wall", 0f, relief.light(Spot(30.0, 33.0))!!, 0.05f)
        assertEquals("a bit over 9 m from the wall", 1f, relief.light(Spot(30.0, 30.6))!!, 0.05f)
    }

    @Test fun `something outside the picture darkens all of it`() {
        // The same patch, with a wall of 30 degrees all round that is not on the scan.
        val walled = Skylines(skylines.points.map { Lookout(it.eastM, it.northM, FloatArray(Lookout.BEARINGS) { 30f }) })
        val relief = relief().apply { agreeWith(walled, scan.pin, StandingOn.Ground) }
        val far = Spot(80.0, 15.0) // On the open hillside to the north-east, a long way from the patch.
        val low = SunPosition(altitude = 25.0, azimuth = 100.0)
        relief.draw(low, picture)
        assertEquals(1.0, relief.fromOutside(low), 0.1)
        assertEquals(0f, relief.light(far)!!, 0.1f)
        val high = SunPosition(altitude = 45.0, azimuth = 100.0)
        relief.draw(high, picture)
        assertEquals(0.0, relief.fromOutside(high), 0.0)
        assertEquals(1f, relief.light(far)!!, 0f)
    }

    /** Or the picture would flash while the sun goes behind the last chimney that is on the scan. */
    @Test fun `the last corner of the patch in sun does not decide about the whole picture`() {
        val walled = Skylines(skylines.points.map { Lookout(it.eastM, it.northM, FloatArray(Lookout.BEARINGS) { 45f }) })
        val relief = relief().apply { agreeWith(walled, scan.pin, StandingOn.Ground) }
        val alone = scan.skylines(scan.pin, skylines.points.map { it.eastM to it.northM }, StandingOn.Ground)
        val lastCorner = (100..400).map { SunPosition(it / 10.0, 180.0) }.filter { sun -> alone.points.count { it.sees(sun) } in 1..3 }
        assertTrue(lastCorner.isNotEmpty())
        for (sun in lastCorner) assertTrue("${relief.fromOutside(sun)}", relief.fromOutside(sun) in 0.05..0.25)
    }

    @Test fun `a patch can be anywhere on the scan, because people move the pin`() {
        val open = Skylines(skylines.points.map { Lookout(it.eastM, it.northM, FloatArray(Lookout.BEARINGS)) })
        val shady = Spot(50.0, 49.0)
        val relief = relief().apply { agreeWith(open, shady, StandingOn.Ground) }
        relief.draw(SunPosition(altitude = 25.0, azimuth = 180.0), picture)
        assertEquals("said to be open", 1f, relief.light(shady)!!, 0.05f)
        assertEquals("nobody said anything about this", 0f, relief.light(shady.moved(-6.0, 0.0))!!, 0f)
    }

    @Test fun `sun and shade are far enough apart to be told without colour`() {
        // Beside the patch: on the lawn in the open, and under the north wall of the Meridian Building.
        val (open, shade) = Spot(55.0, 40.0).let { terrain.cell(it)!! } to Spot(50.0, 53.0).let { terrain.cell(it)!! }
        for ((name, paint) in listOf("light" to ReliefPaint.Light, "dark" to ReliefPaint.Dark)) {
            for (altitude in listOf(25.0, 40.0, 55.0)) {
                val relief = relief(paint)
                relief.draw(SunPosition(altitude, 180.0), picture)
                assertEquals(1f, relief.light(Spot(55.0, 40.0))!!, 0.05f)
                assertEquals(0f, relief.light(Spot(50.0, 53.0))!!, 0.05f)
                val contrast = Rgb.srgb(picture.argb[open]).contrastWith(Rgb.srgb(picture.argb[shade]))
                assertTrue("$name at $altitude: $contrast", contrast > 3)
            }
        }
    }

    @Test fun `the edge of a shadow is soft, not a staircase`() {
        val relief = relief()
        relief.draw(SunPosition(30.0, 215.0), picture)
        val cell = terrain.surface.cellM
        val row = (0 until terrain.width).map { relief.light(Spot((it + 0.5) * cell, 40.0))!! }
        assertTrue("both sun and shade", 0f in row && 1f in row)
        val steepest = row.zipWithNext { one, next -> abs(one - next) }.max()
        assertTrue("$steepest", steepest <= 0.5f)
    }

    @Test fun `sun in a chart stands out from the page`() {
        // The palest and the darkest page that Material makes from any sky, near enough.
        assertTrue(ReliefPaint.Light.sunlit.contrastWith(Rgb.srgb(0xE6E0E9)) > 3)
        assertTrue(ReliefPaint.Dark.sunlit.contrastWith(Rgb.srgb(0x36343B)) > 3)
    }

    @Test fun `at night it is evenly dim and still there`() {
        relief().draw(SunPosition(-8.0, 200.0), picture)
        val lights = picture.argb.map { Rgb.srgb(it).luminance }
        assertTrue(lights.max() < 0.35)
        assertTrue(lights.average() > 0.05)
    }

    @Test fun `every cell is painted, and a hole in the scan with stripes`() {
        val hole = Scan(
            Grid(40, 40, 1.0, FloatArray(1600) { if (it % 40 in 10..19 && it / 40 in 10..19) Float.NaN else 5f }),
            Grid(40, 40, 1.0, FloatArray(1600) { 5f }), 0.0, Spot(30.0, 30.0), scan.survey, emptyList(), listOf(0.0, 0.0, -1.0, 0.0, 1.0, 0.0),
        )
        val drawn = Terrain(hole)
        val out = Picture(drawn.width, drawn.height)
        Relief(hole, drawn, ReliefPaint.Light).draw(SunPosition(40.0, 180.0), out)
        assertTrue(out.argb.all { it ushr 24 == 0xFF })
        val inside = (0 until 40).map { out.argb[drawn.cell(Spot(12.0 + it * 0.125, 15.0))!!] }.toSet()
        assertEquals("two stripes", 2, inside.size)
        assertTrue(out.argb[drawn.cell(Spot(30.0, 30.0))!!] !in inside)
    }
}
