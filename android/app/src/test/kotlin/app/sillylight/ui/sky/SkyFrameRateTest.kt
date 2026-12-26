package app.sillylight.ui.sky

import android.graphics.RenderNode
import android.view.View
import android.view.ViewGroup
import androidx.activity.ComponentActivity
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.unit.dp
import app.sillylight.ui.FIXTURE_SKY
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.GraphicsMode

/** What Compose tells Android about the speed that it needs, frame by frame. Android takes the fastest of the wishes. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SkyFrameRateTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private var moving by mutableStateOf(true)
    private val scroll = ScrollState(0)

    @Before fun aSkyWithAList() {
        compose.mainClock.autoAdvance = false
        compose.setContent {
            Box {
                SkyBackground({ FIXTURE_SKY }, { 0.4f }, moving = { moving })
                Column(Modifier.size(100.dp).verticalScroll(scroll)) { Spacer(Modifier.size(100.dp, 1000.dp)) }
            }
        }
        wishes()
    }

    /** Compose has one view for wishes in frames a second, and one in it for "fast", which is a number below zero. */
    private fun wishes(before: () -> Unit = {}): Set<Float> {
        val content = compose.activity.findViewById<ViewGroup>(android.R.id.content).getChildAt(0) as ViewGroup
        val owner = content.getChildAt(0) as ViewGroup
        val paper = RenderNode("paper").apply { setPosition(0, 0, 500, 500) } // Drawn as on a phone: only what changed.
        return List(8) {
            compose.runOnUiThread {
                before()
                Snapshot.sendApplyNotifications()
            }
            compose.mainClock.advanceTimeByFrame()
            compose.runOnUiThread {
                owner.draw(paper.beginRecording())
                paper.endRecording()
                listOf<View>(owner, owner.getChildAt(0)).map { it.requestedFrameRate }
            }
        }.flatten().filterNot(Float::isNaN).toSet()
    }

    @Test fun `a sky that moves asks for thirty`() = assertEquals(setOf(30f), wishes())

    @Test fun `a scroll over it is still fast`() =
        assertTrue(View.REQUESTED_FRAME_RATE_CATEGORY_HIGH in wishes { scroll.dispatchRawDelta(5f) })

    @Test fun `a sky that stands still asks for nothing`() {
        moving = false
        wishes()
        assertEquals(emptySet<Float>(), wishes())
        assertEquals(setOf(View.REQUESTED_FRAME_RATE_CATEGORY_HIGH), wishes { scroll.dispatchRawDelta(5f) })
    }
}
