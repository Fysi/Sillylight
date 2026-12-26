package app.sillylight.core.wallpaper

import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.sunPosition
import app.sillylight.core.wallpaper.PhoneColours.Light
import kotlin.random.Random
import kotlin.time.Duration
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** On a phone that nobody touches, so that nothing else keeps the news back. */
class PhoneColoursTest {
    private class Told(val at: Instant, val colours: PhoneColours) {
        val seed = colours.palette.seed.toArgb() and 0xFFFFFF
        override fun toString() = "$at ${colours.light} %06x".format(seed)
    }

    /** What the phone hears from midnight to midnight, when the wallpaper looks at the sky every ten minutes. */
    private fun told(day: String, latitude: Double = 51.48, longitude: Double = 0.0, cloud: (Duration) -> Double): List<Told> {
        val midnight = Instant.parse("${day}T00:00:00Z")
        fun sky(at: Instant) = SkyState(sunPosition(latitude, longitude, at), cloud(at - midnight))
        var colours = PhoneColours(sky(midnight), midnight)
        return (10..1440 step 10).mapNotNull { minutes ->
            val at = midnight + minutes.minutes
            val next = colours.next(sky(at), at)
            if (next === colours) null else Told(at, next).also { colours = next }
        }
    }

    /** The times of civil dawn, sunrise, sunset and civil dusk are an almanac's. */
    @Test fun `a clear day has four colours, and dawn and dusk begin on time`() {
        val changes = told("2026-12-25") { 0.2 }
        assertEquals("$changes", listOf(Light.Twilight, Light.Day, Light.Twilight, Light.Night), changes.map { it.colours.light })
        val (dawn, day, dusk, night) = changes
        assertTrue("$dawn", dawn.at in Instant.parse("2026-12-25T07:26:00Z")..Instant.parse("2026-12-25T08:06:00Z"))
        assertTrue("$day", day.at < Instant.parse("2026-12-25T10:00:00Z"))
        assertTrue("$dusk", dusk.at in Instant.parse("2026-12-25T14:00:00Z")..Instant.parse("2026-12-25T15:55:00Z"))
        assertTrue("$night", night.at in Instant.parse("2026-12-25T16:35:00Z")..Instant.parse("2026-12-25T17:00:00Z"))
    }

    @Test fun `a grey day keeps its colour, and only says when it is night`() {
        val changes = told("2026-12-25") { 0.95 }
        assertEquals("$changes", listOf(Light.Day, Light.Night), changes.map { it.colours.light })
        assertEquals("$changes", 1, changes.map { it.seed }.distinct().size)
    }

    @Test fun `clouds that come and go do not make the phone go to and fro`() {
        for (day in listOf("2026-03-20", "2026-06-21", "2026-12-25")) for (seed in 1..50) {
            val clouds = Random(seed).let { chance -> List(145) { 0.3 + 0.7 * chance.nextDouble() } }
            val changes = told(day) { clouds[(it / 10.minutes).toInt()] }
            assertTrue("$day, $seed: $changes", changes.size <= 4)
            assertTrue("$day, $seed: $changes", changes.zipWithNext().all { (a, b) -> b.at - a.at >= 1.hours })
        }
    }

    @Test fun `where the sun stays low all day, the afternoon is not left in the colours of dawn`() {
        val changes = told("2026-12-25", latitude = 60.15, longitude = -1.15) { 0.2 }
        assertEquals("$changes", listOf(Light.Twilight, Light.Twilight, Light.Night), changes.map { it.colours.light })
        assertTrue("$changes", changes[0].seed != changes[1].seed)
    }

    @Test fun `not knowing the weather is not a sunset`() {
        val at = Instant.parse("2026-12-25T15:50:00Z")
        assertEquals(null, PhoneColours(SkyState(sunPosition(51.48, 0.0, at)), at).light)
    }
}
