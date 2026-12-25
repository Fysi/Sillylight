package app.sillylight.ui.patch

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import app.sillylight.Fixtures
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.GardenDay
import app.sillylight.core.api.Input
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.api.ProblemCode
import app.sillylight.core.api.Season
import app.sillylight.core.api.StandingOn
import app.sillylight.core.load.Screen
import app.sillylight.core.patch.Spot
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.fresh
import app.sillylight.ui.moments.Offer
import app.sillylight.ui.stale
import app.sillylight.ui.texts
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** What the screens say, and what happens when they are touched. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class PatchTest {
    @get:Rule val compose = createComposeRule()

    /** What was asked of the view model, in order. */
    private val heard = mutableListOf<String>()
    private var cross by mutableStateOf(OBSERVATORY)
    private val scan get() = Greenwich.around.scan

    private fun show(state: PatchState, plainWords: Boolean = false) = compose.setContent {
        Dressed(plainWords = plainWords) {
            PatchScreen(
                state, cross,
                PatchDoors(
                    lookAround = { pin, withinM -> heard += "look around $pin $withinM" },
                    search = { heard += "search" },
                    moveCross = { cross = it },
                    settle = { heard += "settle" },
                    confirm = { heard += "confirm" },
                    standOn = { heard += "stand on $it" },
                    show = { heard += "show $it" },
                    move = { heard += "move" },
                    makeAgain = { heard += "make again" },
                    keepOld = { heard += "keep old" },
                    forget = { heard += "forget" },
                    retry = { heard += "retry" },
                    now = { heard += "now" },
                ),
            )
        }
    }

    private fun tap(text: String) = compose.onNodeWithText(text).performScrollTo().performClick()
    private fun says(vararg wanted: String) = compose.texts().let { texts -> for (text in wanted) assertTrue("$text is not in $texts", texts.any { text in it }) }

    // Where to begin.

    @Test fun `it begins at the middle of the postcode that the forecast is for`() {
        val middle = Pin(51.4769, 0.0005)
        show(PatchState.Start(Place("SE10 8XJ", PlaceKind.Postcode, CellPoint(51.48, 0.0), middle)))
        tap("Start from SE10 8XJ")
        tap("Find another postcode")
        assertEquals(listOf("look around $middle null", "search"), heard)
    }

    @Test fun `a town has no middle to begin at, so then a postcode is asked for`() {
        show(PatchState.Start(Place("Greenwich", PlaceKind.Settlement, CellPoint(51.48, 0.0))))
        compose.onAllNodesWithText("Start from", substring = true).assertCountEquals(0)
        tap("Find it by postcode")
        tap("Try it on the Royal Observatory")
        assertEquals(listOf("search", "look around $OBSERVATORY null"), heard)
    }

    @Test fun `what is sent and kept is said before anything is`() {
        show(PatchState.Start(null))
        says("Your pin goes to our server to make the picture and the answer, and is not kept there.")
    }

    // Finding the spot.

    private fun placing(more: PatchState.More = PatchState.More.NotNeeded, replaces: Boolean = false) =
        PatchState.Placing(Greenwich.around, more, withinM = null, replaces = replaces)

    /** How far the cross has gone, to the east and to the north. */
    private fun gone(): Pair<Double, Double> = (scan.spotOf(cross) to scan.spotOf(OBSERVATORY)).let { (now, then) ->
        now.rightM - then.rightM to then.downM - now.downM
    }

    @Test fun `the pin can be placed with buttons alone, half a metre at a time`() {
        show(placing())
        repeat(3) { compose.onNodeWithContentDescription("Half a metre east").performClick() }
        compose.onNodeWithContentDescription("Half a metre north").performClick()
        val (east, north) = gone()
        assertEquals(1.5, east, 0.05)
        assertEquals(0.5, north, 0.05)
        compose.onNodeWithContentDescription("Half a metre west").performClick()
        compose.onNodeWithContentDescription("Half a metre south").performClick()
        assertEquals(1.0, gone().first, 0.05)
        assertEquals(0.0, gone().second, 0.05)
        tap("This is the spot")
        assertEquals(List(6) { "settle" } + "confirm", heard)
    }

    @Test fun `the ground follows the finger, so the cross goes the other way`() {
        show(placing())
        compose.onNodeWithContentDescription("The area from above", substring = true).performTouchInput {
            swipe(center, center.copy(x = center.x + width / 4f, y = center.y + width / 8f))
        }
        val (east, north) = gone()
        assertTrue("$east", east in -11.0..-8.0)
        assertTrue("$north", north in 4.0..5.5)
        assertEquals("once, when the finger is up", listOf("settle"), heard)
    }

    @Test fun `a finger that is faster than the screen loses nothing`() {
        // Never composed again, as when several moves come in one frame.
        compose.setContent { Dressed { PatchScreen(placing(), OBSERVATORY, PatchDoors(moveCross = { cross = it })) } }
        compose.onNodeWithContentDescription("The area from above", substring = true).performTouchInput {
            swipe(center, center.copy(x = center.x + width / 4f))
        }
        assertTrue("${gone()}", gone().first in -11.0..-8.0)
    }

    @Test fun `the cross stays on the scan`() {
        cross = scan.pinAt(Spot(0.2, 0.2))
        show(placing())
        repeat(3) { compose.onNodeWithContentDescription("Half a metre west").performClick() }
        assertEquals(0.0, scan.spotOf(cross).rightM, 0.05)
    }

    @Test fun `what is under the cross is there in words`() {
        show(placing())
        says("Under the cross: the ground.", "Nearest roof: 5 m south.", "flown 2018 to 2020")
        cross = scan.pinAt(scan.spotOf(cross).moved(0.0, -9.0))
        compose.waitForIdle()
        says("Under the cross: a roof, ")
    }

    @Test fun `at the end of the scan it says so`() {
        show(placing(PatchState.More.NotThere, replaces = true))
        says("The scan ends here.")
        tap("Keep the old patch")
        assertEquals(listOf("keep old"), heard)
    }

    // Waiting, and what can go wrong.

    @Test fun `there is always a way out`() {
        var state by mutableStateOf<PatchState>(PatchState.Failed(ApiError.Offline, replaces = false))
        compose.setContent { Dressed { PatchScreen(state, cross, PatchDoors(forget = { heard += "$state" })) } }
        tap("Start again")
        state = PatchState.Waiting(PatchState.Step.Scan, wait = null, busy = false, replaces = false)
        compose.waitForIdle()
        tap("Start again")
        state = placing()
        compose.waitForIdle()
        tap("Start again")
        state = PatchState.NotCovered(replaces = false)
        compose.waitForIdle()
        tap("Try another spot")
        assertEquals(4, heard.size)
    }

    @Test fun `where there is no scan it says why, and what still works`() {
        show(PatchState.NotCovered(replaces = false))
        says("Wales, Northern Ireland, Orkney and the sea", "The forecast, the questions and your moments work here all the same.")
    }

    @Test fun `a wait says how long and why`() {
        var state by mutableStateOf(PatchState.Waiting(PatchState.Step.Scan, 40.hours / 3600, busy = false, replaces = false))
        compose.mainClock.autoAdvance = false
        compose.setContent { Dressed { PatchScreen(state, cross, PatchDoors()) } }
        says("for the first time", "We ask again in 40 seconds. You can leave and come back.")
        state = state.copy(wait = 300.hours / 3600, busy = true)
        compose.mainClock.advanceTimeByFrame()
        says("we have to wait our turn", "We ask again in 5 minutes.")
    }

    // The sun and the clock.

    private fun dial() = compose.onNodeWithContentDescription("Time of day")
    private fun dialSays() = dial().fetchSemanticsNode().config.getOrNull(SemanticsProperties.StateDescription).orEmpty()

    @Test fun `the dial says the time, the light and the sun`() {
        show(Greenwich.march())
        assertEquals("12:05pm. Mostly in the shade. Sun 38° up in the south", dialSays())
    }

    @Test fun `a switch or TalkBack moves the sun a quarter of an hour at a time`() {
        show(Greenwich.march())
        val range = dial().fetchSemanticsNode().config[SemanticsProperties.ProgressBarRangeInfo]
        val quarter = (range.range.endInclusive - range.range.start) / (range.steps + 1)
        assertEquals(15f, quarter, 0.5f)
        dial().performSemanticsAction(SemanticsActions.SetProgress) { set -> assertTrue(set(range.current + 4 * quarter)) }
        compose.waitForIdle()
        assertEquals("1:05pm. Mostly in the sun. Sun 37° up in the south", dialSays())
    }

    @Test fun `a finger across the picture takes the sun with it`() {
        show(Greenwich.march())
        compose.onNodeWithContentDescription("A model of your spot", substring = true).performTouchInput {
            swipe(center, center.copy(x = center.x + width / 4f))
        }
        compose.waitForIdle()
        val hour = Regex("(\\d+)(:\\d+)?pm").find(dialSays())?.groupValues?.get(1)?.toInt() ?: 0
        assertTrue(dialSays(), hour in 2..3)
    }

    @Test fun `the day plays once, in six seconds, and goes back to where it was`() {
        compose.mainClock.autoAdvance = false
        show(Greenwich.march())
        compose.mainClock.advanceTimeByFrame()
        val before = dialSays()
        compose.onNodeWithContentDescription("Play the day").performClick()
        compose.mainClock.advanceTimeBy(1_000)
        assertTrue(dialSays(), "am" in dialSays())
        compose.onNodeWithContentDescription("Stop").assertIsDisplayed()
        compose.mainClock.advanceTimeBy(4_000)
        assertTrue(dialSays(), "pm" in dialSays())
        compose.mainClock.advanceTimeBy(1_500)
        assertEquals(before, dialSays())
        compose.onNodeWithContentDescription("Play the day").assertIsDisplayed()
    }

    @Test fun `a finger on the picture stops the day`() {
        compose.mainClock.autoAdvance = false
        show(Greenwich.march())
        compose.mainClock.advanceTimeByFrame()
        compose.onNodeWithContentDescription("Play the day").performClick()
        compose.mainClock.advanceTimeBy(3_000)
        compose.onNodeWithContentDescription("A model of your spot", substring = true).performTouchInput {
            swipe(center, center.copy(x = center.x + 60f), durationMillis = 100)
        }
        compose.mainClock.advanceTimeBy(300)
        val stopped = dialSays()
        compose.mainClock.advanceTimeBy(2_000)
        assertEquals(stopped, dialSays())
    }

    @Test fun `any day of this year and the next can be chosen`() {
        show(Greenwich.made())
        tap("Longest day")
        tap("Shortest day")
        compose.onNodeWithContentDescription("Another day").performClick()
        compose.onNodeWithText("December 17, 2026", substring = true, useUnmergedTree = true).performClick()
        compose.onNodeWithText("Show it").performClick()
        assertEquals(listOf("show 2027-06-21", "show 2027-12-22", "show 2026-12-17"), heard)
    }

    @Test fun `the day the sun comes back is one tap away`() {
        show(Greenwich.made())
        tap("See it on Friday 19 March 2027")
        assertEquals(listOf("show 2027-03-19"), heard)
    }

    // What it says.

    @Test fun `the chair is on the picture and in words`() {
        show(Greenwich.march())
        says("Put the chair 2.5 m north of the pin", "9 h 20 min of sun there in all", "of the sky is open above the pin")
        compose.onNodeWithContentDescription("The best place for a chair is marked, 2.5 m north of the pin.", substring = true).assertExists()
    }

    @Test fun `a patch that was just made leads on to a day worth watching`() {
        var state by mutableStateOf(Greenwich.made().copy(next = Offer("New Year's Day", LocalDate(2027, 1, 1))))
        compose.setContent { Dressed { PatchScreen(state, cross, PatchDoors(watch = { heard += "watch $it" })) } }
        tap("Watch the forecast for New Year's Day")
        assertEquals(listOf("watch 2027-01-01"), heard)
        state = Greenwich.made()
        compose.waitForIdle()
        assertTrue(compose.texts().none { "Watch the forecast" in it })
    }

    @Test fun `gaps in the scan are said next to the picture`() {
        show(Greenwich.overhead())
        says("Gaps in the scan: 72% covered")
    }

    @Test fun `under it or on top is for the user to say`() {
        show(Greenwich.overhead())
        tap("On the ground, under it")
        assertEquals("that is where they are already", emptyList<String>(), heard)
        tap("On top, on the roof or terrace")
        assertEquals(listOf("stand on ${StandingOn.Roof}"), heard)
    }

    @Test fun `a full scan of an open spot has neither`() {
        show(Greenwich.made())
        val texts = compose.texts()
        assertTrue("$texts", texts.none { "Gaps in" in it || "you sit" in it })
    }

    @Test fun `what we said about another day is left out`() {
        val state = Greenwich.made().copy(day = stale(Greenwich.december, age = 1.days), sun = Greenwich.sun("2026-12-26", Fixtures.NOW + 1.days))
        show(state)
        val texts = compose.texts()
        for (line in Greenwich.december.lines) assertFalse("$texts", line.text in texts)
        says("Updated 24 hours ago.", "The sun comes back between Saturday 13 February 2027 and Friday 19 March 2027.")
    }

    private fun with(change: GardenDay.() -> GardenDay) = Greenwich.made().let { it.copy(day = fresh(Greenwich.december.change())) }

    @Test fun `a season this version does not know is said to be unknown`() {
        show(with { copy(season = Season.Unknown, missing = listOf(Input.Cloud)) })
        says("We cannot say how this changes through the year.", "Not available: cloud.")
    }

    @Test fun `an old forecast behind today's sun says its age`() {
        show(with { copy(oldestAt = Fixtures.NOW - 11.hours, calibrated = false) })
        says("The oldest number here is 11 hours old.", "The usual forecast is late")
    }

    @Test fun `without a signal the shade still works, and it says what is missing`() {
        show(Greenwich.made().copy(day = Screen.Failed(ApiError.Offline)))
        says("We could not reach our server.", "In the shade")
        tap("Try again")
        assertEquals(listOf("retry"), heard)
    }

    @Test fun `a patch that is too old for the server can be made again`() {
        show(Greenwich.made().copy(skylines = null, picture = PatchState.Picture.Asking, sun = null, day = Screen.Loading))
        tap("Make it again")
        assertEquals(listOf("make again"), heard)
    }

    /** The day after the server got a new version, when the phone still has what the old one said. */
    @Test fun `yesterday's answer does not hide that the patch is too old`() {
        val tooOld = ApiError.Refused(ProblemCode.PatchOutdated, null, null, null)
        show(Greenwich.made().copy(day = stale(Greenwich.december, age = 1.days, error = tooOld)))
        compose.onAllNodesWithText("Try again").assertCountEquals(0)
        tap("Make it again")
        assertEquals(listOf("make again"), heard)
    }

    @Test fun `a patch that works is not made again for nothing`() {
        show(Greenwich.made())
        compose.onAllNodesWithText("Make it again").assertCountEquals(0)
    }

    @Test fun `deleting asks first`() {
        show(Greenwich.made())
        tap("Delete this patch")
        compose.onNodeWithText("they cannot come back", substring = true).assertIsDisplayed()
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(emptyList<String>(), heard)
        tap("Delete this patch")
        compose.onNodeWithText("Delete").performClick()
        assertEquals(listOf("forget"), heard)
    }

    @Test fun `Now answers about the patch, and is one tap away`() {
        show(Greenwich.made())
        tap("See today's answers for this patch")
        assertEquals(listOf("now"), heard)
    }

    @Test fun `the day on show is marked`() {
        show(Greenwich.march())
        compose.onNodeWithContentDescription("Another day").performScrollTo().assertIsOn()
        says("Saturday 20 March 2027")
    }
}
