package app.sillylight.ui.now

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.requestFocus
import androidx.core.graphics.ColorUtils
import app.sillylight.AppContainer
import app.sillylight.Fixtures
import app.sillylight.R
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.AnswerKind
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.ChanceOf
import app.sillylight.core.api.HeadlineChance
import app.sillylight.core.api.Input
import app.sillylight.core.api.Mood
import app.sillylight.core.api.PatchReply
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.api.Range
import app.sillylight.core.api.Receipts
import app.sillylight.core.api.Sentence
import app.sillylight.core.api.Sky
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.api.Window
import app.sillylight.core.load.Screen
import app.sillylight.core.store.Garden
import app.sillylight.core.store.Whereabouts
import app.sillylight.ui.PHONE
import app.sillylight.ui.SERVER_ERROR
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import app.sillylight.ui.stale
import app.sillylight.ui.texts
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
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
class NowTest {
    @get:Rule val compose = createComposeRule()

    private val knocks = Knocks()
    private val felt = mutableListOf<HapticFeedbackType>()
    private val opened = mutableListOf<String>()

    private val uris = object : UriHandler {
        override fun openUri(uri: String) {
            opened += uri
        }
    }

    private fun show(state: NowState, lookUp: Screen<Sky> = fresh(sky)) = compose.setContent {
        CompositionLocalProvider(
            LocalHapticFeedback provides object : HapticFeedback {
                override fun performHapticFeedback(hapticFeedbackType: HapticFeedbackType) {
                    felt += hapticFeedbackType
                }
            },
            LocalUriHandler provides uris,
        ) { Now(state, lookUp, knocks = knocks) }
    }

    /** A list only has what is near. From its second item on that is everything but the hero. */
    private fun texts(from: Int = 1): List<String> {
        compose.onNode(hasScrollAction()).performScrollToIndex(from)
        return compose.texts()
    }

    private fun reads(text: String) = texts().let { all -> assertTrue("$text is not in\n$all", all.any { text in it }) }
    private fun doesNotRead(text: String) = (texts(from = 0) + texts()).let { all -> assertTrue("$text is in\n$all", all.none { text in it }) }

    private val ribbon: SemanticsNodeInteraction get() = compose.onNode(isRibbon)
    private val spoken get() = ribbon.fetchSemanticsNode().config[SemanticsProperties.StateDescription]

    private fun turnTo(stop: Int) {
        ribbon.performSemanticsAction(SemanticsActions.SetProgress) { check(it(stop.toFloat())) }
        compose.waitForIdle()
    }

    // What it says about now.

    @Test fun `the hour called now is the one the clock is in`() {
        // Three hours after the forecast begins, which the proof still called now.
        show(everything.copy(forecast = Screen.Fresh(forecast, Fixtures.NOW + 3.hours, Fixtures.NOW + 3.hours)))
        assertEquals("Now: 6 degrees, 10% chance of rain", spoken)
    }

    @Test fun `after its time the sentence goes and the hours stay`() {
        show(everything.copy(forecast = stale(forecast, age = 9.hours)))
        for (line in forecast.beside + forecast.headline + forecast.trackRecord!!) {
            doesNotRead(line.text)
            doesNotRead(line.plain)
        }
        compose.onNode(hasScrollAction()).performScrollToIndex(0)
        compose.onNodeWithText(app.getString(R.string.now_too_old)).assertIsDisplayed()
        reads("Updated 9 hours ago.")
        assertEquals("Now: 8 degrees, 80% chance of rain", spoken)
    }

    @Test fun `advice about a time that has passed is gone, and the rest of today's stays`() {
        val evening = 10.hours
        show(everything.copy(answers = stale(answers, evening)), stale(sky, evening))
        val texts = texts().joinToString("\n")
        for (answer in answers.answers) assertEquals("${answer.kind}", answer.window!!.to > Fixtures.NOW + evening, answer.line!!.plain in texts)
        assertFalse(texts, sky.moments.single().line.plain in texts)
        assertFalse(texts, "Sunset, " in texts)
    }

    @Test fun `there are no jokes while nobody has looked at the warnings lately`() {
        show(everything.copy(forecast = stale(forecast, age = 2.hours)))
        compose.onNodeWithText(forecast.headline.plain).assertIsDisplayed()
        compose.onNodeWithText(forecast.headline.text).assertDoesNotExist()
    }

