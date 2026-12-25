package app.sillylight.ui.moments

import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import app.sillylight.core.api.SkyStep
import app.sillylight.core.api.Versions
import app.sillylight.core.api.Window
import kotlin.random.Random
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import org.junit.Assert.assertEquals

/** Invented versions of a day that begins at [from]. The higher [gloom], 0 to 1, the more of them are wet. */
fun invented(count: Int, steps: Int, from: Instant, gloom: Double, stepH: Int = 1, seed: Int = 1): Versions {
    val random = Random(seed)
    val skies = List(count) { n ->
        // From one that is wet all day to one that is dry all day, with weather that lasts a while.
        var wetness = (gloom * 2 - n / count.toDouble()).coerceIn(0.0, 1.0)
        val begins = wetness
        List(steps) {
            wetness = (wetness + (random.nextDouble() - 0.5) * 0.35 * begins).coerceIn(0.0, 1.0)
            SkyStep.entries[(wetness * 3.99).toInt()]
        }
    }.sortedByDescending { sky -> sky.sumOf { it.ordinal * it.ordinal } }
    return Versions(null, Window(from, from + (steps * stepH).hours), stepH, skies.count { sky -> sky.all { it == SkyStep.Dry } }, count, skies)
}

/** Counts what it feels. */
class Hand : HapticFeedback {
    var ticks = 0
        private set

    override fun performHapticFeedback(hapticFeedbackType: HapticFeedbackType) {
        assertEquals(HapticFeedbackType.SegmentTick, hapticFeedbackType)
        ticks++
    }
}

/** Small skies are painted on another thread, which the test's clock knows nothing about. Only for pictures. */
fun ComposeContentTestRule.letThemPaint() = repeat(10) {
    waitForIdle()
    Thread.sleep(30)
}
