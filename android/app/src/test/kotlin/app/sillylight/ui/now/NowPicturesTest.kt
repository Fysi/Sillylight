package app.sillylight.ui.now

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import app.sillylight.AppContainer
import app.sillylight.core.api.Mood
import app.sillylight.core.api.Range
import app.sillylight.core.api.Receipts
import app.sillylight.core.api.Sentence
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.load.Screen
import app.sillylight.core.sky.SkyState
import app.sillylight.ui.FIXTURE_SKY
import app.sillylight.ui.PHONE
import app.sillylight.ui.SERVER_ERROR
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.TABLET
import app.sillylight.ui.assertUsable
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import app.sillylight.ui.photograph
import app.sillylight.ui.stale
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

private val WINDY_SKY = FIXTURE_SKY.copy(cloudCover = 0.7, windMs = 11.0)

/** What Now looks like in every state. People judge the pictures; the test makes sure that everything can be used. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class NowPicturesTest {
    @get:Rule val compose = createComposeRule()

    private fun picture(name: String, state: NowState = everything, drawn: SkyState = FIXTURE_SKY, before: () -> Unit = {}) {
        compose.setContent { Now(state, drawn = drawn) }
        before()
        compose.waitForIdle()
        compose.photograph("now-$name")
        compose.assertUsable()
    }

    private fun scrolled(name: String, state: NowState = everything) {
        picture(name, state) { compose.onNode(hasScrollAction()).performScrollToIndex(if (state == hazard) 1 else 2) }
        for (n in 2..4) {
            compose.onNode(hasScrollAction()).performTouchInput { swipeUp(startY = bottom - 40f, endY = top + 60f, durationMillis = 2000) }
            compose.waitForIdle()
            compose.photograph("now-$name-$n")
            compose.assertUsable()
        }
    }

    private fun dragTo(stop: Int) {
        compose.onNode(isRibbon).performSemanticsAction(SemanticsActions.SetProgress) { check(it(stop.toFloat())) }
        compose.waitForIdle()
    }

    @Test fun light() = picture("light")

    @Test @Config(qualifiers = "+night") fun dark() = picture("dark")

    @Test fun `light, all the way down`() = scrolled("light-down")

    @Test @Config(qualifiers = "+night") fun `dark, all the way down`() = scrolled("dark-down")

    @Test @Config(fontScale = 2f) fun `double text`() = picture("text-2x")

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `double text on the smallest phone`() = scrolled("small-text-2x")

    @Test fun `this afternoon`() = picture("hour-afternoon") { dragTo(6) }

    @Test fun tonight() = picture("hour-night") { dragTo(11) }

    @Test @Config(qualifiers = "+night") fun `tomorrow at sunset, dark`() = picture("hour-tomorrow-dark") { dragTo(31) }

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `another hour in double text on the smallest phone`() = picture("hour-small-text-2x") {
        compose.onNode(hasScrollAction()).performScrollToIndex(2)
        dragTo(6)
    }

    @Test @Config(qualifiers = TABLET) fun tablet() = picture("tablet")

    @Test @Config(qualifiers = TABLET) fun `another hour on a tablet`() = picture("tablet-hour") { dragTo(5) }

    @Test @Config(qualifiers = "w1000dp-h800dp-night-mdpi") fun `tablet, dark`() = picture("tablet-dark")

    @Test fun `the first time`() = picture("first", everything.copy(chosen = false))

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `the first time in double text`() = picture("first-small-text-2x", everything.copy(chosen = false))

    private val new get() = everything.copy(fortnight = fresh(fixture(Receipts.serializer(), "receipts")))

    @Test fun `somebody new`() = picture("new", new)

    @Test @Config(qualifiers = SMALL_PHONE) fun `somebody new on the smallest phone`() = picture("small-new", new)

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `somebody new in double text on the smallest phone`() = scrolled("small-new-text-2x", new)

    @Test @Config(qualifiers = SMALL_PHONE) fun `the smallest phone`() = picture("small")

    @Test @Config(qualifiers = TABLET) fun `somebody new on a tablet`() = picture("tablet-new", new)

    private val breezy = everything.copy(
        forecast = fresh(
            forecast.copy(
                mood = Mood.Hazard,
                headline = "There could be strong gusts of around 45mph, at their worst at 2pm.".let { Sentence(it, it) }, chance = null,
                hours = forecast.hours.mapIndexed { n, hour -> if (n in 9..16) hour.copy(gustMs = Range(11.0, 13.0, 15.0, 17.0, 20.0)) else hour },
            ),
        ),
    )

    @Test fun `a breezy day`() = picture("breezy", breezy, WINDY_SKY)

    @Test fun `a breezy day, all the way down`() = scrolled("breezy-down", breezy)

    @Test @Config(qualifiers = "+night") fun `a breezy day in the dark`() = picture("breezy-dark", breezy, WINDY_SKY)

    @Test @Config(qualifiers = SMALL_PHONE) fun `a breezy day on the smallest phone`() = picture("breezy-small", breezy, WINDY_SKY)

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `a breezy day in double text on the smallest phone`() = picture("breezy-small-text-2x", breezy, WINDY_SKY)

    @Test @Config(fontScale = 2f) fun `a breezy day in double text`() = picture("breezy-text-2x", breezy, WINDY_SKY)

    @Test @Config(qualifiers = TABLET) fun `a breezy day on a tablet`() = picture("breezy-tablet", breezy, WINDY_SKY)

    @Test fun `somebody new on a breezy day`() = picture("breezy-first", breezy.copy(chosen = false), WINDY_SKY)

    @Test fun hazard() = picture("hazard", hazard)

    @Test fun `hazard, all the way down`() = scrolled("hazard-down", hazard)

    @Test fun `somebody new on a day of hazard`() = picture("hazard-new", hazard.copy(fortnight = new.fortnight)) {
        compose.onNode(hasScrollAction()).performScrollToIndex(1)
        compose.onNodeWithText("Not now").performScrollTo()
    }

    @Test @Config(qualifiers = "w320dp-h640dp-night-xhdpi", fontScale = 2f)
    fun `hazard in double text`() = picture("hazard-small-text-2x", hazard)

    @Test fun `a warning on a day that is no hazard`() = picture(
        "warning",
        everything.copy(forecast = fresh(forecast.copy(warnings = warned))),
    ) { compose.onNode(hasScrollAction()).performScrollToIndex(2) }

    private val warned = forecast.warnings.copy(status = WarningStatus.Active, active = listOf("Yellow warning of wind"))
    private val hazard = everything.copy(
        forecast = fresh(
            forecast.copy(
                mood = Mood.Hazard, officialFirst = true, warnings = warned,
                hours = forecast.hours.mapIndexed { n, hour -> if (n in 6..14) hour.copy(snowPct = 5 * n, lightningPct = 10 * (n / 5)) else hour },
            ),
        ),
    )

    /** One day of snow, and one of snow that turns to rain. */
    private val snowy = everything.copy(
        forecast = fresh(
            forecast.copy(
                days = forecast.days.mapIndexed { n, day -> if (n in 1..2) day.copy(rainPct = 95, snowPct = 120 - 40 * n) else day },
                hours = forecast.hours.map { it.copy(snowPct = it.rainPct) },
            ),
        ),
    )

    private val theDays: () -> Unit = {
        compose.onNode(hasScrollAction()).performScrollToIndex(2)
        compose.onNode(hasContentDescription("Sunday:", substring = true)).performScrollTo()
        compose.waitForIdle()
    }

    @Test fun `days of snow`() = picture("snow", snowy, before = theDays)

    @Test @Config(qualifiers = "w320dp-h640dp-night-xhdpi", fontScale = 2f)
    fun `days of snow in double text`() = picture("snow-small-text-2x", snowy, before = theDays)

    @Test fun offline() = picture("offline", everything.copy(forecast = stale(forecast)))

    @Test fun failed() = picture("failed", NowState(AppContainer.GREENWICH, chosen = true, Screen.Failed(SERVER_ERROR)))

    @Test fun `no forecast, though the rest is there`() = picture(
        "hazard-failed",
        everything.copy(
            forecast = Screen.Failed(SERVER_ERROR), answers = Screen.Failed(SERVER_ERROR), outlook = fresh(outlook.copy(mood = Mood.Hazard)),
            warningsUrl = forecast.warnings.url,
        ),
    )

    @Test fun loading() = picture("loading", NowState(AppContainer.GREENWICH, chosen = true))

    @Test fun `hours without numbers`() = picture(
        "gaps",
        everything.copy(
            forecast = fresh(forecast.copy(hours = forecast.hours.mapIndexed { n, hour -> if (n in 5..15) hour.copy(tempC = null, rainPct = null) else hour })),
        ),
    )

    @Test @Config(sdk = [31]) fun `Android 12`() = picture("android12")
}

