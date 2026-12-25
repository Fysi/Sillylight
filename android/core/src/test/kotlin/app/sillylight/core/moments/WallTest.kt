package app.sillylight.core.moments

import app.sillylight.core.api.Moment
import app.sillylight.core.api.SkyStep
import app.sillylight.core.api.SkyStep.Damp
import app.sillylight.core.api.SkyStep.Dry
import app.sillylight.core.api.SkyStep.Unknown
import app.sillylight.core.api.SkyStep.Washout
import app.sillylight.core.api.SkyStep.Wet
import app.sillylight.core.api.Versions
import app.sillylight.core.api.Window
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WallTest {
    private val from = Instant.parse("2027-01-01T06:00:00Z")
    private fun versions(vararg skies: SmallSky, stepH: Int = 6) = Versions(
        covers = Window(from, from + (skies[0].size * stepH).hours), stepH = stepH, dry = 0, of = skies.size, skies = skies.toList(),
    )

    @Test fun `a version is remembered for its worst hours`() {
        assertEquals(Wet, listOf(Dry, Wet, Damp).worst)
        assertEquals(Dry, listOf(Dry, Dry).worst)
        assertEquals("nobody knows that it stays dry", Unknown, listOf(Dry, Unknown).worst)
        assertEquals("but it is wet whatever the hole hides", Damp, listOf(Damp, Unknown).worst)
        assertEquals(Unknown, emptyList<SkyStep>().worst)
    }

    @Test fun `the tally agrees with the server's count`() {
        val versions = decodeOrNull(Moment.serializer(), fixture("moment"))!!.versions!!
        val tally = versions.tally()
        assertEquals(versions.dry, tally.toMap()[Dry])
        assertEquals(versions.of, tally.sumOf { it.second })
        assertEquals("glorious first", tally.map { it.first }.sorted(), tally.map { it.first })
    }

    @Test fun `no wall is hung from rows that do not match`() {
        assertEquals(2, versions(listOf(Dry, Wet), listOf(Dry, Dry)).steps)
        assertNull(versions(listOf(Dry, Wet), listOf(Dry)).steps)
        assertNull(versions(listOf()).steps)
        assertNull(versions(listOf(Dry)).copy(of = 0, skies = emptyList()).steps)
    }

    /** The sentences are the server's, from `locale-en-gb`. */
    @Test fun `the count is found wherever the server puts it, so that it can be set larger`() {
        fun large(of: Int, sentence: String) = versions(listOf(Dry)).copy(of = of).countIn(sentence)?.let(sentence::substring)
        assertEquals("13 of 18", large(18, "13 of 18 versions stay dry."))
        assertEquals("None of the 133", large(133, "None of the 133 versions stay dry from midday to 6pm on Saturday."))
        assertEquals("All 18", large(18, "All 18 versions stay dry from midday to 6pm on Saturday."))
        assertEquals("9 of 18", large(18, "Too close to call: 9 of 18 versions stay dry."))
        assertEquals("17 of 18", large(18, "The forecast has settled on dry: 17 of 18 versions agree. We have stopped pacing."))
        assertEquals("all 18", large(18, "The forecast has settled on rain: all 18 versions agree."))
        assertNull(large(2, "Both versions stay dry from midday to 6pm on Saturday."))
        assertNull("not part of another number", large(18, "In 2018 it rained."))
        assertNull("a date is not a count", large(18, "On 18 January it could be dry or wet."))
        assertNull("it would tear a sentence apart", large(18, "It rains in 5 of 18 versions."))
    }

    @Test fun `hours with the same weather are one spell`() {
        fun at(hour: Int) = from + hour.hours
        assertEquals(
            listOf(Spell(Window(at(0), at(2)), Dry), Spell(Window(at(2), at(3)), Wet), Spell(Window(at(3), at(4)), Dry)),
            versions(listOf(Dry, Dry, Wet, Dry), stepH = 1).spells(0),
        )
        assertEquals(listOf(Spell(Window(at(0), at(12)), Damp)), versions(listOf(Dry, Dry), listOf(Damp, Damp)).spells(1))
    }

    @Test fun `every sky on the old wall goes to one place on the new one`() {
        val dry = listOf(Dry, Dry)
        val wet = listOf(Wet, Wet)
        val damp = listOf(Dry, Damp)
        assertEquals("nothing changed", listOf(0, 1, 2), placesBefore(listOf(wet, damp, dry), listOf(wet, damp, dry)))
        assertEquals("the wet one slides", listOf(1, 0, 2), placesBefore(listOf(wet, damp, dry), listOf(damp, wet, dry)))
        assertEquals("the damp one dries up and nobody else moves", listOf(0, 1, 2), placesBefore(listOf(wet, damp, dry), listOf(wet, dry, dry)))
        assertEquals("two arrive", listOf(0, null, null, 1), placesBefore(listOf(wet, dry), listOf(wet, damp, damp, dry)))
        assertEquals("one leaves", listOf(1), placesBefore(listOf(wet, dry), listOf(dry)))
    }

    @Test fun `walls of every size fit, and are as big as they can be`() {
        for (width in listOf(280f, 371f, 600f)) for (count in listOf(1, 2, 18, 51, 133)) for (steps in listOf(1, 2, 4, 12, 24)) {
            val what = "$count skies of $steps steps in $width"
            val grid = wallGrid(count, steps, width, tallest = 440f)
            assertTrue(what, grid.columns * grid.rows >= count && grid.columns * (grid.rows - 1) < count)
            assertEquals(what, width, grid.left(grid.columns - 1) + grid.skyWidth, 0.01f)
            assertTrue("$what: a step can be seen in $grid", grid.skyWidth / steps >= 4.5f && grid.skyWidth >= 22f)
            assertEquals(what, count - 1, grid.nearest(width * 2, grid.height * 2, count))
            for (place in 0 until count) assertEquals(what, place, grid.nearest(grid.left(place) + 1, grid.top(place) + 1, count))
        }
        assertEquals("all of the real ones on one phone screen", true, wallGrid(133, 2, 371f, 440f).height <= 440f)
        assertEquals("a full last row", 0, 18 % wallGrid(18, 2, 371f, 440f).columns)
    }
}
