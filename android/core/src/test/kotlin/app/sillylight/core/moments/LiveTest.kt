package app.sillylight.core.moments

import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Hour
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Mood
import app.sillylight.core.api.Window
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import app.sillylight.core.sky.Rgb
import app.sillylight.core.store.Copy
import app.sillylight.core.time.LocalTimes
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LiveTest {
    private val two = Instant.parse("2026-12-25T14:00:00Z")

    private fun moment(id: String, from: Instant, hours: Int = 4) =
        decodeOrNull(Moment.serializer(), fixture("moment"))!!.copy(id = id, window = Window(from, from + hours.hours))

    private fun live(now: Instant, vararg moments: Moment, stopped: Set<String> = emptySet()) =
        liveMoment(moments.toList(), stopped(stopped), now)?.id

    private fun stopped(ids: Set<String>) = Following(ids.associateWith { Followed(liveStopped = true) })

    @Test fun `from an hour before it begins until it ends`() {
        val barbecue = moment("a", two)
        assertNull(live(two - 61.minutes, barbecue))
        assertEquals("a", live(two - 60.minutes, barbecue))
        assertEquals("a", live(two + 239.minutes, barbecue))
        assertNull(live(two + 240.minutes, barbecue))
    }

    @Test fun `of two the one that began last, and one to come waits its turn`() {
        val festival = moment("festival", two, hours = 10)
        val band = moment("band", two + 2.hours, hours = 1)
        assertEquals("festival", live(two + 90.minutes, festival, band))
        assertEquals("band", live(two + 2.hours, band, festival))
        assertEquals("festival", live(two + 3.hours, festival, band))
        assertEquals("the one that begins first", "festival", live(two - 30.minutes, moment("b", two + 10.minutes), festival))
        assertEquals("the same hours, in any order", live(two, moment("a", two), moment("b", two)), live(two, moment("b", two), moment("a", two)))
    }

    @Test fun `sent away is gone, and nothing takes its place until it is over`() {
        val festival = moment("festival", two, hours = 10)
        val band = moment("band", two + 2.hours, hours = 1)
        assertNull(live(two + 2.hours, festival, band, stopped = setOf("band")))
        assertEquals("festival", live(two + 3.hours, festival, band, stopped = setOf("band")))
        assertNull(live(two + 3.hours, festival, band, stopped = setOf("band", "festival")))
    }

    @Test fun `when to come back`() {
        val festival = moment("festival", two, hours = 10)
        val band = moment("band", two + 2.hours, hours = 1)
        fun next(now: Instant, vararg ids: String) = nextLive(listOf(band, festival), stopped(ids.toSet()), now)
        assertEquals(two - 1.hours, next(two - 9.hours))
        assertEquals("when the band is over", two + 3.hours, next(two + 2.hours, "band"))
        assertNull(next(two, "band", "festival"))
        assertNull(next(two + 10.hours))
    }

    /** With one chance after another from [from] on. */
    private fun forecast(from: Instant, vararg chances: Int?) = decodeOrNull(Forecast.serializer(), fixture("forecast"))!!.copy(
        validUntil = from + 48.hours, hours = chances.mapIndexed { n, chance -> Hour(from + n.hours, rainPct = chance) },
    )

    private fun Forecast.says(window: Window, now: Instant, at: Instant = now, plain: Boolean = false) = Copy(this, at).forLive(window, now, plain)

    private fun bar(from: Instant, now: Instant, vararg chances: Int?) =
        forecast(from, *chances).says(Window(from, from + chances.size.hours), now)!!.bar.map { it.hours to it.rain }

    @Test fun `the bar has the hours of the moment, and those that passed say nothing`() {
        assertEquals(listOf(1 to 0, 1 to 1, 1 to 2, 1 to 3), bar(two, two - 30.minutes, 20, 25, 70, 75))
        assertEquals("neighbours that look the same are one", listOf(2 to 0, 2 to 3), bar(two, two, 5, 20, 80, 95))
        assertEquals("the hour that we are in still counts", listOf(1 to null, 1 to 1, 2 to 3), bar(two, two + 119.minutes, 5, 25, 80, 95))
        assertEquals(listOf(2 to null, 2 to 3), bar(two, two + 2.hours, null, null, 80, 95))
    }

    @Test fun `with a gap in the hours to come there is no bar`() {
        assertEquals(emptyList<Any>(), bar(two, two, 5, null, 80, 95))
        val short = forecast(two, 5, 5)
        assertEquals(emptyList<Stretch>(), short.says(Window(two, two + 3.hours), two)!!.bar)
        assertEquals("Dry until about 5pm, then rain.", short.says(Window(two, two + 3.hours), two, plain = true)!!.sentence)
    }

    /** Android draws at most ten. */
    @Test fun `a long day that changes every hour shares its higher chances`() {
        val restless = Array<Int?>(24) { if (it % 2 == 0) 5 else 40 }
        assertEquals(listOf(24 to 1), bar(two, two, *restless))
        val steps = bar(two, two + 1.hours, *Array<Int?>(24) { it % 4 * 30 })
        assertTrue("$steps", steps.size <= 10)
        assertEquals(24, steps.sumOf { it.first })
        assertEquals(1 to null, steps.first())
    }

    @Test fun `over midnight and when the clocks change it has the hours that really pass`() {
        val london = LocalTimes("Europe/London")
        val back = DayAndHours(LocalDate(2026, 10, 24), 22, 27).window(london)
        assertEquals(listOf(6 to 0), forecast(back.from, 5, 5, 5, 5, 5, 5).says(back, back.from)!!.bar.map { it.hours to it.rain })
        val forward = DayAndHours(LocalDate(2027, 3, 27), 22, 27).window(london)
        assertEquals(listOf(4 to 0), forecast(forward.from, 5, 5, 5, 5).says(forward, forward.from)!!.bar.map { it.hours to it.rain })
        assertEquals("night", live(back.from + 5.hours, moment("night", back.from).copy(window = back)))
    }

    @Test fun `in their voice, but no jokes when it is serious or old`() {
        val window = Window(two, two + 4.hours)
        val said = forecast(two, 5, 5, 5, 5)
        val (witty, plain) = said.headline.text to said.headline.plain
        assertEquals(witty, said.says(window, two)!!.sentence)
        assertEquals(plain, said.says(window, two, plain = true)!!.sentence)
        assertEquals(plain, said.copy(mood = Mood.Plain).says(window, two)!!.sentence)
        assertEquals(plain, said.says(window, two, at = two - 1.hours)!!.sentence)
        for (hazard in listOf(said.copy(mood = Mood.Hazard), said.copy(officialFirst = true))) {
            val says = hazard.says(window, two)!!
            assertEquals(plain, says.sentence)
            assertEquals(emptyList<Stretch>(), says.bar)
            assertEquals("https://weather.metoffice.gov.uk/warnings-and-advice/uk-warnings", says.officialUrl)
        }
        assertNull(said.says(window, two)!!.officialUrl)
    }

    @Test fun `it goes when the moment ends, when its words expire or when it is three hours old`() {
        val window = Window(two, two + 4.hours)
        val said = forecast(two, 5, 5, 5, 5)
        assertEquals(two + 3.hours, said.says(window, two)!!.until)
        assertEquals(two + 4.hours, said.says(window, two + 2.hours)!!.until)
        val short = said.copy(validUntil = two + 1.hours)
        assertTrue(short.says(window, two)!!.until - (two + 1.hours) in 1.minutes / 60_000..1.minutes)
        assertNotNull(short.says(window, two + 1.hours))
        assertNull(short.says(window, two + 61.minutes))
        assertNotNull(said.says(window, two + 179.minutes, at = two))
        assertNull(said.says(window, two + 180.minutes, at = two))
        assertNull(said.says(window, two + 4.hours))
    }

    /** 3 is what Android asks of the bar against its ground, or it picks another colour. */
    @Test fun `the bar can be read without seeing colours, on both grounds`() {
        for ((dark, ground) in listOf(false to Rgb.White, true to Rgb.srgb(0x1F1F1F))) {
            val steps = (0..3).map { liveColour(it, dark) }
            for ((likelier, less) in steps.drop(1).zip(steps)) {
                assertTrue(likelier.luminance < less.luminance)
                assertTrue("${less.contrastWith(likelier)}", less.contrastWith(likelier) >= 1.3)
            }
            for (colour in steps + liveColour(null, dark)) assertTrue("${ground.contrastWith(colour)}", ground.contrastWith(colour) >= 3.0)
        }
    }
}