    /** The replies are asked for one by one, so one of them can know about a hazard before the others do. */
    @Test fun `one reply that is serious silences the jokes on the whole screen`() {
        val serious = listOf(
            everything.copy(forecast = fresh(forecast.copy(mood = Mood.Plain))) to sky,
            everything.copy(outlook = fresh(outlook.copy(mood = Mood.Unknown))) to sky,
            everything.copy(answers = fresh(answers.copy(mood = Mood.Hazard))) to sky,
            everything.copy(forecast = fresh(forecast.copy(mood = Mood.Hazard, officialFirst = true))) to sky,
            everything to sky.copy(mood = Mood.Hazard),
        )
        var screen by mutableStateOf(everything to sky)
        compose.setContent { Now(screen.first, fresh(screen.second)) }
        compose.onNodeWithText(forecast.headline.text).assertIsDisplayed()
        for (next in serious) {
            screen = next
            compose.onNodeWithText(forecast.headline.plain).assertIsDisplayed()
            screen = everything to sky
            compose.onNodeWithText(forecast.headline.text).assertIsDisplayed()
        }
    }

    @Test fun `it says once how old the forecast is, and once how old the oldest number is`() {
        val old = everything.copy(answers = fresh(answers.copy(oldestAt = Fixtures.NOW - 11.hours)))
        show(old, fresh(sky.copy(oldestAt = Fixtures.NOW - 7.hours)))
        assertEquals(listOf("Updated 3 minutes ago.", "The oldest number here is 11 hours old."), texts().filter { "ago" in it || " old." in it })
    }

    @Test fun `it says when a rougher forecast stands in`() {
        show(everything.copy(forecast = fresh(forecast.copy(calibrated = false))))
        reads("The usual forecast is late")
    }

    @Test fun `no sentence is there twice`() {
        show(everything)
        val sentences = texts().filter { it.endsWith(".") }
        assertEquals(sentences.distinct(), sentences)
    }

    @Test fun `a copy that has run out of hours says so and calls nothing now`() {
        show(everything.copy(forecast = stale(forecast, age = 8.days)))
        reads("There are no hours left in this copy.")
        ribbon.assertDoesNotExist()
        doesNotRead("This hour")
    }

    @Test fun `a number we do not have is unknown and not zero`() {
        val hours = forecast.hours.map {
            it.copy(tempC = null, rainPct = null, windMs = null, gustMs = null, windFromDeg = null, feelsC = null, cloudPct = null, uv = null)
        }
        show(everything.copy(forecast = fresh(forecast.copy(hours = hours, missing = listOf(Input.Rain, Input.Wind)))))
        assertEquals("Now: temperature unknown, chance of rain unknown", spoken)
        val texts = texts()
        for (fact in listOf("Feels like", "Wind", "Gusts", "Cloud", "UV")) assertEquals(fact, "unknown", texts[texts.indexOf(fact) + 1])
        reads("Not available: rain, wind.")
        turnTo(3)
        compose.onNode(hasScrollAction()).performScrollToIndex(0)
        compose.onNodeWithText("Chance of rain unknown").assertIsDisplayed()
    }

    @Test fun `next to no chance of snow or lightning is not mentioned`() {
        show(everything.copy(forecast = fresh(forecast.copy(hours = forecast.hours.map { it.copy(snowPct = 5, lightningPct = 20) }))))
        assertEquals("Now: 2 degrees, 10% chance of rain, 20% chance of lightning", spoken)
        doesNotRead("Snow")
        reads("Lightning")
    }

    @Test fun `an answer that was held back is left out, and one without its data says so`() {
        val (washing, windscreen, driest) = answers.answers
        val some = answers.copy(
            answers = listOf(washing.copy(line = null), windscreen.copy(line = null, missing = listOf(Input.Wind)), driest.copy(kind = AnswerKind.Unknown)),
        )
        show(everything.copy(answers = fresh(some)))
        val texts = texts()
        assertFalse(texts.any { it.startsWith("Washing") })
        assertEquals("Not available: wind.", texts[texts.indexOfFirst { it.startsWith("Windscreen") } + 1])
        // One of a kind that this version of the app does not know keeps its words.
        assertEquals("1pm to 2pm", texts[texts.indexOf(driest.line!!.text) - 1])
    }

