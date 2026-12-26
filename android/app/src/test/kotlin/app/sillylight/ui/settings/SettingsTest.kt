package app.sillylight.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import app.sillylight.AppContainer
import app.sillylight.Backend
import app.sillylight.Deletion
import app.sillylight.Fixtures
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.MomentKind
import app.sillylight.core.api.NewMoment
import app.sillylight.core.api.PatchReply
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Reply
import app.sillylight.core.api.RequestNote
import app.sillylight.core.api.Suggestions
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.receipts.Answered
import app.sillylight.core.receipts.HomeQuestion
import app.sillylight.core.store.Garden
import app.sillylight.core.store.Settings
import app.sillylight.core.store.Whereabouts
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.assertUsable
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import app.sillylight.ui.photograph
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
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
class SettingsTest {
    @get:Rule val compose = createComposeRule()

    private val container get() = app.container

    @Composable
    private fun Page(
        settings: Settings = Settings(),
        deletion: Deletion = Deletion.NotAsked,
        onChange: (Settings) -> Unit = {},
        onDelete: () -> Unit = {},
        onSkyWallpaper: (() -> Unit)? = {},
    ) = Dressed { SettingsScreen(settings, deletion, onChange, onDelete, onOpen = {}, onBack = {}, onSkyWallpaper) }

    private fun picture(name: String, content: @Composable () -> Unit) {
        compose.setContent(content)
        compose.photograph(name)
        compose.assertUsable()
    }

    // Pictures.

    @Test fun light() = picture("settings-light") { Page(Settings(plainWords = true)) }

    @Test @Config(qualifiers = "+night") fun dark() = picture("settings-dark") { Page(deletion = Deletion.ServerFailed(ApiError.Offline)) }

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `double text on the smallest phone`() = picture("settings-small-text-2x") { Page() }

    @Test fun sources() = picture("sources") {
        Dressed { SourcesScreen(fixture(Forecast.serializer(), "forecast").sources, onBack = {}) }
    }

    @Test fun privacy() = picture("privacy") { Dressed { PrivacyScreen(onBack = {}) } }

    @Test fun about() = picture("about") {
        Dressed { AboutScreen(listOf(RequestNote(Fixtures.NOW, "GET /v1/forecast", 200, "a1b2c3")), onBack = {}) }
    }

    // What it does.

    @Test fun `a switch changes only its own setting`() {
        val changes = mutableListOf<Settings>()
        compose.setContent { Page(onChange = { changes += it }) }
        compose.onNodeWithText("Colours from your wallpaper").assertIsOn()
        compose.onNodeWithText("Plain wording").performClick()
        assertEquals(listOf(Settings(plainWords = true)), changes)
        compose.onNodeWithText("Colours from your wallpaper").performClick()
        assertEquals(Settings(wallpaperColours = false), changes.last())
    }

    @Test fun `the sky is offered as wallpaper where there are live ones`() {
        var opened = 0
        var offer by mutableStateOf<(() -> Unit)?>({ opened++ })
        compose.setContent { Page(onSkyWallpaper = offer) }
        compose.onNodeWithText("The real sky as your wallpaper").performClick()
        assertEquals(1, opened)
        offer = null
        compose.onNodeWithText("The real sky as your wallpaper").assertDoesNotExist()
    }

    @Test fun `deleting asks first`() {
        var deleted = 0
        compose.setContent { Page(onDelete = { deleted++ }) }
        compose.onNodeWithText("Delete my data").performClick()
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(0, deleted)
        compose.onNodeWithText("Delete my data").performClick()
        compose.onNodeWithText("Delete everything?").assertIsDisplayed()
        compose.onNodeWithText("Delete").performClick()
        assertEquals(1, deleted)
    }

    private val moment
        get() = NewMoment(CellPoint(51.48, 0.0), fixture(Suggestions.serializer(), "suggestions").suggestions[0].window, MomentKind.StaysDry)

