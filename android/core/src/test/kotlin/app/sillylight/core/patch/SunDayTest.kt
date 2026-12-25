package app.sillylight.core.patch

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.GardenDay
import app.sillylight.core.api.PatchReply
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import app.sillylight.core.sky.sunPosition
import app.sillylight.core.time.LocalTimes
import kotlin.math.abs
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SunDayTest {
    private val cell = CellPoint(51.48, 0.0)
    private val london = LocalTimes("Europe/London")
    private fun day(date: String, at: CellPoint = cell, times: LocalTimes = london) = SunDay(at, LocalDate.parse(date), times)
    private fun near(expected: String, actual: Instant?) =
        assertTrue("$expected was $actual", abs((Instant.parse(expected) - actual!!).inWholeSeconds) <= 60)

    /** Six rows of what the server's own code says about the Greenwich patch. */
    private val fromTheServer: Map<LocalDate, List<Int>> = javaClass.getResource("/greenwich-lit-pct.csv")!!.readText().lines()
        .filter { it.isNotEmpty() && !it.startsWith("#") }
        .associate { line -> line.split(",").let { LocalDate.parse(it[0]) to it.drop(1).map(String::toInt) } }

    @Test fun `the phone and the server agree about every five minutes of six days`() {
        val skylines = Greenwich.patch.skylines()!!
        assertEquals(6, fromTheServer.size)
        for ((date, expected) in fromTheServer) {
            val ours = LitDay(SunDay(cell, date, london), skylines).litPct
            assertEquals("$date", expected.size, ours.size)
            // One point out of 25 is 4%. Now and then the sun is within a hundredth of a degree of a roof.
            val off = expected.indices.filter { expected[it] != ours[it] }
            assertTrue("$date: $off", off.size <= 2 && off.all { abs(expected[it] - ours[it]) <= 4 })
        }
    }

    @Test fun `without what the air bends they would not`() {
        val skylines = Greenwich.patch.skylines()!!
        val wrong = fromTheServer.map { (date, expected) ->
            val day = SunDay(cell, date, london)
            expected.indices.count { step ->
                val sun = app.sillylight.core.sky.sunPosition(cell.lat, cell.lon, day.middleOf(day.steps[step]))
                skylines.litPct(sun) != expected[step]
            }
        }
        assertTrue("$wrong", wrong.sum() > 20)
    }

    @Test fun `the invented garden too`() {
        val patch = (decodeOrNull(PatchReply.serializer(), fixture("patch")) as PatchReply.Ready).patch
        val expected = decodeOrNull(GardenDay.serializer(), fixture("garden-day"))!!
        val ours = LitDay(day("2026-12-25"), patch.skylines()!!)
        // The script looks at the start of each step, reads the skyline without interpolating and knows no air.
        val off = expected.litPct.indices.count { abs(expected.litPct[it] - ours.litPct[it]) > 12 }
        assertTrue("$off of 288", off <= 6)
    }

    @Test fun `sunrise and sunset are the ones in the almanac`() {
        // Royal Observatory: timeanddate.com and the US Naval Observatory give the same minutes.
        val christmas = day("2026-12-25")
        near("2026-12-25T08:05:00Z", christmas.rises)
        near("2026-12-25T15:56:00Z", christmas.sets)
        val midsummer = day("2027-06-21")
        near("2027-06-21T03:43:00Z", midsummer.rises)
        near("2027-06-21T20:21:00Z", midsummer.sets)
        near("2027-06-21T12:02:00Z", midsummer.noon)
    }

    @Test fun `a day is as long as the clocks make it`() {
        assertEquals("2027-03-20T00:00:00Z", day("2027-03-20").midnight.toString())
        assertEquals("2027-06-20T23:00:00Z", day("2027-06-21").midnight.toString())
        assertEquals("the clocks go forward", 23 * 12, day("2027-03-28").steps.size)
        assertEquals("the clocks go back", 25 * 12, day("2027-10-31").steps.size)
    }

    @Test fun `where the sun never sets there is no sunset`() {
        val far = CellPoint(78.0, 15.0)
        val summer = day("2027-06-21", far, LocalTimes("Arctic/Longyearbyen"))
        assertNull(summer.rises)
        assertNull(summer.sets)
        assertEquals(summer.midnight, summer.dawn)
        assertTrue(summer.dusk > summer.dawn)
        val winter = day("2026-12-25", far, LocalTimes("Arctic/Longyearbyen"))
        assertNull(winter.rises)
        assertTrue(winter.dusk > winter.dawn)
    }

    @Test fun `the turns of a day come in order and match the server's windows`() {
        val march = decodeOrNull(GardenDay.serializer(), fixture("greenwich-march"))!!
        val lit = LitDay(day("2027-03-20"), Greenwich.patch.skylines()!!)
        assertEquals(march.windows.map { it.from }, lit.turns.filter { it.kind == Turn.Kind.SunReaches }.map { it.at })
        assertEquals(march.windows.map { it.to }, lit.turns.filter { it.kind == Turn.Kind.SunLeaves }.map { it.at })
        assertEquals(Turn.Kind.SunRises, lit.turns.first().kind)
        assertEquals(Turn.Kind.SunSets, lit.turns.last().kind)
        assertEquals(lit.turns.sortedBy { it.at }, lit.turns)
        assertEquals(march.windows.sumOf { (it.to - it.from).inWholeMinutes }, lit.litMinutes.toLong())
        assertEquals(march.litPct[13 * 12 + 3], lit.litPct(Instant.parse("2027-03-20T13:17:00Z")))
        assertEquals("before the day began", 0, lit.litPct(lit.day.midnight - 1.minutes * 60))
    }

    @Test fun `the longest and the shortest day are the ones in the calendar`() {
        val today = LocalDate.parse("2026-12-25")
        assertEquals(LocalDate.parse("2027-06-21"), nextSolstice(today, cell, highest = true))
        assertEquals(LocalDate.parse("2027-12-22"), nextSolstice(today, cell, highest = false))
        assertEquals("today counts", LocalDate.parse("2027-06-21"), nextSolstice(LocalDate.parse("2027-06-21"), cell, highest = true))
        assertEquals("south of the equator", LocalDate.parse("2027-12-22"), nextSolstice(today, CellPoint(-37.8, 145.0), highest = true))
    }

    @Test fun `the air lifts a low sun and leaves a high one`() {
        fun lifted(at: String) = Instant.parse(at).let { apparentSun(cell, it).altitude - sunPosition(cell.lat, cell.lon, it).altitude }
        assertTrue(lifted("2026-12-25T08:12:00Z") in 0.35..0.55)
        assertTrue(lifted("2027-06-21T12:00:00Z") in 0.0..0.02)
        assertTrue("and never the night", abs(lifted("2026-12-25T00:00:00Z")) < 0.01)
    }

    @Test fun `stretches of sun are the server's`() {
        val expected = decodeOrNull(GardenDay.serializer(), fixture("greenwich-march"))!!
        val lit = LitDay(day("2027-03-20"), Greenwich.patch.skylines()!!)
        assertEquals(expected.windows, lit.windows)
        assertEquals(lit.litMinutes.toLong(), lit.windows.sumOf { (it.to - it.from).inWholeMinutes })
    }

    @Test fun `a patch whose skylines are damaged cannot be drawn, and that is no crash`() {
        val whole = fixture("greenwich-patch")
        assertNotNull(decodeOrNull(PatchReply.serializer(), whole).let { (it as PatchReply.Ready).patch.skylines() })
        for (damaged in listOf("", "AAAA", "not base64")) {
            val text = whole.replaceFirst(Regex("\"skyline\": ?\"[^\"]*\""), "\"skyline\": \"$damaged\"")
            assertNull(damaged, decodeOrNull(PatchReply.serializer(), text).let { (it as PatchReply.Ready).patch.skylines() })
        }
    }

    @Test fun `a finger feels what it passes, in either direction and once`() {
        val lit = LitDay(day("2027-03-20"), Greenwich.patch.skylines()!!)
        val (first, second) = lit.turns
        val between = first.at + (second.at - first.at) / 2
        assertEquals(listOf(first), lit.passed(lit.day.dawn, between))
        assertEquals(listOf(first), lit.passed(between, lit.day.dawn))
        assertEquals("not again where it stopped", emptyList<Turn>(), lit.passed(first.at, between))
        assertEquals(lit.turns, lit.passed(lit.day.dawn, lit.day.dusk))
    }

    @Test fun `the best hour is lit, still to come and has a forecast`() {
        val garden = decodeOrNull(GardenDay.serializer(), fixture("garden-day"))!!
        fun best(now: String) = garden.bestHour(Instant.parse(now))?.let { it.at to it.clearPct }
        assertEquals(Instant.parse("2026-12-25T09:00:00Z") to 60, best("2026-12-25T09:12:00Z"))
        assertEquals(Instant.parse("2026-12-25T10:00:00Z") to 52, best("2026-12-25T10:00:00Z"))
        assertNull("the sun has gone", best("2026-12-25T13:00:00Z"))
        assertNull("no cloud forecast", garden.copy(hours = garden.hours.map { it.copy(clearPct = null) }).bestHour(garden.from))
    }
}
