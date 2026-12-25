package app.sillylight.ui.common

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.ProblemCode
import app.sillylight.core.api.Sentence
import app.sillylight.core.load.Screen
import app.sillylight.ui.Dressed
import app.sillylight.ui.SERVER_ERROR
import app.sillylight.ui.fresh
import app.sillylight.ui.stale
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The five states that every screen shares. */
@RunWith(RobolectricTestRunner::class)
class ScreenStateTest {
    @get:Rule val compose = createComposeRule()
    private var refreshed = 0

    private fun show(screen: Screen<String>) = compose.setContent {
        Dressed { Column { ScreenState(screen, { refreshed++ }) { Text(it.value) } } }
    }

    private fun sees(vararg texts: String) = texts.forEach { compose.onNodeWithText(it, substring = true).assertIsDisplayed() }
    private fun doesNotSee(vararg texts: String) = texts.forEach { compose.onNodeWithText(it, substring = true).assertDoesNotExist() }

    @Test fun loading() {
        show(Screen.Loading)
        sees("Loading")
    }

    @Test fun fresh() {
        show(fresh("Drizzle"))
        sees("Drizzle", "Updated 3 minutes ago.")
        doesNotSee("Try again", "Looking for something newer")
    }

    @Test fun `stale while asking`() {
        show(stale("Drizzle", error = null))
        sees("Drizzle", "Updated 9 hours ago.", "Looking for something newer.")
    }

    @Test fun `stale after a failure`() {
        show(stale("Drizzle"))
        sees("Drizzle", "Updated 9 hours ago.", "We could not reach our server. Check your connection.")
        compose.onNodeWithText("Try again").performClick()
        assertEquals(1, refreshed)
    }

    /** Nobody has looked at the warnings since, so this may be no time for a joke. */
    @Test fun `an old copy is told in plain words`() {
        val joke = Sentence("The jumper stays on.", "7 degrees at best.")
        var screen by mutableStateOf(stale(joke, age = 15.minutes, error = null))
        compose.setContent { Dressed { Column { ScreenState(screen, {}) { Text(it.value.words) } } } }
        sees(joke.text)
        screen = stale(joke, age = 2.hours, error = null)
        sees(joke.plain)
        doesNotSee(joke.text)
        screen = stale(joke, age = 15.minutes)
        sees(joke.plain)
    }

    @Test fun `failed with nothing to show`() {
        show(Screen.Failed(SERVER_ERROR))
        sees("One of our data sources is not answering. Try again in 5 minutes.", "Reference: a1b2c3")
        compose.onNodeWithText("Try again").performClick()
        assertEquals(1, refreshed)
    }

    @Test fun `nobody is sent to try a place again that we do not cover`() {
        show(Screen.Failed(ApiError.Refused(ProblemCode.NotCovered, detail = null, retryAfter = null, requestId = null)))
        sees("We do not cover this place yet.")
        doesNotSee("Try again")
    }

    @Test fun `offline has no reference to quote`() {
        show(Screen.Failed(ApiError.Offline))
        doesNotSee("Reference")
    }
}