    @Test fun `what is there without a forecast still has its age, what it lacks and its credits`() {
        val lacking = outlook.copy(missing = listOf(Input.Rain))
        show(everything.copy(forecast = Screen.Failed(ApiError.Offline), outlook = fresh(lacking)))
        reads(outlook.secondOpinion!!.text)
        for (source in outlook.sources + answers.sources + sky.sources) reads(source.credit)
        reads("The oldest number here is 9 hours old.")
        reads("Not available: rain.")
    }

    @Test fun `fog so thick that nobody sees their feet is not zero`() {
        val foggy = forecast.hours.map { it.copy(visibilityM = Range(20.0, 30.0, 40.0, 60.0, 80.0)) }
        show(everything.copy(forecast = fresh(forecast.copy(hours = foggy))))
        reads("40 m")
    }

    // How sure.

    @Test fun `one tap shows how such forecasts did, and one more leads to the receipts`() {
        show(everything)
        compose.onNodeWithText(forecast.trackRecord!!.text).assertDoesNotExist()
        compose.onNodeWithText("85% chance of rain from 5pm to 2am tomorrow").performClick()
        compose.onNodeWithText(forecast.trackRecord!!.text).assertIsDisplayed()
        compose.onNodeWithText("See the receipts").performClick()
        assertEquals(listOf("receipts"), knocks.heard)
    }

    @Test fun `without a record it says that, and a sentence that names its chance needs no second one`() {
        val headline = forecast.headline.copy(text = "85% it buckets down.")
        show(everything.copy(forecast = fresh(forecast.copy(headline = headline, trackRecord = null))))
        compose.onNodeWithText("85% chance of rain", substring = true).assertDoesNotExist()
        compose.onNodeWithText("How often are we right?").performClick()
        compose.onNodeWithText("We have not checked enough forecasts like this one to say.").assertIsDisplayed()
    }

    @Test fun `a chance is not hidden by another number that ends like it`() {
        val headline = forecast.headline.copy(text = "Dry, whatever the 35% says.")
        show(everything.copy(forecast = fresh(forecast.copy(headline = headline, chance = forecast.chance!!.copy(pct = 5)))))
        compose.onNodeWithText("5% chance of rain from 5pm to 2am tomorrow").assertIsDisplayed()
    }

    @Test fun `a chance says what it is of and for which hours`() {
        val midnight = forecast.days[1].from
        fun hours(from: Int, to: Int) = Window(midnight + from.hours, midnight + to.hours)
        val said = listOf(
            HeadlineChance(10, ChanceOf.Rain, hours(-15, -9)) to "10% chance of rain before 3pm",
            HeadlineChance(10, ChanceOf.Rain, hours(-15, 0)) to "10% chance of rain before midnight",
            HeadlineChance(20, ChanceOf.Rain, hours(-15, 24)) to "20% chance of rain before the end of tomorrow",
            HeadlineChance(90, ChanceOf.Snow, hours(1, 22)) to "90% chance of snow from 1am to 10pm tomorrow",
            HeadlineChance(70, ChanceOf.HeavyRain, hours(-3, 5)) to "70% chance of heavy rain from 9pm to 5am tomorrow",
            HeadlineChance(40, ChanceOf.Thunder, hours(38, 41)) to "40% chance of lightning from 2pm to 5pm on Sunday",
            HeadlineChance(60, ChanceOf.Fog, hours(20, 48)) to "60% chance of fog from 8pm tomorrow to the end of Sunday",
            HeadlineChance(60, ChanceOf.Unknown, hours(20, 48)) to "How often are we right?",
        )
        var chance by mutableStateOf(said[0].first)
        compose.setContent { Now(everything.copy(forecast = fresh(forecast.copy(chance = chance)))) }
        for ((next, words) in said) {
            chance = next
            compose.onNodeWithText(words).assertIsDisplayed()
        }
    }

    @Test fun `hours that nobody knows do not look dry`() {
        val noon = forecast.days[1].from + 12.hours
        show(everything.copy(forecast = fresh(forecast.copy(hours = forecast.hours.map { if (it.at < noon) it else it.copy(rainPct = null) }))))
        val row = compose.onNode(hasContentDescription("Tomorrow: ", substring = true)).performScrollTo().captureToImage().asAndroidBitmap()
        val strip = (16 + 92 + 12) * 2..row.width - (16 + 76 + 12) * 2
        fun brightness(hour: Int) =
            ColorUtils.calculateLuminance(row.getPixel(strip.first + (strip.last - strip.first) * (2 * hour + 1) / 48, row.height / 2))
        for (hour in listOf(2, 11)) assertTrue("$hour", brightness(hour) < 0.2)
        for (hour in listOf(12, 13, 22)) assertTrue("$hour", brightness(hour) > 0.5)
    }

