package app.sillylight.core.now

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Hour
import app.sillylight.core.api.LiveSky
import app.sillylight.core.api.Range
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import app.sillylight.core.sky.skyState
import kotlin.math.abs
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DayLineTest {
    private val forecast = decodeOrNull(Forecast.serializer(), fixture("forecast"))!!
    private val live = LiveSky(cloudPct = 40.0, rainMmH = 0.0, snowPct = 0, windMs = 3.0, windFromDeg = 180.0, visibilityM = 14_000.0)

    private fun line(now: Instant = FIXTURE_NOW, live: LiveSky? = this.live, hours: List<Hour> = forecast.hours) =
        DayLine.of(forecast.copy(hours = hours), now, live)!!

    private fun flat(value: Double) = Range(value, value, value, value, value)
    private fun at(text: String) = Instant.parse(text)

    @Test fun `it goes from this hour to the end of tomorrow`() {
        val line = line()
        assertEquals(at("2026-12-25T09:00:00Z"), line.from)
        assertEquals(at("2026-12-27T00:00:00Z"), line.to)
        assertEquals("never less than the next 24 hours", 25, line(at("2026-12-25T23:59:00Z")).stops.size)
        assertEquals(48, line(at("2026-12-26T00:00:00Z")).stops.size)
    }

    @Test fun `it stops where the forecast stops`() {
        val line = line(at("2026-12-29T20:30:00Z"))
        assertEquals(forecast.hours.last().at + 1.hours, line.to)
        assertNull(DayLine.of(forecast, forecast.hours.last().at + 2.hours, live))
        assertNull("the hour we are in is missing", DayLine.of(forecast, FIXTURE_NOW - 3.hours, live))
    }

    @Test fun `each place on it is a time, and the other way round`() {
        val line = line()
        for (minutes in 0 until 38 * 60 step 7) {
            val time = FIXTURE_NOW + minutes.minutes
            assertTrue("$time", (line.time(line.fraction(time)) - time).absoluteValue < 10.seconds)
        }
        assertEquals("nothing is left to say about the past", FIXTURE_NOW, line.time(0f))
        assertEquals("the end belongs to the last hour", line.stops.lastIndex, line.stop(line.time(1f)))
    }

    @Test fun `buttons stop at now and at every full hour`() {
        val line = line()
        assertEquals(listOf(FIXTURE_NOW, at("2026-12-25T10:00:00Z"), at("2026-12-25T11:00:00Z")), line.stops.take(3))
        assertEquals(39, line.stops.size)
        for ((n, stop) in line.stops.withIndex()) assertEquals(n, line.stop(stop))
        assertEquals("the hour that has begun", forecast.hours[0], line.hour(at("2026-12-25T09:59:59Z")))
        assertEquals(forecast.hours[1], line.hour(at("2026-12-25T10:00:00Z")))
    }

    @Test fun `an hour that is missing stays missing`() {
        val gap = at("2026-12-25T12:00:00Z")
        val line = line(hours = forecast.hours.filter { it.at != gap })
        assertNull(line.hour(gap + 20.minutes))
        assertEquals(39, line.stops.size)
        assertEquals("the weather before it says nothing about it", null, line.sky(gap + 20.minutes).cloudCover)
        assertEquals("but the sun is known", -1.0, compareValues(-20.0, line.sky(gap).sun.altitude).toDouble(), 0.0)
    }

    @Test fun `letting go shows the same sky as before touching it`() {
        assertEquals(skyState(forecast.cell, FIXTURE_NOW, live), line().sky(FIXTURE_NOW))
    }

    @Test fun `without a live sky, now is drawn from this hour's numbers`() {
        val hours = listOf(20.0, 60.0).mapIndexed { n, cloud -> Hour(FIXTURE_NOW - 12.minutes + n.hours, cloudPct = flat(cloud)) }
        assertEquals(0.28, line(live = null, hours = hours).sky(FIXTURE_NOW).cloudCover!!, 1e-9)
    }

    @Test fun `the sky for a later hour has that hour's numbers and the sun of that time`() {
        val hour = at("2026-12-26T13:00:00Z")
        val sky = line().sky(hour)
        val numbers = forecast.hours.single { it.at == hour }
        assertEquals(numbers.cloudPct!!.p50 / 100, sky.cloudCover!!, 1e-9)
        assertEquals(numbers.windMs!!.p50, sky.windMs!!, 1e-9)
        assertEquals("afternoon", 194.0, sky.sun.azimuth, 2.0)
    }

    @Test fun `it flows, without a jump anywhere`() {
        val line = line()
        var before = line.sky(line.now)
        for (seconds in 0 until 38 * 3600 step 60) {
            val sky = line.sky(line.now + seconds.seconds)
            assertTrue("cloud at $seconds", abs(sky.cloudCover!! - before.cloudCover!!) < 0.03)
            assertTrue("rain at $seconds", abs(sky.rainMmPerHour!! - before.rainMmPerHour!!) < 0.03)
            assertTrue("sun at $seconds", abs(sky.sun.altitude - before.sun.altitude) < 0.3)
            before = sky
        }
    }

    @Test fun `rain is only drawn when it is likelier than not`() {
        assertEquals(0.0, DayLine.drawnRain(45), 0.0)
        assertEquals("what counts as rain", 0.2, DayLine.drawnRain(50), 0.0)
        assertTrue(DayLine.drawnRain(95) in 0.9..1.0)
    }

    @Test fun `rain turns to snow without both or neither falling`() {
        val hours = listOf(20, 80).mapIndexed { n, snow -> Hour(line().from + n.hours, rainPct = 90, snowPct = snow, cloudPct = flat(100.0)) }
        val half = line(live = null, hours = hours).sky(hours[0].at + 30.minutes)
        assertEquals(0.5, half.snow, 1e-9)
        assertTrue(half.rainMmPerHour!! > 0.5)
    }

    @Test fun `summer time makes a day of 23 hours`() {
        val now = at("2027-03-27T12:10:00Z")
        val hours = List(60) { Hour(at("2027-03-27T12:00:00Z") + it.hours) }
        assertEquals(at("2027-03-28T23:00:00Z"), line(now, hours = hours).to)
        assertEquals(35, line(now, hours = hours).stops.size)
    }

    @Test fun `an old copy still has a line while it has hours`() {
        val later = FIXTURE_NOW + 3.days
        assertEquals(later - 12.minutes, line(later, live = null).from)
    }
}
