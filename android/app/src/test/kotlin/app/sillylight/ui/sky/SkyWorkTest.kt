package app.sillylight.ui.sky

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onRoot
import app.sillylight.ui.FIXTURE_SKY
import app.sillylight.ui.PHONE
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Painting the sky is the dearest thing on the screen. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class SkyWorkTest {
    @get:Rule val compose = createComposeRule()

    @Test fun `a sheet that slides over it does not have it painted again at every step`() {
        var visible by mutableFloatStateOf(1f)
        var painted = 0
        compose.setContent {
            SkyBackground({ FIXTURE_SKY }, { painted++; 0.4f }, Modifier.fillMaxSize(), visible = { visible }, moving = { false })
        }
        compose.onRoot().captureToImage()
        painted = 0
        for (step in 1..40) {
            visible = 1f - step / 40f
            compose.waitForIdle()
            compose.onRoot().captureToImage()
        }
        assertTrue("$painted times", painted in 1..8)
    }
}
