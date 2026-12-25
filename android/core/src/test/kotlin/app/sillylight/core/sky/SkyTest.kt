package app.sillylight.core.sky

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.LiveSky
import app.sillylight.core.api.Sky
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import app.sillylight.core.load.Screen
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SkyTest {
    private val everySky = sequence {
        for (altitude in -30..62) for (cloud in listOf(null) + (0..10)) for (rain in listOf(null, 0.0, 0.5, 2.0, 8.0)) {
            for (visibility in listOf(null, 100.0, 900.0, 4000.0)) {
                yield(SkyState(SunPosition(altitude.toDouble(), 180.0), cloud?.div(10.0), rain, 5.0, visibilityM = visibility))
            }
        }
    }

    private fun clear(altitude: Double, azimuth: Double = 180.0) = SkyState(SunPosition(altitude, azimuth), 0.0, 0.0, 0.0)

    @Test fun `srgb survives a round trip`() {
        for (hex in listOf(0x000000, 0xFFFFFF, 0x3B73BE, 0x010203)) {
            assertEquals(hex, Rgb.srgb(hex).toArgb() and 0xFFFFFF)
        }
    }

    @Test fun `white text on the bare sky is readable at every hour and in every weather`() {
        val worst = everySky.map { state ->
            val palette = skyPalette(state)
            state to listOf(0.0, 0.3, TEXT_BAND).minOf { Rgb.White.contrastWith(palette.at(it)) }
        }.minBy { it.second }
        assertTrue("worst is ${worst.second} at ${worst.first}", worst.second >= 4.5)
    }

    @Test fun `every channel stays in range`() {
        for (state in everySky) with(skyPalette(state)) {
            for (c in listOf(zenith, horizon, glow, sun, seed)) {
                assertTrue("$state $c", listOf(c.red, c.green, c.blue).all { it in 0.0..1.0 })
            }
        }
    }

    @Test fun `the sky never jumps between neighbouring altitudes`() {
        for (tenths in -300..620) {
            val a = skyPalette(clear(tenths / 10.0))
            val b = skyPalette(clear((tenths + 1) / 10.0))
            assertEquals(a.horizon.luminance, b.horizon.luminance, 0.02)
        }
    }

    @Test fun `the theme seed is always one of the chosen colours`() {
        val seeds = everySky.map { skyPalette(it).seed.toArgb() and 0xFFFFFF }.toSet()
        val chosen = setOf(0x3D4FA3, 0x4A56B0, 0x9A4F86, 0xC75B39, 0xB7791F, 0x2C6FB8, 0x1668C7, 0x3F6A94)
        assertEquals(chosen, seeds)
    }

    /** The proof put the sun behind the forecast on ordinary clear mornings. */
    @Test fun `the sun stays out of the text and on the screen, all year and at any text size`() {
        val start = Instant.parse("2026-01-01T00:00:00Z")
        for (place in listOf(CellPoint(51.48, 0.0), CellPoint(60.15, -1.15))) for (hour in 0 until 365 * 24) {
            val sun = sunPosition(place.lat, place.lon, start + hour.hours)
            val moon = moon(place.lat, place.lon, start + hour.hours)
            for (textBottom in listOf(0.15, 0.33, 0.6, 0.95)) {
                val g = skyGeometry(SkyState(sun, 0.0, 0.0, 3.0, moon = moon), textBottom)
                g.moon?.let { assertTrue("$moon $textBottom", it.y - SUN_RADIUS > textBottom && it.x in 0.08..0.92) }
                assertTrue("$sun $textBottom", g.sunY - SUN_RADIUS > textBottom)
                assertTrue("$sun", g.sunX in 0.08..0.92)
                assertTrue("$sun", if (sun.altitude > 0) g.sunY < g.horizonY else g.sunY >= g.horizonY)
            }
        }
    }

    @Test fun `the sun crosses from east on the left to west on the right and is highest at noon`() {
        val (morning, noon, evening) = listOf("06", "12", "18").map {
            skyGeometry(SkyState(sunPosition(51.48, 0.0, Instant.parse("2026-06-21T$it:00:00Z")), 0.0), 0.33)
        }
        assertTrue(morning.sunX < 0.4 && evening.sunX > 0.6)
        assertEquals(0.5, noon.sunX, 0.02)
        assertTrue(noon.sunY < morning.sunY && noon.sunY < evening.sunY)
    }

    /** The proof drew missing cloud, rain and wind as a clear, dry, still day. */
    @Test fun `not knowing the weather does not look like good weather`() {
        val noon = SunPosition(30.0, 180.0)
        val unknown = skyState(CellPoint(51.48, 0.0), Instant.parse("2026-06-21T12:00:00Z"), live = null)
        assertEquals(null, unknown.cloudCover)
        val drawn = skyGeometry(SkyState(noon), 0.33)
        assertEquals("no sun", 0.0, drawn.sunlight, 0.0)
        val night = skyGeometry(SkyState(SunPosition(-40.0, 0.0), moon = Moon(30.0, 180.0, 1.0, 0.0)), 0.33)
        assertEquals("no stars", 0.0, night.night, 0.0)
        assertEquals("no moon", null, night.moon)
        assertEquals("no clouds, rain or snow", listOf(0.0, 0.0, 0.0), listOf(drawn.cloud, drawn.rain, drawn.snow))
        fun blueness(state: SkyState) = skyPalette(state).zenith.let { it.blue / it.red }
        assertTrue("washed out", blueness(SkyState(noon)) < 0.5 * blueness(SkyState(noon, cloudCover = 0.0)))
    }

    @Test fun `by day the haze over the horizon swallows a low moon`() {
        fun strength(sun: Double, moon: Double) =
            skyGeometry(SkyState(SunPosition(sun, 120.0), cloudCover = 0.0, moon = Moon(moon, 240.0, 0.9, 0.0)), 0.33).moon?.strength ?: 0.0
        assertTrue("${strength(8.0, 1.0)}", strength(8.0, 1.0) < 0.02)
        assertTrue("high up it is pale", strength(8.0, 30.0) in 0.2..0.3)
        assertEquals("at night it rises in full", 1.0, strength(-20.0, 1.0), 0.0)
    }

    @Test fun `the sky is drawn from what the server says about now`() {
        val live = decodeOrNull(Sky.serializer(), fixture("sky"))!!
        val state = skyState(CellPoint(51.48, 0.0), FIXTURE_NOW, live.live)
        assertEquals(live.sun.altitudeDeg, state.sun.altitude, 0.05)
        assertEquals(live.sun.bearingDeg, state.sun.azimuth, 0.05)
        assertEquals(0.4, state.cloudCover!!, 1e-9)
        assertEquals(3.0, state.windMs!!, 1e-9)
    }

    @Test fun `weather from hours ago is not drawn as the sky now`() {
        val sky = decodeOrNull(Sky.serializer(), fixture("sky"))!!
        fun copy(at: Instant) = Screen.Stale(sky, at, FIXTURE_NOW, error = null)
        assertEquals(sky.live, copy(FIXTURE_NOW - 40.minutes).liveAt(FIXTURE_NOW))
        assertEquals(null, copy(FIXTURE_NOW - 2.hours).liveAt(FIXTURE_NOW))
        assertEquals(null, Screen.Loading.liveAt(FIXTURE_NOW))
    }

    @Test fun `fog takes the colour out of the sky and is told from a grey day`() {
        fun horizon(visibility: Double) = skyPalette(SkyState(SunPosition(20.0, 180.0), 0.2, 0.0, 1.0, visibilityM = visibility)).horizon
        fun colour(c: Rgb) = maxOf(c.red, c.green, c.blue) / minOf(c.red, c.green, c.blue)
        val (foggy, clear) = colour(horizon(150.0)) to colour(horizon(20_000.0))
        assertTrue("$foggy against $clear", foggy - 1 < (clear - 1) / 2)
        assertEquals("clear air", 0.0, fog(14_000.0), 0.0)
        assertEquals("nobody measured it", 0.0, fog(null), 0.0)
        assertTrue("what the Met Office calls fog", fog(1000.0) > 0.4)
        assertEquals("thick", 1.0, fog(50.0), 0.0)
    }

    @Test fun `snow is drawn when it is likelier than not, and never as rain`() {
        fun geometry(live: LiveSky) = skyGeometry(skyState(CellPoint(51.48, 0.0), FIXTURE_NOW, live), 0.33)
        val snowing = geometry(LiveSky(cloudPct = 100.0, rainMmH = 1.0, snowPct = 80))
        assertTrue(snowing.snow > 0.0 && snowing.rain == 0.0)
        val raining = geometry(LiveSky(cloudPct = 100.0, rainMmH = 1.0, snowPct = 20))
        assertTrue(raining.snow == 0.0 && raining.rain > 0.0)
        assertEquals("nothing is falling", 0.0, geometry(LiveSky(cloudPct = 100.0, rainMmH = 0.0, snowPct = 80)).snow, 0.0)
    }
}
