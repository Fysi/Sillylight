package app.sillylight.ui.moments

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.api.Suggestions
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.load.Screen
import app.sillylight.core.moments.DayAndHours
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.SERVER_ERROR
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.SMALL_PHONE_ON_ITS_SIDE
import app.sillylight.ui.TABLET
import app.sillylight.ui.assertUsable
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import app.sillylight.ui.photograph
import app.sillylight.ui.texts
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.captureScreenRoboImage
import kotlin.time.Instant
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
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
class NewMomentTest {
    @get:Rule val compose = createComposeRule()

    private val suggestions get() = fixture(Suggestions.serializer(), "suggestions")
    private val greenwich = NewMomentState().place
    private val wedding get() = NewMomentState(fresh(suggestions), DayAndHours(LocalDate(2027, 5, 1), 13, 22), greenwich)

    private fun show(state: NewMomentState, name: String = "Wedding", onDay: (LocalDate) -> Unit = {}) = compose.setContent {
        Dressed { NewMomentScreen(state, TextFieldState(name), onRefresh = {}, onDay, onHours = {}, onPlace = {}, onSave = {}, onBack = {}) }
    }

    // Pictures.

    @Test fun light() = picture("moment-new-light", wedding)
    @Test @Config(qualifiers = "+night") fun dark() = picture("moment-new-dark", wedding)
    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f) fun `double text on the smallest phone`() = picture("moment-new-small-text-2x", wedding)
    @Test @Config(qualifiers = "w320dp-h2600dp-xhdpi", fontScale = 2f) fun `all of it at double text`() = picture("moment-new-whole-small-text-2x", wedding)
    @Test @Config(qualifiers = TABLET) fun tablet() = picture("moment-new-tablet", wedding)
    @Test fun failed() = picture("moment-new-failed", NewMomentState(Screen.Failed(SERVER_ERROR)))
    @Test fun begun() = picture("moment-new-begun", wedding.copy(chosen = DayAndHours(LocalDate(2026, 12, 25), 8, 14)))

    @Test @Config(qualifiers = "en-rGB-$PHONE") fun `the calendar`() = calendar("moment-new-calendar")
    @Test @Config(qualifiers = "en-rGB-$SMALL_PHONE_ON_ITS_SIDE") fun `the date on a phone on its side`() = calendar("moment-new-calendar-side")
    @Test @Config(qualifiers = "en-rGB-$SMALL_PHONE", fontScale = 2f) fun `a small phone types the date`() = calendar("moment-new-calendar-small-text-2x")

    @OptIn(ExperimentalRoborazziApi::class) // A dialog is a window of its own, which only this one sees.
    private fun calendar(name: String) {
        var picked: LocalDate? = null
        show(wedding, onDay = { picked = it })
        compose.onNodeWithText("Change the day").performScrollTo().performClick()
        compose.waitForIdle()
        captureScreenRoboImage("build/outputs/roborazzi/$name.png")
        compose.onNodeWithText("Done").performScrollTo().assertIsDisplayed().performClick()
        assertEquals(LocalDate(2027, 5, 1), picked)
    }

    private fun picture(name: String, state: NewMomentState) {
        show(state)
        compose.waitForIdle()
        compose.photograph(name)
        compose.assertUsable()
    }

    // The screen.

    @Test fun `each end of the hours says its time and can be moved without dragging`() {
        val picked = mutableListOf<DayAndHours>()
        val hand = Hand()
        compose.setContent {
            CompositionLocalProvider(LocalHapticFeedback provides hand) {
                Dressed { NewMomentScreen(wedding, TextFieldState(), {}, {}, { picked += it }, {}, {}, {}) }
            }
        }
        compose.onNodeWithText("1pm to 10pm").performScrollTo()
        compose.onNode(hasContentDescription("1pm", substring = true)).performSemanticsAction(SemanticsActions.SetProgress) { set -> assertTrue(set(15f)) }
        assertEquals(DayAndHours(LocalDate(2027, 5, 1), 15, 22), picked.last())
        compose.onNode(hasContentDescription("10pm", substring = true)).performSemanticsAction(SemanticsActions.SetProgress) { set -> assertTrue(set(25f)) }
        assertEquals(DayAndHours(LocalDate(2027, 5, 1), 13, 25), picked.last())
        assertEquals("a tick for each", picked.size, hand.ticks)
    }

    @Test fun `what has begun cannot be watched, and it says so`() {
        show(wedding.copy(chosen = DayAndHours(LocalDate(2026, 12, 25), 8, 14)))
        assertTrue("${compose.texts()}", "That has already begun. Pick later hours or another day." in compose.texts())
        compose.onNodeWithText("Watch it").performScrollTo().assertIsNotEnabled()
    }

    @Test fun `nor can what is more than a year away`() {
        show(wedding.copy(chosen = DayAndHours(LocalDate(2027, 12, 26), 8, 14)))
        assertTrue("${compose.texts()}", "We can watch up to a year ahead. Pick an earlier day." in compose.texts())
        compose.onNodeWithText("Watch it").performScrollTo().assertIsNotEnabled()
    }

    @Test fun `why it could not be saved`() {
        show(wedding.copy(saving = Saving.Failed(ApiError.Offline)))
        assertTrue("${compose.texts()}", compose.texts().any { "We could not reach our server" in it })
    }

    // Where it comes from.

    private fun model(day: LocalDate?) = NewMomentViewModel(app.container, day).also { it.settled() }
    private fun NewMomentViewModel.settled() = state.await("a day") { it.chosen != null && it.suggestions is Screen.Fresh }

    @Test fun `a suggestion comes with its name, day and hours`() {
        val model = model(LocalDate(2027, 1, 1))
        assertEquals(DayAndHours(LocalDate(2027, 1, 1), 9, 17), model.settled().chosen)
        assertEquals("New Year's Day", model.name.text.toString())
    }

    @Test fun `a day of their own starts on the next Saturday without a name`() {
        val model = model(null)
        assertEquals(DayAndHours(LocalDate(2026, 12, 26), 10, 18), model.settled().chosen)
        assertEquals("", model.name.text.toString())
    }

    @Test fun `a suggested name goes with its day, and one of their own stays`() {
        val model = model(LocalDate(2027, 1, 1))
        model.pickDay(LocalDate(2027, 3, 29))
        assertEquals("Easter Monday", model.name.text.toString())
        model.pickDay(LocalDate(2027, 3, 30))
        assertEquals("", model.name.text.toString())
        model.name.setTextAndPlaceCursorAtEnd("Gran's 80th")
        model.pickDay(LocalDate(2027, 3, 29))
        assertEquals("Gran's 80th", model.name.text.toString())
        model.state.await("the new day") { it.chosen == DayAndHours(LocalDate(2027, 3, 29), 9, 17) }
    }

    @Test fun `another place keeps the day and the hours`() {
        val model = model(LocalDate(2027, 1, 1))
        model.pickHours(DayAndHours(LocalDate(2027, 1, 1), 11, 14))
        runBlocking { app.container.whereabouts.update { it.copy(place = STONEHENGE) } }
        val state = model.state.await("Stonehenge") { it.place.name == "Stonehenge" && it.suggestions is Screen.Fresh }
        assertEquals(DayAndHours(LocalDate(2027, 1, 1), 11, 14), state.chosen)
        assertEquals("the hours there may be others", 2, app.fixtures.asked.count { it == "GET /v1/moments/suggestions" })
    }

    @Test fun `saving keeps the name and the place on the phone, and an empty name is none`() {
        val model = model(LocalDate(2027, 1, 1))
        model.name.setTextAndPlaceCursorAtEnd("  ")
        model.save()
        model.save()
        val moment = model.state.await("the end of it") { it.saving == Saving.No && "GET /v1/moments" in app.fixtures.asked }
        assertEquals(1, app.fixtures.asked.count { it == "POST /v1/moments" })
        val labels = runBlocking { app.container.labels.all.first() }
        assertEquals(listOf(MomentLabel(null, moment.place.name)), labels.values.toList())
        assertEquals(Instant.parse("2027-01-01T09:00:00Z"), labels.keys.single().window.from)
    }

    private companion object {
        val STONEHENGE = Place("Stonehenge", PlaceKind.Landmark, CellPoint(51.18, -1.83))
    }
}
