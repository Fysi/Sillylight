package app.sillylight.core.wallpaper

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Hour
import app.sillylight.core.api.Range
import app.sillylight.core.api.Sky
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.skyState
import app.sillylight.core.store.Copy
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Test

/** The server saw 40% cloud, and the forecast has 90% for every hour. */
class KnownSkyTest {
    private val greenwich = CellPoint(51.48, 0.0)
    private val now = FIXTURE_NOW
    private val live = decodeOrNull(Sky.serializer(), fixture("sky"))!!
    private val forecast = decodeOrNull(Forecast.serializer(), fixture("forecast"))!!.let { fixture ->
        fixture.copy(hours = fixture.hours.map { Hour(it.at, cloudPct = Range(90.0, 90.0, 90.0, 90.0, 90.0)) })
    }

    private fun drawn(liveAt: Instant?, forecastAt: Instant?, at: Instant = now): SkyState =
        KnownSky(greenwich, liveAt?.let { Copy(live, it) }, forecastAt?.let { Copy(forecast, it) }).at(at)

    @Test fun `what the server saw just now goes first`() {
        assertEquals(skyState(greenwich, now, live.live), drawn(liveAt = now - 59.minutes, forecastAt = now))
    }

    @Test fun `an hour later it is what the forecast says about this hour`() {
        assertEquals(0.9, drawn(liveAt = now - 60.minutes, forecastAt = now).cloudCover!!, 1e-9)
        assertEquals("not rain from the live sky", null, drawn(liveAt = now - 60.minutes, forecastAt = now).rainMmPerHour)
        assertEquals(0.9, drawn(liveAt = null, forecastAt = now - 3.hours + 1.seconds).cloudCover!!, 1e-9)
    }

    @Test fun `otherwise only the time of day is known`() {
        val timeOfDay = skyState(greenwich, now, live = null)
        assertEquals("a forecast that is too old", timeOfDay, drawn(liveAt = null, forecastAt = now - 3.hours))
        assertEquals("nothing on the phone", timeOfDay, drawn(liveAt = null, forecastAt = null))
        val early = now - 2.hours
        assertEquals("a forecast without this hour", skyState(greenwich, early, live = null), drawn(null, early, early))
    }
}
