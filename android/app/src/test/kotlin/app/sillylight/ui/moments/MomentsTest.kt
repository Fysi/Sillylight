package app.sillylight.ui.moments

import android.os.Looper
import androidx.compose.runtime.Composable
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.sillylight.AppContainer
import app.sillylight.Backend
import app.sillylight.Deletion
import app.sillylight.Fixtures
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Moments
import app.sillylight.core.api.Suggestion
import app.sillylight.core.api.Suggestions
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.install.asked
import app.sillylight.core.load.Screen
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.SERVER_ERROR
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.TABLET
import app.sillylight.ui.assertUsable
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import app.sillylight.ui.photograph
import app.sillylight.ui.settings.SettingsViewModel
import app.sillylight.ui.stale
import app.sillylight.ui.texts
import java.io.IOException
import kotlin.time.Clock
import kotlin.time.Duration
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.minutes
import kotlinx.coroutines.runBlocking
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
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
class MomentsTest {
    @get:Rule val compose = createComposeRule()

    private val moments get() = fixture(Moments.serializer(), "moments")
    private val suggestions get() = fixture(Suggestions.serializer(), "suggestions")
    private val good get() = MomentsState(fresh(moments), fresh(suggestions), mapOf(moments.moments[0].asked to MomentLabel("Barbecue", "Royal Observatory, Greenwich")))

    @Composable
    private fun Moments(
        state: MomentsState,
        onOpen: (String) -> Unit = {},
        onWatch: (Suggestion) -> Unit = {},
        onChange: (LocalDate?) -> Unit = {},
    ) = Dressed { MomentsScreen(state, onRefresh = {}, onOpen, onWatch, onChange, onSettings = {}) }

    // Pictures.

    @Test fun light() = picture("moments-light", good)

    @Test @Config(qualifiers = "+night") fun dark() = picture("moments-dark", good)

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `double text on the smallest phone`() = picture("moments-small-text-2x", good)

    @Test fun offline() = picture("moments-offline", good.copy(moments = stale(moments)))

    @Test fun nothing() = picture("moments-none", good.copy(moments = fresh(Moments(emptyList()))))

    @Test @Config(qualifiers = TABLET) fun tablet() = picture("moments-tablet", good)

    @Test fun failed() = picture("moments-failed", MomentsState(Screen.Failed(SERVER_ERROR), Screen.Failed(SERVER_ERROR)))

    private fun picture(name: String, state: MomentsState) {
        compose.setContent { Moments(state) }
        compose.letThemPaint()
        compose.photograph(name)
        compose.assertUsable()
    }

    // What it says.

    @Test fun `each tap does its own thing`() {
        val opened = mutableListOf<String>()
        val watched = mutableListOf<String>()
        val changed = mutableListOf<LocalDate?>()
        compose.setContent { Moments(good, { opened += it }, { watched += it.name }, { changed += it }) }
        compose.onNodeWithText("Barbecue").performScrollTo().performClick()
        compose.onNodeWithText("Mon 29 Mar, 9am to 5pm").performScrollTo().performClick()
        assertEquals(listOf("example-1", "example-2"), opened)
        compose.onNodeWithText("Watch it").performScrollTo().performClick()
        assertEquals(listOf("New Year's Day"), watched)
        for (text in listOf("Change it", "Early May bank holiday", "Another day")) compose.onNodeWithText(text).performScrollTo().performClick()
        assertEquals(listOf(LocalDate(2027, 1, 1), LocalDate(2027, 5, 3), null), changed)
    }

    @Test fun `a suggestion that has begun is gone, and yesterday's answer too`() {
        compose.setContent { Moments(good.copy(moments = stale(moments, 8.days), suggestions = stale(suggestions, 8.days))) }
        val texts = compose.texts()
        assertTrue("$texts", "New Year's Day" !in texts && "Early May bank holiday" in texts)
        assertTrue("$texts", moments.moments.flatMap { it.lines }.none { it.text in texts })
        assertTrue("$texts", "Been and gone" in texts)
    }

