package app.sillylight.ui.sky

import androidx.compose.runtime.FloatState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.test.ComposeUiTestConfig
import androidx.compose.ui.test.junit4.v2.createComposeRule
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The sky costs battery for as long as it moves. */
@RunWith(RobolectricTestRunner::class)
class SkySecondsTest {
    private val motion = object : MotionDurationScale {
        override var scaleFactor by mutableFloatStateOf(1f)
    }
    @get:Rule val compose = createComposeRule(ComposeUiTestConfig(effectContext = motion))

    private lateinit var seconds: FloatState
    private var running by mutableStateOf(true)

    private fun start() {
        // Compose stops endless animations in a test that lets the clock run by itself.
        compose.mainClock.autoAdvance = false
        compose.setContent { seconds = rememberSkySeconds { running } }
        compose.mainClock.advanceTimeByFrame()
    }

    /** What the time was at each frame of the phone's screen. */
    private fun watch(frames: Int) = List(frames) {
        compose.mainClock.advanceTimeByFrame()
        seconds.floatValue
    }

    /** A change that a coroutine is waiting for, seen at once. */
    private fun change(what: () -> Unit) = compose.runOnUiThread {
        what()
        Snapshot.sendApplyNotifications()
    }

    @Test fun `it moves thirty times a second at most, and as fast as time`() {
        start()
        val seen = watch(frames = 125) // Two seconds.
        assertEquals(2f, seen.last() - seen.first(), 0.1f)
        assertTrue("${seen.distinct().size}", seen.distinct().size in 40..61)
    }

    @Test fun `it stops when nobody can see it, and goes on from there`() {
        start()
        watch(20)
        change { running = false }
        watch(3)
        val still = watch(200).distinct()
        assertEquals(1, still.size)
        change { running = true }
        assertEquals(still.single() + 0.16f, watch(12).last(), 0.07f)
    }

    @Test fun `it stands still when the phone asks for no animations`() {
        motion.scaleFactor = 0f
        start()
        assertEquals(1, watch(100).distinct().size)
        change { motion.scaleFactor = 1f }
        assertTrue("and moves again when that changes", watch(100).distinct().size > 1)
    }
}