    // Dragging the day.

    @Test fun `a finger on the ribbon moves the numbers, ticks at each hour, and lets go back to now`() {
        show(everything)
        ribbon.performTouchInput {
            down(centerLeft + percentOffset(0.06f))
            repeat(20) { moveBy(percentOffset(0.02f)) }
        }
        compose.waitForIdle()
        assertFalse(spoken, spoken.startsWith("Now"))
        compose.onAllNodesWithText(spoken.substringBefore(":"))[0].assertIsDisplayed()
        compose.onNodeWithText(forecast.headline.text).assertDoesNotExist()
        assertEquals(HapticFeedbackType.GestureThresholdActivate, felt.first())
        val hours = ribbon.fetchSemanticsNode().config[SemanticsProperties.ProgressBarRangeInfo].current.toInt()
        assertTrue("$hours", hours > 5)
        // The finger has a way to go before it counts as a drag, so the first step can be two hours long.
        assertTrue("$hours $felt", felt.count { it == HapticFeedbackType.SegmentTick } in hours - 1..hours)
        ribbon.performTouchInput { up() }
        compose.waitForIdle()
        assertTrue(spoken, spoken.startsWith("Now"))
        compose.onNodeWithText(forecast.headline.text).assertIsDisplayed()
    }

    @Test fun `a tap stays there, and there is a way back`() {
        show(everything)
        ribbon.performTouchInput { click(center) }
        compose.waitForIdle()
        val there = spoken
        assertTrue(there, there.startsWith("Tomorrow, "))
        reads(there.substringBefore(":"))
        compose.onNodeWithText("Back to now").performClick()
        compose.waitForIdle()
        assertTrue(spoken, spoken.startsWith("Now"))
        compose.onNodeWithText("Back to now").assertDoesNotExist()
    }

    @Test fun `the same with buttons`() {
        show(everything)
        compose.onNodeWithContentDescription("An hour earlier").assertIsNotEnabled()
        repeat(2) { compose.onNodeWithContentDescription("An hour later").performScrollTo().performClick() }
        compose.waitForIdle()
        assertEquals("Today, 11am: 5 degrees, 10% chance of rain", spoken)
        compose.onNodeWithContentDescription("An hour earlier").performClick()
        compose.waitForIdle()
        assertEquals("Today, 10am: 3 degrees, 10% chance of rain", spoken)
    }

    @Test fun `the same with keys, and the ends let the focus go`() {
        show(everything)
        ribbon.requestFocus()
        ribbon.performKeyInput { repeat(3) { pressKey(Key.DirectionRight) } }
        compose.waitForIdle()
        assertTrue(spoken, spoken.startsWith("Today, 12pm: "))
        ribbon.performKeyInput { pressKey(Key.DirectionLeft) }
        compose.waitForIdle()
        assertTrue(spoken, spoken.startsWith("Today, 11am: "))
        ribbon.performKeyInput { pressKey(Key.Escape) }
        compose.waitForIdle()
        assertTrue(spoken, spoken.startsWith("Now: "))
    }

    @Test fun `the same with TalkBack, over midnight, and it says what the picture shows`() {
        show(everything)
        val said = ribbon.fetchSemanticsNode().config[SemanticsProperties.ContentDescription].single()
        assertEquals("The hours ahead. Between 1° and 9°. Most likely to rain: Today, 7pm, 85%.", said)
        turnTo(15)
        assertTrue(spoken, spoken.startsWith("Tomorrow, 12am: "))
        assertEquals("only a finger feels ticks", emptyList<HapticFeedbackType>(), felt)
    }

    @Test fun `a new forecast leaves the hand where it is`() {
        var state by mutableStateOf(everything)
        compose.setContent { Now(state) }
        turnTo(4)
        val there = spoken.substringBefore(":")
        state = everything.copy(forecast = fresh(forecast.copy(hours = forecast.hours.map { it.copy(rainPct = 50) })))
        compose.waitForIdle()
        assertTrue(spoken, spoken.startsWith(there) && spoken.endsWith("50% chance of rain"))
    }

