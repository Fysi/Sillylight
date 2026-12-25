package app.sillylight.ui.patch

import android.graphics.Bitmap
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.ComposeUiTestConfig
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onRoot
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** For somebody who has switched animations off, everything is complete from the start and stands still. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class PatchWithoutAnimationsTest {
    @get:Rule val compose = createComposeRule(
        ComposeUiTestConfig(
            effectContext = object : MotionDurationScale {
                override val scaleFactor = 0f
            },
        ),
    )

    private fun picture(): Bitmap = compose.onRoot().captureToImage().asAndroidBitmap()

    /** Shows it, waits until it is painted, and fails if anything changes in the five seconds after that. */
    private fun assertStill(state: PatchState) {
        compose.mainClock.autoAdvance = false
        compose.setContent { Dressed { PatchScreen(state, OBSERVATORY, PatchDoors()) } }
        // The pictures are made on other threads, which this clock knows nothing about.
        var before = picture()
        var same = 0
        repeat(200) {
            if (same == 6) return@repeat
            Thread.sleep(50)
            compose.mainClock.advanceTimeByFrame()
            val now = picture()
            same = if (now.sameAs(before)) same + 1 else 0
            before = now
        }
        compose.mainClock.advanceTimeBy(5_000)
        assertTrue("something still moves", before.sameAs(picture()))
    }

    @Test fun `the example shows its afternoon at once`() = assertStill(PatchState.Start(null))

    @Test fun `the drawing of the scan is whole`() = assertStill(PatchState.NotCovered(replaces = false))

    @Test fun `the scan from above is lit at once`() =
        assertStill(PatchState.Placing(Greenwich.around, PatchState.More.NotNeeded, withinM = null, replaces = false))

    @Test fun `the day is there to drag, not to play`() {
        assertStill(Greenwich.march())
        compose.onNodeWithContentDescription("Play the day").assertDoesNotExist()
        compose.onNodeWithContentDescription("Time of day").assertExists()
    }
}
