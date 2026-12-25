package app.sillylight.ui.now

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollToIndex
import app.sillylight.AppContainer
import app.sillylight.Fixtures
import app.sillylight.R
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.Answers
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Input
import app.sillylight.core.api.Mood
import app.sillylight.core.api.Outlook
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.api.Sky
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.load.Screen
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.sunPosition
import app.sillylight.ui.Dressed
import app.sillylight.ui.FIXTURE_SKY
import app.sillylight.ui.PHONE
import app.sillylight.ui.SERVER_ERROR
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.assertUsable
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import app.sillylight.ui.photograph
import app.sillylight.ui.stale
import app.sillylight.ui.texts
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
class NowTest {
    @get:Rule val compose = createComposeRule()

    private val forecast get() = fixture(Forecast.serializer(), "forecast")
    private val good get() = NowState(
        AppContainer.GREENWICH,
        fresh(forecast),
        fresh(fixture(Outlook.serializer(), "outlook")),
        fresh(fixture(Answers.serializer(), "answers")),
    )

    @Composable
    private fun Now(state: NowState, drawn: SkyState = FIXTURE_SKY) = Dressed(drawn) {
        NowScreen(state, fresh(fixture(Sky.serializer(), "sky")), drawn, onRefresh = {}, onSettings = {})
    }

    private fun show(state: NowState) = compose.setContent { Now(state) }

    private fun texts(): List<String> {
        compose.onNode(hasScrollAction()).performScrollToIndex(2)
        return compose.texts()
    }

    private fun reads(text: String) = texts().let { all -> assertTrue("$text is not in\n$all", all.any { text in it }) }
    private fun doesNotRead(text: String) = texts().let { all -> assertTrue("$text is in\n$all", all.none { text in it }) }

    /** The hour under a day's heading. */
    private fun firstHourOf(day: String) = texts().let { it[it.indexOf(day) + 1] }

    // Pictures.

    @Test fun light() = picture("now-light") { Now(good) }

    @Test @Config(qualifiers = "+night") fun dark() = picture("now-dark") { Now(good) }

    @Test @Config(fontScale = 2f) fun `double text`() = picture("now-text-2x") { Now(good) }

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `double text on the smallest phone`() = picture("now-small-text-2x") { Now(good) }

    @Test fun offline() = picture("now-offline") { Now(good.copy(forecast = stale(forecast))) }

    @Test fun failed() = picture("now-failed") { Now(NowState(AppContainer.GREENWICH, Screen.Failed(SERVER_ERROR))) }

    @Test fun loading() = picture("now-loading") { Now(NowState(AppContainer.GREENWICH)) }

    /** The two skies in which the proof's sun covered the words. */
    @Test fun `a June morning`() = picture("now-june-morning") {
        Now(good, SkyState(sunPosition(51.48, 0.0, Instant.parse("2026-06-21T07:00:00Z")), 0.1, 0.0, 3.0))
    }

    @Test @Config(sdk = [31])
    fun `a March morning on Android 12`() = picture("now-march-android12") {
        Now(good, SkyState(sunPosition(51.48, 0.0, Instant.parse("2026-03-20T10:00:00Z")), 0.1, 0.0, 3.0))
    }

    private fun picture(name: String, content: @Composable () -> Unit) {
        compose.setContent(content)
        compose.photograph(name)
        compose.assertUsable()
    }

    // What it says.

    @Test fun `the hour called now is the one the clock is in`() {
        // Three hours after the forecast begins, which the proof still called now.
        show(good.copy(forecast = Screen.Fresh(forecast, Fixtures.NOW + 3.hours, Fixtures.NOW + 3.hours)))
        assertEquals("Now: 6°, rain 10%, wind 10 mph", firstHourOf("Today"))
    }

    @Test fun `hours after midnight are under the next day`() {
        show(good)
        assertTrue(firstHourOf("Today").startsWith("Now: "))
        assertTrue(firstHourOf("Tomorrow").startsWith("12am: "))
    }

    @Test fun `after its time the sentence goes and the hours stay`() {
        show(good.copy(forecast = stale(forecast, age = 9.hours)))
        compose.onNodeWithText(forecast.headline.text).assertDoesNotExist()
        for (line in forecast.beside + forecast.trackRecord!!) compose.onNodeWithText(line.text).assertDoesNotExist()
        compose.onNodeWithText(app.getString(R.string.now_too_old)).assertIsDisplayed()
        reads("Updated 9 hours ago.")
        reads("Now: ")
    }

    @Test fun `advice about a time that has passed is gone, and the rest of today's stays`() {
        val answers = fixture(Answers.serializer(), "answers")
        val sky = fixture(Sky.serializer(), "sky")
        val evening = 10.hours
        compose.setContent {
            Dressed { NowScreen(good.copy(answers = stale(answers, evening)), stale(sky, evening), FIXTURE_SKY, onRefresh = {}, onSettings = {}) }
        }
        val texts = texts().joinToString("\n")
        for (answer in answers.answers) assertEquals("${answer.kind}", answer.window!!.to > Fixtures.NOW + evening, answer.line!!.plain in texts)
        assertFalse(texts, sky.moments.single().line.plain in texts)
    }

