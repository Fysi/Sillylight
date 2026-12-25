package app.sillylight.ui.patch

import androidx.compose.runtime.Composable
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.sillylight.Fixtures
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.GardenDay
import app.sillylight.core.api.Input
import app.sillylight.core.api.PatchReply
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Season
import app.sillylight.core.load.Screen
import app.sillylight.core.store.Garden
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.assertUsable
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import app.sillylight.ui.photograph
import app.sillylight.ui.stale
import app.sillylight.ui.texts
import java.io.File
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class PatchTest {
    @get:Rule val compose = createComposeRule()

    private val patch get() = (fixture(PatchReply.serializer(), "patch") as PatchReply.Ready).patch
    private val day get() = fixture(GardenDay.serializer(), "garden-day")
    private val pin = Pin(51.4779, -0.0015)

    @Composable
    private fun Patch(state: PatchState, onExample: () -> Unit = {}, onMakeAgain: () -> Unit = {}, onForget: () -> Unit = {}) = Dressed {
        PatchScreen(state, onExample, onRefresh = {}, onMakeAgain = onMakeAgain, onForget = onForget, onSettings = {})
    }

    // Pictures.

    @Test fun light() = picture("patch-light", PatchState.Made(patch, fresh(day)))

    @Test @Config(qualifiers = "+night") fun dark() = picture("patch-dark", PatchState.Made(patch, fresh(day)))

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `double text on the smallest phone`() = picture("patch-small-text-2x", PatchState.Made(patch, fresh(day)))

    @Test fun offline() = picture("patch-offline", PatchState.Made(patch, stale(day)))

    @Test fun none() = picture("patch-none", PatchState.None)

    @Test fun preparing() = picture("patch-preparing", PatchState.Preparing)

    @Test fun failed() = picture("patch-failed", PatchState.Failed(ApiError.Offline))

    private fun picture(name: String, state: PatchState) {
        compose.setContent { Patch(state) }
        compose.photograph(name)
        compose.assertUsable()
    }

    // What it says.

    @Test fun `what we said about another day is left out`() {
        compose.setContent { Patch(PatchState.Made(patch, stale(day, age = 1.days))) }
        for (line in day.lines) compose.onNodeWithText(line.text).assertDoesNotExist()
        compose.onNodeWithText("Updated 24 hours ago.").assertIsDisplayed()
    }

    @Test fun `a season this version does not know is said to be unknown`() {
        compose.setContent { Patch(PatchState.Made(patch, fresh(day.copy(season = Season.Unknown, missing = listOf(Input.Cloud))))) }
        val texts = compose.texts()
        assertTrue("$texts", "We cannot say how this changes through the year." in texts && "Not available: cloud." in texts)
    }

    @Test fun `an old forecast behind today's sun says its age`() {
        compose.setContent { Patch(PatchState.Made(patch, fresh(day.copy(oldestAt = Fixtures.NOW - 11.hours, calibrated = false)))) }
        val texts = compose.texts()
        assertTrue("$texts", "Oldest number in it: updated 11 hours ago." in texts && texts.any { "The usual forecast is late" in it })
    }

    @Test fun `there is always a way out`() {
        var deleted = 0
        compose.setContent { Patch(PatchState.NotCovered, onForget = { deleted++ }) }
        compose.onNodeWithText("Delete this patch").performClick()
        assertEquals(1, deleted)
    }

    // Where it comes from.

    @Test fun `choosing a pin makes a patch and keeps it on the phone`() {
        val model = PatchViewModel(app.container)
        assertEquals(PatchState.None, model.state.await("no patch") { it == PatchState.None })
        model.choose(pin)
        val made = model.state.await("a day in the garden") { (it as? PatchState.Made)?.day is Screen.Fresh } as PatchState.Made
        assertEquals(day, (made.day as Screen.Fresh).value)
        assertNotNull(app.container.whereabouts.value.value.garden?.patch)
        assertEquals(listOf("POST /v1/patches", "POST /v1/patches/sun"), app.fixtures.asked)
    }

    @Test fun `a pin without its patch is asked for again next time`() {
        app.fixtures.brokenWith = 0
        val model = PatchViewModel(app.container)
        model.choose(pin)
        assertEquals(PatchState.Failed(ApiError.Offline), model.state.await("a failure") { it is PatchState.Failed })
        app.fixtures.brokenWith = null
        PatchViewModel(app.container).state.await("a patch") { it is PatchState.Made }
    }

    @Test fun `deleting the patch forgets the pin and what was said about it`() {
        runBlocking { app.container.whereabouts.update { it.copy(garden = Garden(pin, patch = patch)) } }
        val model = PatchViewModel(app.container)
        model.state.await("a day in the garden") { (it as? PatchState.Made)?.day is Screen.Fresh }
        fun copies() = File(app.noBackupFilesDir, "private/replies").list().orEmpty().size
        assertEquals(1, copies())
        model.forget()
        model.state.await("no patch") { it == PatchState.None && copies() == 0 }
        assertEquals(null, app.container.whereabouts.value.value.garden)
    }
}