    /** One of everything that can say something about a person. */
    private fun fillThePhone() = runBlocking {
        val patch = (fixture(PatchReply.serializer(), "patch") as PatchReply.Ready).patch
        assertTrue(container.whereabouts.update { it.copy(garden = Garden(Pin(51.4779, -0.0015), patch = patch)) })
        assertTrue(container.labels.name(moment, MomentLabel("Barbecue", place = null)))
        assertTrue(container.install.watch(moment) is Reply.Ok)
        assertTrue(container.answered.update { Answered(mapOf(HomeQuestion.Frost to Fixtures.NOW)) })
        assertTrue(container.replies.save("forecast", app.fixtures.reply("forecast"), Fixtures.NOW))
    }

    private fun filesOnThePhone() = app.dataDir.walk().filter(File::isFile).map { it.name }.toSet()

    @Test fun `deleting my data leaves only the settings on the phone`() {
        runBlocking { container.settings.update { it.copy(plainWords = true) } }
        fillThePhone()
        assertTrue("${filesOnThePhone()}", filesOnThePhone().size >= 6)
        val model = SettingsViewModel(container)
        model.deleteMyData()
        model.deletion.await("the end of it") { it == Deletion.Done }
        assertEquals(setOf("settings.json"), filesOnThePhone())
        assertEquals(Whereabouts(), container.whereabouts.value.value)
        assertTrue(runBlocking { container.labels.all.first() }.isEmpty())
        assertTrue("DELETE /v1/installs/me" in app.fixtures.asked)
    }

    @Test fun `an answer that arrives during the deletion is deleted too`() = runBlocking {
        lateinit var slow: AppContainer
        val backend = app.fixtures.backend()
        val http = backend.http.newBuilder()
        http.interceptors().add(0) { chain ->
            if (chain.request().method == "DELETE") runBlocking {
                assertTrue(slow.replies.save("late", "{}", Fixtures.NOW))
                assertTrue(slow.labels.name(moment, MomentLabel("Barbecue", place = null)))
                assertTrue(slow.answered.update { Answered(mapOf(HomeQuestion.Frost to Fixtures.NOW)) })
            }
            chain.proceed(chain.request())
        }
        slow = AppContainer(app, Backend(backend.url, http.build(), backend.clock))
        assertTrue(slow.install.watch(moment) is Reply.Ok)
        slow.deleteMyData()
        slow.deletion.await("the end of it") { it == Deletion.Done }
        assertEquals(emptySet<String>(), filesOnThePhone())
    }

    @Test fun `without a connection the phone is wiped and the server can be tried again`() {
        fillThePhone()
        app.fixtures.brokenWith = 0
        val model = SettingsViewModel(container)
        model.deleteMyData()
        model.deletion.await("the failure") { it == Deletion.ServerFailed(ApiError.Offline) }
        assertEquals(setOf("install.json"), filesOnThePhone())
        app.fixtures.brokenWith = null
        model.deleteMyData()
        model.deletion.await("the end of it") { it == Deletion.Done }
        assertEquals(emptySet<String>(), filesOnThePhone())
    }

    /** On a slow line that is what people do, and they had been told nothing went wrong. */
    @Test fun `leaving the settings does not stop the deletion, and the end of it is there on coming back`() {
        fillThePhone()
        fun opened(settings: ViewModelStore) = ViewModelProvider.create(settings, viewModelFactory { initializer { SettingsViewModel(container) } })[SettingsViewModel::class]
        val first = ViewModelStore()
        opened(first).deleteMyData()
        first.clear()
        val second = ViewModelStore()
        opened(second).deletion.await("the end of it") { it == Deletion.Done }
        assertEquals(emptySet<String>(), filesOnThePhone())
        assertTrue("DELETE /v1/installs/me" in app.fixtures.asked)
        second.clear()
        assertEquals("said once", Deletion.NotAsked, opened(ViewModelStore()).deletion.value)
    }

    @Test fun `sources are those of what is on the phone`() {
        assertEquals(emptyList<Any>(), SourcesViewModel(container).sources.await("none") { it != null })
        fillThePhone()
        val names = SourcesViewModel(container).sources.await("some") { it != null }!!.map { it.id }
        val expected = fixture(Forecast.serializer(), "forecast").sources.map { it.id }
        assertTrue("$names", names.containsAll(expected) && names.size > expected.size && names.toSet().size == names.size)
    }
}
