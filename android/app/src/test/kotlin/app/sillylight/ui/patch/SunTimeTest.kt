package app.sillylight.ui.patch

import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import app.sillylight.core.patch.Turn
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The sun under a finger. */
@RunWith(RobolectricTestRunner::class)
class SunTimeTest {
    private val felt = mutableListOf<HapticFeedbackType>()
    private val haptics = object : HapticFeedback {
        override fun performHapticFeedback(hapticFeedbackType: HapticFeedbackType) {
            felt += hapticFeedbackType
        }
    }
    private val march = Greenwich.sun("2027-03-20").lit
    private fun atDawn() = SunTime(march, march.day.dawn)

    @Test fun `it ticks when the sun rises, reaches the spot, leaves it and sets, and never else`() {
        val time = atDawn()
        repeat(800) { time.drag(1 / 800f, haptics) }
        assertTrue("${time.at}", march.day.dusk - time.at < 1.seconds)
        val expected = march.turns.map {
            if (it.kind == Turn.Kind.SunRises || it.kind == Turn.Kind.SunSets) HapticFeedbackType.SegmentTick else HapticFeedbackType.GestureThresholdActivate
        }
        assertEquals(4 * 2 + 2, expected.size)
        assertEquals(expected, felt)
    }

    @Test fun `one flick across the whole day is one tick, not ten`() {
        atDawn().drag(1f, haptics)
        assertEquals(listOf(HapticFeedbackType.GestureThresholdActivate), felt)
    }

    @Test fun `it stays between dawn and dusk`() {
        val time = atDawn()
        time.drag(-1f, haptics)
        assertEquals(march.day.dawn, time.at)
        time.drag(3f, haptics)
        assertEquals(march.day.dusk, time.at)
    }

    @Test fun `it is free under a finger, and shown to five minutes`() {
        val time = SunTime(march, march.day.noon + 3.minutes)
        time.move((march.day.noon + 7.minutes - march.day.dawn).inWholeMinutes.toFloat(), haptics)
        assertEquals(march.day.noon + 7.minutes, time.at)
        assertTrue("${time.shownAt}", (time.shownAt - march.day.midnight).inWholeMinutes % 5 == 0L && time.at - time.shownAt < 5.minutes)
    }
}
