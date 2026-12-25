package app.sillylight.ui.moments

import androidx.compose.runtime.Composable
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.ComposeUiTestConfig
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onRoot
import app.sillylight.core.api.Moments
import app.sillylight.core.api.Receipts
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import app.sillylight.ui.receipts.ReceiptsScreen
import app.sillylight.ui.receipts.ReceiptsState
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** With animations switched off everything is there at once, and nothing moves. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class StillTest {
    @get:Rule val compose = createComposeRule(
        ComposeUiTestConfig(
            effectContext = object : MotionDurationScale {
                override val scaleFactor = 0f
            },
        ),
    )

    private fun pixels() = compose.onRoot().captureToImage().asAndroidBitmap().let { picture ->
        IntArray(picture.width * picture.height).also { picture.getPixels(it, 0, picture.width, 0, 0, picture.width, picture.height) }
    }

    private fun assertStill(screen: @Composable () -> Unit) {
        compose.mainClock.autoAdvance = false
        compose.setContent { Dressed(content = screen) }
        repeat(20) {
            Thread.sleep(20) // For what is painted on another thread.
            compose.mainClock.advanceTimeByFrame()
        }
        val atOnce = pixels()
        compose.mainClock.advanceTimeBy(5_000)
        assertArrayEquals(atOnce, pixels())
        assertTrue("there is something to see", atOnce.toSet().size > 200)
    }

    @Test fun `the wall`() = fixture(Moments.serializer(), "moments").moments[0].let { moment ->
        assertStill { MomentScreen(MomentState(fresh(moment), before = invented(18, 2, moment.window.from, gloom = 0.8)), {}, {}, {}, {}) }
    }

    @Test fun `the receipt`() = fixture(Receipts.serializer(), "receipts").let { receipts ->
        assertStill { ReceiptsScreen(ReceiptsState(fresh(receipts)), {}, { _, _ -> }, {}) }
    }
}
