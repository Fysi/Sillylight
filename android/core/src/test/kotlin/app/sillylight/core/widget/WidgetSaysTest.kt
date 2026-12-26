package app.sillylight.core.widget

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Mood
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import app.sillylight.core.store.Copy
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The fixtures are from 09:12 and valid until 16:00. */
class WidgetSaysTest {
    private val forecast = decodeOrNull(Forecast.serializer(), fixture("forecast"))!!
    private val now = FIXTURE_NOW

    private fun says(at: Instant = now, forecast: Forecast = this.forecast, plainWords: Boolean = false) =
        Copy(forecast, now).forWidget(at, plainWords)

    @Test fun `it speaks about the hour the clock is in`() {
        val first = says()!!
        assertEquals(listOf(forecast.headline.text, 2, 10), listOf(first.sentence, first.tempC, first.rainPct))
        assertEquals("the copy is as old as it was", now, first.at)
        assertEquals(6, says(now + 170.minutes)!!.tempC)
    }

    @Test fun `it says nothing about a copy that is too old`() {
        assertNotNull(says(now + 3.hours - 1.seconds))
        assertNull(says(now + 3.hours))
        val short = forecast.copy(validUntil = now + 1.hours)
        assertNotNull(says(now + 1.hours, short))
        assertNull(says(now + 1.hours + 1.seconds, short))
    }

    @Test fun `it says nothing about an hour it has no numbers for`() {
        assertNull(says(forecast = forecast.copy(hours = forecast.hours.drop(1))))
        assertNull(says(forecast = forecast.copy(hours = emptyList())))
        val unknown = says(forecast = forecast.copy(hours = forecast.hours.map { it.copy(tempC = null, rainPct = null) }))!!
        assertEquals("missing is not zero", listOf(null, null), listOf(unknown.tempC, unknown.rainPct))
    }

    @Test fun `it tells no jokes in a serious hour, to somebody who does not want them, or when it has not looked for an hour`() {
        assertEquals(forecast.headline.plain, says(plainWords = true)!!.sentence)
        for (mood in Mood.entries - Mood.Witty) assertEquals("$mood", forecast.headline.plain, says(forecast = forecast.copy(mood = mood))!!.sentence)
        assertEquals(forecast.headline.text, says(now + 59.minutes)!!.sentence)
        assertEquals(forecast.headline.plain, says(now + 1.hours)!!.sentence)
    }

    @Test fun `it quotes a warning until it ends, and not from a check that is old`() {
        val warnings = forecast.warnings.copy(status = WarningStatus.Active, active = listOf("Yellow warning of wind"), activeUntil = now + 20.minutes)
        val warned = forecast.copy(warnings = warnings)
        assertEquals("Yellow warning of wind", says(forecast = warned)!!.warning)
        assertNull(says(now + 20.minutes, warned)!!.warning)
        assertEquals("then it says something else", now + 20.minutes, says(forecast = warned)!!.until)
        val long = warned.copy(warnings = warnings.copy(activeUntil = now + 1.days))
        assertNotNull(says(now + 59.minutes, long)!!.warning)
        assertNull(says(now + 60.minutes, long)!!.warning)
    }

    @Test fun `it is severe with a warning in force, or when the official page goes first`() {
        assertFalse(says()!!.isSevere)
        assertFalse("a breezy day", says(forecast = forecast.copy(mood = Mood.Hazard))!!.isSevere)
        assertTrue(says(forecast = forecast.copy(mood = Mood.Hazard, officialFirst = true))!!.isSevere)
        val warned = forecast.copy(warnings = forecast.warnings.copy(status = WarningStatus.Active, active = listOf("Yellow warning of wind"), activeUntil = now + 20.minutes))
        assertTrue(says(forecast = warned)!!.isSevere)
        assertFalse(says(now + 20.minutes, warned)!!.isSevere)
        assertTrue("the last good check counts until the warning ends", says(forecast = warned.copy(warnings = warned.warnings.copy(status = WarningStatus.Stale)))!!.isSevere)
    }

    @Test fun `it knows when it will be out of date`() {
        val ten = Instant.parse("2026-12-25T10:00:00Z")
        assertEquals("a new hour", ten, says()!!.until)
        assertEquals("no more jokes", now + 1.hours, says(ten)!!.until)
        assertEquals("a new hour", ten + 1.hours, says(now + 1.hours)!!.until)
        assertEquals("too old", now + 3.hours, says(Instant.parse("2026-12-25T12:00:00Z"))!!.until)
        assertEquals("the sentence runs out", now + 5.minutes + 1.milliseconds, says(forecast = forecast.copy(validUntil = now + 5.minutes))!!.until)
    }
}