    // Where it comes from.

    @Test fun `looking does not make an install, and saving makes one`() {
        val model = MomentsViewModel(app.container)
        model.state.await("nothing yet") { (it.moments as? Screen.Fresh)?.value?.moments?.isEmpty() == true && it.suggestions is Screen.Fresh }
        assertEquals(listOf("GET /v1/moments/suggestions"), app.fixtures.asked)

        model.watch(suggestions.suggestions[0])
        val state = model.state.await("the moments") { (it.moments as? Screen.Fresh)?.value?.moments?.size == 2 }
        assertEquals(listOf("POST /v1/installs", "POST /v1/moments", "GET /v1/moments"), app.fixtures.asked.drop(1))
        assertEquals(listOf(MomentLabel("New Year's Day", "Royal Observatory, Greenwich")), state.labels.values.toList())
    }

    @Test fun `after deleting my data an open screen has nothing left to show`() {
        val model = MomentsViewModel(app.container)
        model.state.await("nothing yet") { it.suggestions is Screen.Fresh }
        model.watch(suggestions.suggestions[0])
        model.state.await("the moments") { (it.moments as? Screen.Fresh)?.value?.moments?.size == 2 }
        val settings = SettingsViewModel(app.container)
        settings.deleteMyData()
        settings.deletion.await("the end of it") { it == Deletion.Done }
        val state = model.state.await("nothing") { (it.moments as? Screen.Fresh)?.value?.moments?.isEmpty() == true }
        assertTrue(state.labels.isEmpty())
    }

    // These two have a clock that they put forward, because how old the copy is matters, and a signal that only the list lacks.

    private var ahead = Duration.ZERO
    private var listIsLost = false
    private var askedForTheList = 0

    private fun containerInATunnel(): AppContainer {
        val backend = app.fixtures.backend()
        val http = backend.http.newBuilder().apply {
            interceptors().add(0) { chain ->
                val isList = chain.request().method == "GET" && chain.request().url.encodedPath == "/v1/moments"
                if (isList) askedForTheList++
                if (isList && listIsLost) throw IOException("a tunnel")
                chain.proceed(chain.request())
            }
        }.build()
        return AppContainer(app, Backend(backend.url, http, object : Clock { override fun now() = backend.clock.now() + ahead }))
    }

    private fun MomentsState.saysThatItIsOld() = (moments as? Screen.Stale)?.error == ApiError.Offline

    @Test fun `when the new list does not come the old one is not called up to date`() {
        val model = MomentsViewModel(containerInATunnel())
        model.state.await("nothing yet") { it.moments is Screen.Fresh }
        ahead = 1.minutes
        listIsLost = true
        model.watch(suggestions.suggestions[0])
        model.state.await("the end of it") { it.saving == Saving.No && it.saysThatItIsOld() }
    }

    @Test fun `a list that does not come when the server has looked again is not asked for without end`() {
        val container = containerInATunnel()
        runBlocking { container.watch.start(moments.moments[0].asked, MomentLabel("Barbecue", "Royal Observatory, Greenwich")) }
        ahead = moments.moments.minOf { it.nextLookAt } - Fixtures.NOW + 1.minutes
        runBlocking { container.watch.look() }
        ahead += 3.minutes // Fresh, but the server may have more by now.
        listIsLost = true
        askedForTheList = 0
        MomentsViewModel(container).state.await("the problem") { it.saysThatItIsOld() }
        repeat(50) {
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(5)
        }
        assertTrue("$askedForTheList times", askedForTheList in 1..2)
    }

    @Test fun `a tap that does not work says why`() {
        val model = MomentsViewModel(app.container)
        model.state.await("nothing yet") { it.moments is Screen.Fresh }
        app.fixtures.brokenWith = 0
        model.watch(suggestions.suggestions[0])
        val state = model.state.await("a problem") { it.saving is Saving.Failed }
        assertEquals(Saving.Failed(ApiError.Offline), state.saving)
        assertTrue(state.labels.isEmpty())
    }
}