    // Warnings.

    private val warned = forecast.warnings.copy(status = WarningStatus.Active, active = listOf("Yellow warning of wind"))

    private val serious = forecast.copy(mood = Mood.Hazard, officialFirst = true)

    /** The first of them. There is another at the end, where it says what the numbers are made of. */
    private val official get() = compose.onAllNodes(hasText("Read the official warnings") and hasClickAction()).onFirst()

    @Test fun `on a serious day the official page comes first, with plain words and nothing to play with`() {
        show(everything.copy(forecast = fresh(serious.copy(warnings = warned))))
        ribbon.assertDoesNotExist()
        val all = compose.texts()
        assertTrue("$all", all.indexOf("Read the official warnings") < all.indexOf(forecast.headline.plain))
        assertEquals("once is enough", 1, all.count { it == "Yellow warning of wind" })
        assertEquals("once is enough", 1, all.count { it == "Read the official warnings" })
        for (joke in forecast.beside + forecast.headline + answers.answers.map { it.line!! }) assertFalse(joke.text in all)
        assertTrue("$all", all.containsAll(listOf("Next hours", "Now", "rain 10%", "gusts 11 mph")))
        compose.onNode(hasText("Read the official warnings") and hasClickAction()).performClick()
        assertEquals(listOf(forecast.warnings.url), opened)
    }

    @Test fun `a serious day shows snow and lightning, and not only to those who listen`() {
        val hours = forecast.hours.map { it.copy(snowPct = 80, lightningPct = 30) }
        show(everything.copy(forecast = fresh(serious.copy(hours = hours))))
        reads("snow 80%, lightning 30%")
    }

    /** Over four windy December days the forecast was at `hazard` half of the time, mostly for a 1 in 10 chance of a gust. */
    @Test fun `on a breezy day the sky stays, and the official page is one tap away under the headline`() {
        var state by mutableStateOf(everything.copy(forecast = fresh(forecast.copy(mood = Mood.Hazard))))
        compose.setContent {
            CompositionLocalProvider(LocalUriHandler provides uris) { Now(state) }
        }
        val replies = listOf(state, everything.copy(answers = fresh(answers.copy(mood = Mood.Hazard))))
        for (next in replies) {
            state = next
            compose.waitForIdle()
            val headline = compose.onNodeWithText(forecast.headline.plain).assertIsDisplayed().getUnclippedBoundsInRoot()
            val button = official.assertIsDisplayed()
            val howSure = compose.onNodeWithText("85% chance of rain from 5pm to 2am tomorrow").getUnclippedBoundsInRoot()
            val place = button.getUnclippedBoundsInRoot()
            assertTrue("$headline $place $howSure", headline.bottom <= place.top && place.bottom <= howSure.top)
            assertTrue("TalkBack goes from top to bottom", place.bottom <= ribbon.getUnclippedBoundsInRoot().top)
            button.performClick()
        }
        assertEquals(List(replies.size) { forecast.warnings.url }, opened)
        val all = texts(from = 0) + texts()
        for (joke in forecast.beside + forecast.headline + answers.answers.map { it.line!! }) assertFalse(joke.text in all)
    }

    @Test fun `on a breezy day somebody new finds the official page too`() {
        show(everything.copy(chosen = false, forecast = fresh(forecast.copy(mood = Mood.Hazard))))
        compose.onNodeWithText("This is for Greenwich. Where are you?").assertIsDisplayed()
        official.assertIsDisplayed().performClick()
        assertEquals(listOf(forecast.warnings.url), opened)
    }

    @Test fun `on any other day the official page does not push itself forward`() {
        show(everything.copy(forecast = fresh(forecast.copy(mood = Mood.Plain))))
        assertTrue(official.getUnclippedBoundsInRoot().top > ribbon.getUnclippedBoundsInRoot().bottom)
    }

    @Test fun `nothing turns dark while the forecast is on its way`() {
        val others = everything.copy(forecast = Screen.Loading, outlook = fresh(outlook.copy(mood = Mood.Hazard)))
        show(others, fresh(sky.copy(mood = Mood.Hazard)))
        compose.onNodeWithContentDescription("Loading").assertIsDisplayed()
        doesNotRead("Read the official warnings")
    }

