package app.sillylight.core.moments

import app.sillylight.core.api.ApiJson
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Notice
import app.sillylight.core.api.NoticeKind
import app.sillylight.core.api.Sentence
import app.sillylight.core.api.Window
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import kotlinx.datetime.TimeZoneContext
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NoticesTest {
    private val london = TimeZoneContext.System.get("Europe/London")
    private val noon = Instant.parse("2026-12-25T12:00:00Z")
    private val night = Instant.parse("2026-12-25T23:30:00Z")
    private val morning = Instant.parse("2026-12-26T07:00:00Z")

    private fun moment(id: String = "a", from: String = "2027-01-01T12:00:00Z", notices: Int = 0, nextLookAt: Instant = noon + 6.hours) =
        decodeOrNull(Moment.serializer(), fixture("moment"))!!.copy(
            id = id,
            window = Window(Instant.parse(from), Instant.parse(from) + 4.hours),
            notices = List(notices) { Notice(NoticeKind.entries[it], noon - (10 - it).hours, Sentence("$id $it", "$id $it")) },
            nextLookAt = nextLookAt,
        )

    private fun shown(vararg counts: Pair<String, Int>) = Following(counts.associate { (id, n) -> id to Followed(n) })
    private fun ToTell.words() = now.map { it.notice.line.text }

    @Test fun `only what has not been shown, oldest first`() {
        val moments = listOf(moment("a", notices = 3), moment("b", notices = 1), moment("c"))
        assertEquals(listOf("a 2", "b 0"), toTell(moments, shown("a" to 2), noon, london).words().sorted())
        val all = toTell(moments, shown("b" to 1), noon, london)
        assertEquals(listOf("a 0", "a 1", "a 2"), all.words())
        assertEquals(listOf(0, 1, 2), all.now.map { it.number })
        assertNull(all.laterAt)
        assertEquals("more were shown than there are, after a server's restore", emptyList<String>(), toTell(moments, shown("a" to 9, "b" to 1), noon, london).words())
    }

    @Test fun `at night they wait for the morning`() {
        val waiting = toTell(listOf(moment(notices = 1)), Following(), night, london)
        assertEquals(ToTell(emptyList(), morning), waiting)
        fun at(time: String) = toTell(listOf(moment(notices = 1)), Following(), Instant.parse(time), london)
        assertEquals(1, at("2026-12-25T21:59:59Z").now.size)
        assertEquals(morning, at("2026-12-25T22:00:00Z").laterAt)
        assertEquals("after midnight it is the same morning", morning, at("2026-12-26T06:59:59Z").laterAt)
        assertEquals(1, at("2026-12-26T07:00:00Z").now.size)
        assertNull("nothing to come back for", toTell(listOf(moment()), Following(), night, london).laterAt)
    }

    /** The phone's own, because that is where the person is asleep. */
    @Test fun `night is by the phone's clock`() {
        val news = toTell(listOf(moment(notices = 1)), Following(), noon, TimeZoneContext.System.get("Australia/Sydney"))
        assertEquals(Instant.parse("2026-12-25T20:00:00Z"), news.laterAt)
    }

    @Test fun `it does not wait when the morning is too late`() {
        for (from in listOf("2026-12-26T05:00:00Z", "2026-12-26T07:00:00Z")) {
            assertEquals(from, listOf("a 0"), toTell(listOf(moment(from = from, notices = 1)), Following(), night, london).words())
        }
        val both = toTell(listOf(moment("a", "2026-12-26T05:00:00Z", 1), moment("b", notices = 1)), Following(), night, london)
        assertEquals(listOf("a 0") to morning, both.words() to both.laterAt)
    }

    @Test fun `nothing is said about a moment that has begun`() {
        val begun = moment(from = "2026-12-25T12:00:00Z", notices = 3)
        assertEquals(ToTell(emptyList(), null), toTell(listOf(begun), Following(), noon, london))
    }

    @Test fun `the next look is the earliest one the server names, and never too soon`() {
        assertEquals(noon + 2.hours, nextLook(listOf(moment(nextLookAt = noon + 6.hours), moment(nextLookAt = noon + 2.hours)), noon))
        assertEquals(noon + 15.minutes, nextLook(listOf(moment(nextLookAt = noon + 3.minutes)), noon))
        assertEquals("the server is behind", noon + 15.minutes, nextLook(listOf(moment(nextLookAt = noon - 6.hours)), noon))
    }

    @Test fun `nothing to watch, nothing to do`() {
        assertNull(nextLook(emptyList(), noon))
        assertNull("it has begun", nextLook(listOf(moment(from = "2026-12-25T11:00:00Z")), noon))
    }

    @Test fun `an open screen asks when the server has looked again, and a few times if that takes longer`() {
        val moments = listOf(moment(nextLookAt = noon))
        fun asks(askedAt: Instant, now: Instant) = shouldAskAgain(moments, askedAt, now)
        assertFalse("not yet", asks(noon - 9.minutes, noon - 1.minutes))
        assertTrue(asks(noon - 9.minutes, noon))
        assertFalse("just did", asks(noon, noon + 1.minutes))
        assertTrue("the job is late", asks(noon, noon + 2.minutes))
        assertFalse("the server is in trouble, so leave it alone", asks(noon + 9.minutes, noon + 12.minutes))
        assertTrue("the phone was asleep", asks(noon - 9.minutes, noon + 5.hours))
        assertFalse("it has begun", shouldAskAgain(listOf(moment(from = "2026-12-25T12:00:00Z", nextLookAt = noon - 1.hours)), noon - 3.hours, noon))
    }

    @Test fun `what the phone remembers can be read back`() {
        val following = Following(mapOf("a" to Followed(2, moment().versions)), answeredAboutNews = true)
        assertEquals(following, ApiJson.decodeFromString(Following.serializer(), ApiJson.encodeToString(Following.serializer(), following)))
    }
}
