package app.sillylight.core.now

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.api.AnswerKind
import app.sillylight.core.api.Answers
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Input
import app.sillylight.core.api.Mood
import app.sillylight.core.api.Outlook
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import app.sillylight.core.load.Screen
import app.sillylight.core.time.LocalTimes
import kotlin.time.Duration
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ShownTest {
    private val forecast = decodeOrNull(Forecast.serializer(), fixture("forecast"))!!
    private val answers = decodeOrNull(Answers.serializer(), fixture("answers"))!!
    private val outlook = decodeOrNull(Outlook.serializer(), fixture("outlook"))!!

    private fun <T> copy(value: T, age: Duration = 3.minutes) = Screen.Stale(value, FIXTURE_NOW, FIXTURE_NOW + age, error = null)

    @Test fun `the screen is as serious as its most serious reply`() {
        assertEquals(Mood.Witty, mostSerious(listOf(Mood.Witty, Mood.Witty)))
        assertEquals("a mood added later", Mood.Plain, mostSerious(listOf(Mood.Witty, Mood.Unknown)))
        assertEquals(Mood.Plain, mostSerious(listOf(Mood.Plain, Mood.Witty)))
        assertEquals(Mood.Hazard, mostSerious(listOf(Mood.Plain, Mood.Hazard, Mood.Witty)))
    }

    @Test fun `the server says when the official page goes first, and without a forecast any hazard does`() {
        fun first(official: Boolean, mood: Mood) = copy(forecast.copy(officialFirst = official)).officialFirst(mood)
        assertTrue(first(true, Mood.Hazard))
        assertFalse("a breezy day", first(false, Mood.Hazard))
        val failed = Screen.Failed(ApiError.Offline)
        assertTrue(failed.officialFirst(Mood.Hazard))
        assertFalse(failed.officialFirst(Mood.Plain))
        assertFalse("nobody knows yet", Screen.Loading.officialFirst(Mood.Hazard))
    }

    @Test fun `a sentence is gone after the time it gave for itself`() {
        assertTrue(copy(forecast, forecast.validUntil - FIXTURE_NOW).stillSaid)
        assertFalse(copy(forecast, forecast.validUntil - FIXTURE_NOW + 1.minutes).stillSaid)
    }

    @Test fun `a warning is gone when it has ended`() {
        val warnings = forecast.warnings.copy(status = WarningStatus.Active, active = listOf("Yellow warning of wind"), activeUntil = FIXTURE_NOW + 2.hours)
        assertEquals(1, warnings.inForce(FIXTURE_NOW + 119.minutes).size)
        assertEquals(0, warnings.inForce(FIXTURE_NOW + 2.hours).size)
        assertEquals("nobody said when it ends", 1, warnings.copy(activeUntil = null).inForce(FIXTURE_NOW + 9.days).size)
    }

    @Test fun `an answer held back because of a hazard is not shown, nor is one whose time has passed`() {
        val all = answers.answers.map { it.kind }
        assertEquals(all, copy(answers).worthShowing().map { it.kind })
        val held = answers.copy(answers = answers.answers.map { if (it.kind == AnswerKind.Washing) it.copy(line = null, window = null) else it })
        assertEquals(all - AnswerKind.Washing, copy(held).worthShowing().map { it.kind })
        assertEquals(listOf(AnswerKind.Windscreen), copy(answers, 10.hours).worthShowing().map { it.kind })
        assertEquals("what was said yesterday", 0, copy(answers, 15.hours).worthShowing().size)
        val missing = held.copy(answers = held.answers.map { it.copy(missing = listOf(Input.Radiation)) })
        assertEquals(2, copy(missing).worthShowing().size)
    }

    @Test fun `the lowest chance there is, is not news`() {
        assertFalse(isNews(null))
        assertFalse(isNews(5))
        assertTrue(isNews(10))
    }

    @Test fun `a direction is one of eight`() {
        assertEquals(listOf(0, 0, 1, 4, 5, 7, 0), listOf(0.0, 22.4, 22.6, 180.0, 237.0, 337.0, 338.0).map(::compassPoint))
    }

    @Test fun `the days ahead begin with what is left of today and leave out days without numbers`() {
        val strips = forecast.strips(FIXTURE_NOW)
        assertEquals(LocalDate(2026, 12, 25), strips.first().date)
        assertEquals(15, strips.first().slots.size)
        assertEquals(24, strips[1].slots.size)
        assertEquals(forecast.days[1].rainPct, strips[1].rainPct)
        val empty = forecast.copy(days = forecast.days.dropLast(1) + forecast.days.last().copy(lowC = null, highC = null, rainPct = null))
        assertEquals(strips.dropLast(1), empty.strips(FIXTURE_NOW))
    }

    @Test fun `a day of snow is not called rain, and a day of both says both`() {
        /** The day's chances of rain and snow, then those of two of its hours. The rest of the hours are dry. */
        fun day(rain: Int?, snow: Int?, vararg hours: Pair<Int?, Int?>): Pair<Int?, Boolean> {
            val tomorrow = forecast.days[1].copy(rainPct = rain, snowPct = snow)
            val first = forecast.hours.indexOfFirst { it.at >= tomorrow.from }
            val changed = forecast.hours.mapIndexed { n, hour ->
                val (rainThen, snowThen) = hours.getOrNull(n - first) ?: (5 to 5)
                hour.copy(rainPct = rainThen, snowPct = snowThen)
            }
            return forecast.copy(days = listOf(tomorrow), hours = changed).strips(FIXTURE_NOW).single().let { it.snowPct to it.rains }
        }
        val onlyRain = null to true
        assertEquals("next to none", onlyRain, day(95, 5, 95 to 5))
        assertEquals("nobody knows", onlyRain, day(95, null, 95 to null))
        assertEquals("a cold spell", 95 to false, day(95, 95, 95 to 95, 90 to 80))
        assertEquals("the chance for the day is higher than that of its likeliest hour", 75 to false, day(95, 75, 75 to 75, 70 to 60))
        assertEquals("flakes that are too few to measure", 30 to false, day(20, 30, 15 to 30))
        assertEquals("much likelier to be wet than white", 60 to true, day(95, 60, 60 to 60))
        assertEquals("snow that turns to rain", 80 to true, day(95, 80, 80 to 80, 90 to 10))
        assertEquals("no chance of rain to show", 80 to false, day(null, 80, 90 to 10))
    }

    @Test fun `the outlook goes on where the forecast ends and never adds up its chances`() {
        val last = forecast.strips(FIXTURE_NOW).last().date
        val strips = outlook.strips(FIXTURE_NOW, last)
        assertEquals(LocalDate(2026, 12, 30), strips.first().date)
        val first = strips.first()
        assertEquals(4, first.slots.size)
        assertNull(first.rainPct)
        val parts = outlook.parts.filter { it.from in first.from..<first.to }
        assertEquals(parts.mapNotNull { it.rainPct }.max(), first.wettest?.rainPct)
        assertEquals(parts.mapNotNull { it.lowC }.min(), first.lowC)
        assertEquals("all of them without a forecast", LocalDate(2026, 12, 25), outlook.strips(FIXTURE_NOW, null).first().date)
    }

    /** Its parts begin at 1am then, so the first hour belongs to the evening before. */
    @Test fun `a day in summer time has no hole at its start`() {
        val summer = outlook.copy(parts = outlook.parts.map { it.copy(from = it.from + 182.days, to = it.to + 182.days) })
        val strips = summer.strips(FIXTURE_NOW + 182.days, last = null)
        assertTrue(strips.size > 10)
        for (day in strips.drop(1)) assertTrue("${day.date}", day.slots.first().from <= day.from)
    }

    @Test fun `parts of a day keep their names in summer time`() {
        val times = LocalTimes("Europe/London")
        fun names(day: String) = listOf("00", "06", "12", "18").map { times.partOfDay(Instant.parse("${day}T$it:00:00Z")) }
        assertEquals(PartOfDay.entries, names("2026-12-30"))
        assertEquals(PartOfDay.entries, names("2027-06-30"))
    }
}