    @Test fun `an old copy of a breezy day sums nothing up, and still leads to the official page`() {
        show(everything.copy(forecast = stale(forecast.copy(mood = Mood.Hazard))))
        compose.onNodeWithText("This forecast is too old to sum up.", substring = true).assertIsDisplayed()
        official.assertIsDisplayed()
        doesNotRead(forecast.headline.plain)
        doesNotRead("Dry until")
    }

    @Test fun `an old copy of a serious day still leads to the official page`() {
        show(everything.copy(forecast = stale(serious.copy(warnings = warned))))
        compose.onNodeWithText("Official warnings that were in force when we last managed to check").assertIsDisplayed()
        compose.onNodeWithText("This forecast is too old to sum up.", substring = true).assertIsDisplayed()
        compose.onNode(hasText("Read the official warnings") and hasClickAction()).assertIsDisplayed()
    }

    /** Without a forecast the server cannot rule a hazard out, so its other replies are as serious as in one. */
    @Test fun `a hazard without a forecast says that there is none, and that nobody has looked at the warnings`() {
        val failed = Screen.Failed(SERVER_ERROR)
        show(everything.copy(forecast = failed, outlook = fresh(outlook.copy(mood = Mood.Hazard)), answers = failed), fresh(sky.copy(mood = Mood.Hazard)))
        compose.onNodeWithText("There is no forecast to show.").assertIsDisplayed()
        compose.onNodeWithText("We have no recent check of the official warnings", substring = true).assertIsDisplayed()
        compose.onNodeWithText("Read the official warnings").assertDoesNotExist()
        assertEquals(1, texts().count { it == "Try again" })
    }

    @Test fun `a day of snow says snow, as a chance that may be higher`() {
        val dry = forecast.hours.map { it.copy(rainPct = 5, snowPct = 5) }
        val days = forecast.days.mapIndexed { n, day -> if (n in 1..2) day.copy(rainPct = 95, snowPct = 120 - 40 * n) else day }
        show(everything.copy(forecast = fresh(forecast.copy(days = days, hours = dry))))
        fun row(day: String) = compose.onNode(hasContentDescription("$day:", substring = true)).performScrollTo().fetchSemanticsNode()
            .config[SemanticsProperties.ContentDescription].single().substringAfter("degrees, ")
        assertEquals("at least 80% chance of snow", row("Tomorrow"))
        assertEquals("95% chance of rain, at least 40% chance of snow", row("Sunday"))
        assertEquals("35% chance of rain", row("Monday"))
    }

    @Test fun `the likeliest hour is the one of what it stands behind`() {
        // By the clock of the fixture, which is Greenwich in December: rain is likeliest at 2pm and snow at 6am.
        val hours = forecast.hours.map {
            when (it.at.toString().substringAfter('T').take(2)) {
                "14" -> it.copy(rainPct = 60, snowPct = 40)
                "06" -> it.copy(rainPct = 55, snowPct = 55)
                else -> it.copy(rainPct = 5, snowPct = 5)
            }
        }
        var rain by mutableStateOf(95)
        compose.setContent {
            val days = forecast.days.mapIndexed { n, day -> if (n == 1) day.copy(rainPct = rain, snowPct = 55) else day }
            Now(everything.copy(forecast = fresh(forecast.copy(days = days, hours = hours))))
        }
        fun tomorrow() = compose.onNode(hasContentDescription("Tomorrow:", substring = true)).performScrollTo().fetchSemanticsNode()
            .config[SemanticsProperties.ContentDescription].single().substringAfter("degrees, ")
        assertEquals("95% chance of rain, likeliest around 2pm, at least 55% chance of snow", tomorrow())
        rain = 60
        compose.waitForIdle()
        assertEquals("at least 55% chance of snow, likeliest around 6am", tomorrow())
    }

    @Test fun `without a forecast the outlook starts today`() {
        val today = outlook.parts.filter { it.from.toString().startsWith("2026-12-25") }.maxOf { it.rainPct!! }
        show(everything.copy(forecast = Screen.Failed(SERVER_ERROR)))
        reads("Next days")
        assertFalse("After that" in texts())
        compose.onNode(hasContentDescription("Today", substring = true) and hasContentDescription("up to $today%", substring = true)).performScrollTo().assertIsDisplayed()
    }