    @Test fun `there are no jokes while nobody has looked at the warnings lately`() {
        show(good.copy(forecast = stale(forecast, age = 2.hours)))
        compose.onNodeWithText(forecast.headline.plain).assertIsDisplayed()
        compose.onNodeWithText(forecast.headline.text).assertDoesNotExist()
    }

    /** The replies are asked for one by one, so one of them can know about a hazard before the others do. */
    @Test fun `one reply that is serious silences the jokes on the whole screen`() {
        val answers = fixture(Answers.serializer(), "answers")
        val outlook = fixture(Outlook.serializer(), "outlook")
        val sky = fixture(Sky.serializer(), "sky")
        val serious = listOf(
            good.copy(forecast = fresh(forecast.copy(mood = Mood.Plain))) to sky,
            good.copy(outlook = fresh(outlook.copy(mood = Mood.Unknown))) to sky,
            good.copy(answers = fresh(answers.copy(mood = Mood.Hazard))) to sky,
            good to sky.copy(mood = Mood.Hazard),
        )
        var screen by mutableStateOf(good to sky)
        compose.setContent { Dressed { NowScreen(screen.first, fresh(screen.second), FIXTURE_SKY, onRefresh = {}, onSettings = {}) } }
        compose.onNodeWithText(forecast.headline.text).assertIsDisplayed()
        for (next in serious) {
            screen = next
            compose.onNodeWithText(forecast.headline.plain).assertIsDisplayed()
            screen = good to sky
            compose.onNodeWithText(forecast.headline.text).assertIsDisplayed()
        }
    }

    @Test fun `every part says how old its numbers are and when a rougher forecast stands in`() {
        val answers = fixture(Answers.serializer(), "answers")
        val sky = fixture(Sky.serializer(), "sky")
        compose.setContent {
            Dressed {
                NowScreen(
                    good.copy(answers = fresh(answers.copy(oldestAt = Fixtures.NOW - 11.hours, calibrated = false))),
                    fresh(sky.copy(oldestAt = Fixtures.NOW - 7.hours)), FIXTURE_SKY, onRefresh = {}, onSettings = {},
                )
            }
        }
        for (hours in listOf(3, 11, 7, 9)) reads("Oldest number in it: updated $hours hours ago.")
        reads("The usual forecast is late")
    }

    @Test fun `a copy that has run out of hours says so and calls nothing now`() {
        show(good.copy(forecast = stale(forecast, age = 8.days)))
        reads("There are no hours left in this copy.")
        doesNotRead("Now: ")
    }

    @Test fun `a number we do not have is unknown and not zero`() {
        val hours = forecast.hours.map { it.copy(tempC = null, rainPct = null, windMs = null) }
        show(good.copy(forecast = fresh(forecast.copy(hours = hours, missing = listOf(Input.Rain, Input.Wind)))))
        reads("Now: unknown, rain unknown, wind unknown")
        reads("Not available: rain, wind.")
    }

    @Test fun `a warning is quoted and never reworded`() {
        val warnings = forecast.warnings.copy(status = WarningStatus.Active, active = listOf("Yellow warning of wind"))
        show(good.copy(forecast = fresh(forecast.copy(mood = Mood.Hazard, warnings = warnings))))
        reads("Yellow warning of wind")
        reads("Official warnings are in force")
    }

    @Test fun `not being able to check for warnings is not the same as none`() {
        show(good.copy(forecast = fresh(forecast.copy(warnings = forecast.warnings.copy(status = WarningStatus.Unknown)))))
        reads("We have no recent check of the official warnings")
    }

    @Test fun `an old copy does not promise that there are no warnings`() {
        show(good.copy(forecast = stale(forecast)))
        reads("We have no recent check of the official warnings")
        doesNotRead("No official warnings")
    }

    // Where it comes from.

    @Test fun `it asks about the place on the phone`() {
        val oban = Place("Oban", PlaceKind.Settlement, CellPoint(56.41, -5.47))
        runBlocking { app.container.whereabouts.update { it.copy(place = oban) } }
        val state = NowViewModel(app.container).state.await("a forecast") { it.forecast is Screen.Fresh }
        assertEquals("Oban", state.place.name)
        assertEquals(forecast, (state.forecast as Screen.Fresh).value)
        assertTrue("GET /v1/forecast" in app.fixtures.asked)
    }

    @Test fun `without a connection or a copy it says so`() {
        app.fixtures.brokenWith = 0
        val state = NowViewModel(app.container).state.await("a failure") { it.forecast is Screen.Failed }
        assertEquals(Screen.Failed(ApiError.Offline), state.forecast)
    }
}
