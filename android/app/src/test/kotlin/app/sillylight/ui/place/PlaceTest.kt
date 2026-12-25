package app.sillylight.ui.place

import android.Manifest.permission.ACCESS_COARSE_LOCATION
import android.location.Location
import android.location.LocationManager
import android.os.SystemClock
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.api.PlacesFound
import app.sillylight.core.place.Finding
import app.sillylight.core.place.Search
import app.sillylight.core.store.Garden
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.SERVER_ERROR
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.TABLET
import app.sillylight.ui.assertUsable
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import app.sillylight.ui.photograph
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class PlaceTest {
    @get:Rule val compose = createComposeRule()

    private val oban = Place("Oban", PlaceKind.Settlement, CellPoint(56.41, -5.47))
    private val places get() = fixture(PlacesFound.serializer(), "places").places
    private val heard = mutableListOf<String>()

    private fun show(finding: Finding, busy: Boolean = false, recent: List<Place> = emptyList()) = compose.setContent {
        Dressed {
            PlaceScreen(
                PlaceState(Search(finding, busy), recent), onType = { heard += "typed $it" }, onTryAgain = { heard += "again" },
                onChoose = { heard += "chose ${it.name} at ${it.cell}" }, onForget = { heard += "forgot ${it.name}" }, onBack = { heard += "back" },
            )
        }
    }

    private fun picture(name: String, finding: Finding, busy: Boolean = false, recent: List<Place> = emptyList(), typed: String = "") {
        show(finding, busy, recent)
        if (typed.isNotEmpty()) compose.onNode(hasSetTextAction()).performTextInput(typed)
        compose.waitForIdle()
        compose.photograph("place-$name")
        compose.assertUsable()
    }

    // Pictures.

    @Test fun `before a letter is typed`() = picture("start", Finding.Nothing, recent = places + oban)

    @Test @Config(qualifiers = "+night") fun `found, dark`() = picture("found-dark", Finding.Found(places), typed = "Greenwich")

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `found, in double text on the smallest phone`() = picture("found-small-text-2x", Finding.Found(places), typed = "Greenwich")

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `the start in double text on the smallest phone`() = picture("start-small-text-2x", Finding.Nothing, recent = places)

    @Test @Config(qualifiers = TABLET) fun tablet() = picture("tablet", Finding.Found(places), busy = true, typed = "Greenwich")

    @Test fun `half a postcode`() = picture("unfinished", Finding.Unfinished("Type the whole postcode, such as SE10 8XJ."), typed = "SE10 8")

    @Test fun failed() = picture("failed", Finding.Failed(SERVER_ERROR), typed = "Greenwich")

    // What it says and does.

    @Test fun `the box is ready to be typed in`() {
        show(Finding.Nothing)
        compose.onNode(hasSetTextAction()).assertIsFocused().performTextInput("Oban")
        compose.waitForIdle()
        assertEquals("typed Oban", heard.last())
        compose.onNodeWithContentDescription("Clear").performClick()
        compose.waitForIdle()
        assertEquals("typed ", heard.last())
    }

    @Test fun `half a postcode gets the server's advice and no error`() {
        show(Finding.Unfinished("Type the whole postcode, such as SE10 8XJ."))
        compose.onNodeWithText("Type the whole postcode, such as SE10 8XJ.").assertIsDisplayed()
        compose.onNodeWithText("Try again").assertDoesNotExist()
    }

    @Test fun `when postcodes cannot be looked up, names still can`() {
        show(Finding.NoPostcodes)
        compose.onNodeWithText("Names of places still work.", substring = true).assertIsDisplayed()
    }

    @Test fun `a name that nobody knows gets a way on`() {
        show(Finding.Found(emptyList()))
        compose.onNodeWithText("Check the spelling", substring = true).assertIsDisplayed()
    }

    @Test fun `a failure can be tried again`() {
        show(Finding.Failed(SERVER_ERROR))
        compose.onNodeWithText("Try again").performClick()
        assertEquals("again", heard.last())
    }

    @Test fun `places from before can be chosen and forgotten`() {
        show(Finding.Nothing, recent = listOf(oban))
        compose.onNodeWithText("Oban").performClick()
        compose.onNodeWithContentDescription("Forget Oban").performClick()
        assertEquals(listOf("chose Oban at ${oban.cell}", "forgot Oban"), heard.takeLast(2))
    }

    @Test fun `the phone's own position is asked for on a tap, and rounded before anything else sees it`() {
        val manager = app.getSystemService(LocationManager::class.java)
        shadowOf(manager).setProviderEnabled(LocationManager.GPS_PROVIDER, true)
        shadowOf(app).grantPermissions(ACCESS_COARSE_LOCATION)
        show(Finding.Nothing)
        assertEquals(0, shadowOf(manager).getLocationRequests(LocationManager.GPS_PROVIDER).size)
        compose.onNodeWithText("Use my location").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Looking for you").assertIsDisplayed()
        // The Royal Observatory in Greenwich.
        shadowOf(manager).simulateLocation(
            Location(LocationManager.GPS_PROVIDER).apply {
                latitude = 51.4779
                longitude = -0.0015
                accuracy = 900f
                time = System.currentTimeMillis()
                elapsedRealtimeNanos = SystemClock.elapsedRealtimeNanos()
            },
        )
        compose.waitForIdle()
        assertEquals("chose Your last location at ${CellPoint(51.48, 0.0)}", heard.last())
    }

    @Test fun `a phone with location switched off says so and leaves the box`() {
        shadowOf(app).grantPermissions(ACCESS_COARSE_LOCATION)
        shadowOf(app.getSystemService(LocationManager::class.java)).setLocationEnabled(false)
        show(Finding.Nothing)
        compose.onNodeWithText("Use my location").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Location is switched off on this phone.", substring = true).assertIsDisplayed()
        compose.onNode(hasSetTextAction() and hasText("")).assertExists()
    }

    // With the server.

    @Test fun `a place that was searched for and chosen is where every screen looks, and the garden stays`() {
        val garden = Garden(Pin(51.4779, -0.0015))
        runBlocking { app.container.whereabouts.update { it.copy(garden = garden) } }
        val model = PlaceViewModel(app.container)
        model.type("SE10 8XJ")
        val found = model.state.await("places") { it.search.finding is Finding.Found }.search.finding as Finding.Found
        model.choose(found.places.last())
        val now = app.container.whereabouts.value.await("the choice") { it.place != null }
        assertEquals("SE10 8XJ", now.place?.name)
        assertEquals(garden.pin, now.garden?.pin)
        assertEquals(listOf("SE10 8XJ"), model.state.await("a memory of it") { it.recent.isNotEmpty() }.recent.map { it.name })
        model.forget(found.places.last())
        model.state.await("nothing") { it.recent.isEmpty() }
    }

    @Test fun `a failed search says why, and works when it is tried again`() {
        app.fixtures.brokenWith = 0
        val model = PlaceViewModel(app.container)
        model.type("Greenwich")
        model.state.await("a reason") { it.search.finding is Finding.Failed }
        app.fixtures.brokenWith = null
        model.tryAgain()
        model.state.await("places") { it.search.finding is Finding.Found }
    }

    @Test fun `nothing is asked for two letters`() {
        val model = PlaceViewModel(app.container)
        model.type("Gr")
        model.state.await("nothing") { it.search.finding == Finding.Nothing }
        assertFalse("POST /v1/places/search" in app.fixtures.asked)
    }
}