    @Test fun `even without a forecast there is a way to the official page`() {
        app.fixtures.instead["GET /v1/forecast"] = "broken"
        val state = NowViewModel(app.container).state.await("the page") { it.warningsUrl != null }
        show(state.copy(outlook = fresh(outlook.copy(mood = Mood.Hazard))))
        compose.onNodeWithText("Read the official warnings").performClick()
        assertEquals(listOf(forecast.warnings.url), opened)
    }

    @Test fun `a warning is quoted, never reworded, and gone after its end`() {
        val until = Fixtures.NOW + 2.hours
        val ending = everything.copy(forecast = fresh(forecast.copy(warnings = warned.copy(activeUntil = until))))
        var state by mutableStateOf(ending)
        compose.setContent { Now(state) }
        reads("Yellow warning of wind")
        reads("Official warnings in force")
        state = state.copy(forecast = Screen.Stale(ending.forecast.shown!!, Fixtures.NOW, until, ApiError.Offline))
        doesNotRead("Yellow warning of wind")
        doesNotRead("in force")
        reads("We have no recent check of the official warnings")
    }

    @Test fun `not being able to check for warnings is not the same as none`() {
        show(everything.copy(forecast = fresh(forecast.copy(warnings = forecast.warnings.copy(status = WarningStatus.Unknown)))))
        reads("We have no recent check of the official warnings")
    }

    @Test fun `the server's sentence about that is enough, on a day like any other and on a serious one`() {
        val line = "We could not check for official weather warnings, so please look for yourself."
        val unchecked = forecast.copy(warnings = forecast.warnings.copy(status = WarningStatus.NotConfigured), beside = listOf(Sentence(line, line)))
        var state by mutableStateOf(unchecked)
        compose.setContent { Now(everything.copy(forecast = fresh(state))) }
        for (next in listOf(unchecked.copy(mood = Mood.Plain), unchecked.copy(mood = Mood.Hazard, officialFirst = true))) {
            state = next
            reads(line)
            doesNotRead("We have no recent check")
        }
    }

    @Test fun `titles from an earlier check never stand there as if they were in force`() {
        val line = "We could not check for official weather warnings, so please look for yourself."
        val earlier = warned.copy(status = WarningStatus.Stale)
        show(everything.copy(forecast = fresh(serious.copy(warnings = earlier, beside = listOf(Sentence(line, line))))))
        compose.onNodeWithText("Yellow warning of wind").assertIsDisplayed()
        compose.onNodeWithText("Official warnings that were in force when we last managed to check").assertIsDisplayed()
    }

    @Test fun `an old copy does not promise that there are no warnings`() {
        show(everything.copy(forecast = stale(forecast)))
        reads("We have no recent check of the official warnings")
        doesNotRead("No official warnings")
    }

    // Somebody new.

    @Test fun `the first time it shows Greenwich, asks where they are, and asks for no permission`() {
        show(everything.copy(chosen = false))
        compose.onNodeWithText("The sky over Greenwich, right now. Where is yours?").assertIsDisplayed()
        compose.onNodeWithText(forecast.headline.text).assertDoesNotExist()
        assertNull(shadowOf(app).nextStartedActivity)
        compose.onNodeWithText("Postcode, town or village").performClick()
        assertEquals(listOf("place"), knocks.heard)
    }

    @Test fun `with a place they see how we did there, and the way to their garden`() {
        val receipts = fixture(Receipts.serializer(), "receipts")
        show(everything.copy(fortnight = fresh(receipts)))
        reads(receipts.score!!.text)
        compose.onNodeWithText("Find your garden").performScrollTo().performClick()
        compose.onNodeWithText("Not now").performScrollTo().performClick()
        assertEquals(listOf("garden", "welcomed"), knocks.heard)
    }

    @Test fun `on a serious day they find the same at the end, without the joke`() {
        val receipts = fixture(Receipts.serializer(), "receipts")
        var state by mutableStateOf(everything.copy(forecast = fresh(serious), fortnight = fresh(receipts)))
        compose.setContent { Now(state, knocks = knocks) }
        compose.onNode(hasScrollAction()).performScrollToIndex(1)
        val texts = texts()
        val order = listOf("Next hours", "Next days", receipts.score!!.plain, "About these numbers").map(texts::indexOf)
        assertEquals("$texts", order.filter { it >= 0 }.sorted(), order)
        compose.onNodeWithText("Find your garden").performScrollTo().performClick()
        assertEquals(listOf("garden"), knocks.heard)
        state = state.copy(fortnight = null)
        compose.waitForIdle()
        doesNotRead("Find your garden")
    }

