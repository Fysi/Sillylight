package app.sillylight.ui.common

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Text
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.sillylight.core.api.ApiError
import app.sillylight.core.load.Screen
import app.sillylight.ui.Dressed
import app.sillylight.ui.SERVER_ERROR
import app.sillylight.ui.fresh
import app.sillylight.ui.stale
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
        sees("Drizzle", "Updated 9 hours ago.", "There is no connection.")
        compose.onNodeWithText("Try again").performClick()
        assertEquals(1, refreshed)
    }

    @Test fun `failed with nothing to show`() {
        show(Screen.Failed(SERVER_ERROR))
        sees("One of our data sources is not answering. Try again in 5 minutes.", "Reference: a1b2c3")
        compose.onNodeWithText("Try again").performClick()
        assertEquals(1, refreshed)
    }

    @Test fun `offline has no reference to quote`() {
        show(Screen.Failed(ApiError.Offline))
        doesNotSee("Reference")
    }
}
