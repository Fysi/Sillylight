package app.sillylight.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.performSemanticsAction
import app.sillylight.Deletion
import app.sillylight.app
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Moments
import app.sillylight.core.api.Mood
import app.sillylight.core.api.Receipts
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.store.Settings
import app.sillylight.ui.Dressed
import app.sillylight.ui.FIXTURE_SKY
import app.sillylight.ui.PHONE
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import app.sillylight.ui.moments.MomentScreen
import app.sillylight.ui.moments.MomentState
import app.sillylight.ui.moments.letThemPaint
import app.sillylight.ui.now.Knocks
import app.sillylight.ui.now.NowScreen
import app.sillylight.ui.now.everything
import app.sillylight.ui.now.forecast
import app.sillylight.ui.now.severe
import app.sillylight.ui.now.sky
import app.sillylight.ui.patch.Greenwich
import app.sillylight.ui.patch.OBSERVATORY
import app.sillylight.ui.patch.PatchDoors
import app.sillylight.ui.patch.PatchScreen
import app.sillylight.ui.photograph
import app.sillylight.ui.receipts.ReceiptsScreen
import app.sillylight.ui.receipts.ReceiptsState
import app.sillylight.ui.settings.SettingsScreen
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The same screens on four phones that could not look less alike. People judge the pictures. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class WallpaperPicturesTest {
    @get:Rule val compose = createComposeRule()

    private fun pictures(name: String, wallpapers: List<Wallpaper> = FOUR_WALLPAPERS, before: () -> Unit = {}, screen: @Composable () -> Unit) {
        var wallpaper by mutableStateOf(wallpapers.first())
        compose.setContent { Dressed(wallpaper.colours(isSystemInDarkTheme()), content = screen) }
        compose.letThemPaint()
        before()
        val configuration = app.resources.configuration
        val kind = listOfNotNull("dark".takeIf { configuration.isNightModeActive }, "text-2x".takeIf { configuration.fontScale > 1 }).joinToString("") { "-$it" }
        for (next in wallpapers) {
            wallpaper = next
            compose.letThemPaint()
            compose.photograph("wallpaper-$name-${next.name}$kind")
        }
    }

    private fun now() = pictures("now") { NowOn(forecast) }
    private fun severe() = pictures("severe", FOUR_WALLPAPERS.take(2)) { NowOn(severe) }
    private fun receipts() = pictures("receipts") {
        ReceiptsScreen(ReceiptsState(fresh(fixture(Receipts.serializer(), "receipts"))), {}, { _, _ -> }, {})
    }
    private fun settings() = pictures("settings") { SettingsScreen(Settings(), Deletion.NotAsked, {}, {}, {}, {}, onSkyWallpaper = {}) }
    private fun patch() = Greenwich.march().let { made -> pictures("patch") { PatchScreen(made, OBSERVATORY, PatchDoors()) } }
    private fun moment() {
        val moment = fixture(Moments.serializer(), "moments").moments[0]
        val state = MomentState(fresh(moment), MomentLabel("Barbecue", "Royal Observatory, Greenwich"), answeredAboutNews = true)
        val wall = hasContentDescription("versions of the forecast", substring = true)
        pictures("moment", before = {
            compose.waitUntil(60_000) { compose.onAllNodes(wall).fetchSemanticsNodes().isNotEmpty() }
            compose.onNode(wall).performSemanticsAction(SemanticsActions.SetProgress) { choose -> check(choose(12f)) }
        }) { MomentScreen(state, {}, {}, {}, {}) }
    }

    @Composable
    private fun NowOn(forecast: Forecast) = NowScreen(everything.copy(forecast = fresh(forecast)), fresh(sky), FIXTURE_SKY, wallpaperColours = true, Knocks().doors)

    @Test fun `now, light`() = now()
    @Test @Config(qualifiers = "+night") fun `now, dark`() = now()
    @Test @Config(fontScale = 2f) fun `now, large text`() = now()

    @Test fun `a moment, light`() = moment()
    @Test @Config(qualifiers = "+night") fun `a moment, dark`() = moment()
    @Test @Config(fontScale = 2f) fun `a moment, large text`() = moment()

    @Test fun `a patch, light`() = patch()
    @Test @Config(qualifiers = "+night") fun `a patch, dark`() = patch()
    @Test @Config(fontScale = 2f) fun `a patch, large text`() = patch()

    @Test fun `the receipts, light`() = receipts()
    @Test @Config(qualifiers = "+night") fun `the receipts, dark`() = receipts()
    @Test @Config(fontScale = 2f) fun `the receipts, large text`() = receipts()

    @Test fun `the settings, light`() = settings()
    @Test @Config(qualifiers = "+night") fun `the settings, dark`() = settings()
    @Test @Config(fontScale = 2f) fun `the settings, large text`() = settings()

    @Test fun `somebody new on a breezy day, light`() = pictures("new") {
        NowScreen(everything.copy(chosen = false, forecast = fresh(forecast.copy(mood = Mood.Hazard))), fresh(sky), FIXTURE_SKY, wallpaperColours = true, Knocks().doors)
    }

    @Test fun `severe weather, light`() = severe()
    @Test @Config(qualifiers = "+night") fun `severe weather, dark`() = severe()
}