    @Test fun `the picture of the fortnight is there in words, day by day`() {
        val receipts = fixture(Receipts.serializer(), "receipts")
        show(everything.copy(fortnight = fresh(receipts)))
        val words = compose.onNode(hasContentDescription("we said", substring = true)).performScrollTo()
            .fetchSemanticsNode().config[SemanticsProperties.ContentDescription].single()
        assertEquals(receipts.here.size, "we said".toRegex().findAll(words).count())
        assertTrue(words, "Thu 24 Dec: we said" in words && "it rained" in words && "it did not rain" in words && "not known" in words)
    }

    @Test fun `the way to the garden is there when the fortnight is not`() {
        show(everything.copy(fortnight = Screen.Failed(ApiError.Offline)))
        doesNotRead("The last fortnight here")
        compose.onNodeWithText("Find your garden").performScrollTo().performClick()
        assertEquals(listOf("garden"), knocks.heard)
    }

    @Test fun `before the first check of a place there is only the garden to offer`() {
        val receipts = fixture(Receipts.serializer(), "receipts")
        show(everything.copy(fortnight = fresh(receipts.copy(here = emptyList(), score = null))))
        doesNotRead("The last fortnight here")
        compose.onNodeWithText("Find your garden").performScrollTo().assertIsDisplayed()
    }

    // Where it comes from.

    private val oban = Place("Oban", PlaceKind.Settlement, CellPoint(56.41, -5.47))
    private fun know(change: (Whereabouts) -> Whereabouts) = runBlocking { app.container.whereabouts.update(change) }

    @Test fun `nobody has to choose a place, and then nobody is told how we did there`() {
        val state = NowViewModel(app.container).state.await("a forecast") { it.forecast is Screen.Fresh }
        assertEquals(AppContainer.GREENWICH.name, state.place.name)
        assertFalse(state.chosen)
        assertNull(state.fortnight)
        assertFalse("GET /v1/receipts" in app.fixtures.asked)
        assertFalse("the forecast has the way to the warnings", "GET /v1/regions" in app.fixtures.asked)
    }

    @Test fun `it asks about the place on the phone, and once about its last fortnight`() {
        know { it.copy(place = oban) }
        val now = NowViewModel(app.container)
        val state = now.state.await("a forecast and a fortnight") { it.forecast is Screen.Fresh && it.fortnight is Screen.Fresh }
        assertEquals("Oban", state.place.name)
        assertEquals(forecast, state.forecast.shown)
        now.welcomed()
        now.state.await("somebody who knows us") { it.fortnight == null }
        assertTrue(app.container.whereabouts.value.value.welcomed)
    }

    @Test fun `the answers are for the garden when it lies at the place on show`() {
        val patch = (fixture(PatchReply.serializer(), "patch") as PatchReply.Ready).patch
        know { it.copy(place = AppContainer.GREENWICH, garden = Garden(Pin(51.4779, -0.0015), patch = patch)) }
        val now = NowViewModel(app.container)
        val state = now.state.await("answers") { it.answers is Screen.Fresh }
        assertTrue(state.answers.shown!!.answers.any { it.usedPatch })
        assertFalse("GET /v1/answers" in app.fixtures.asked)
        now.lookAt(oban)
        val away = now.state.await("answers for Oban") { it.place.name == "Oban" && it.answers is Screen.Fresh }
        assertFalse(away.answers.shown!!.answers.any { it.usedPatch })
        assertEquals("the garden stays", patch, app.container.whereabouts.value.value.garden!!.patch)
    }

    @Test fun `answers for a garden say so`() {
        show(everything.copy(answers = fresh(answers.copy(answers = answers.answers.map { it.copy(usedPatch = it.kind == AnswerKind.Washing) }))))
        assertEquals(1, texts().count { "for your garden" in it })
    }

    @Test fun `without a connection or a copy it says so`() {
        app.fixtures.brokenWith = 0
        val state = NowViewModel(app.container).state.await("a failure") { it.forecast is Screen.Failed }
        assertEquals(Screen.Failed(ApiError.Offline), state.forecast)
    }
}
