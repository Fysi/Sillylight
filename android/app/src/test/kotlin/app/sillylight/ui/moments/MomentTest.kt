package app.sillylight.ui.moments

import android.app.NotificationManager
import android.provider.Settings
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertRangeInfoEquals
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.requestFocus
import androidx.compose.ui.test.swipe
import androidx.compose.ui.text.TextLayoutResult
import app.sillylight.Fixtures
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Input
import app.sillylight.core.api.Moment
import app.sillylight.core.api.MomentState as MomentStateOnServer
import app.sillylight.core.api.Moments
import app.sillylight.core.api.Notice
import app.sillylight.core.api.NoticeKind
import app.sillylight.core.api.Sentence
import app.sillylight.core.api.SkyStep
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.install.asked
import app.sillylight.core.load.Screen
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.TABLET
import app.sillylight.ui.assertUsable
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import app.sillylight.ui.photograph
import app.sillylight.ui.stale
import app.sillylight.ui.texts
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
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
class MomentTest {
    @get:Rule val compose = createComposeRule()

    private val moments get() = fixture(Moments.serializer(), "moments").moments
    private val watched get() = moments[0]
    private val tooFar get() = moments[1]
    private fun state(moment: Moment, name: String? = "Barbecue") =
        MomentState(fresh(moment), MomentLabel(name, "Royal Observatory, Greenwich"), answeredAboutNews = true)

    @Composable
    private fun Screen(state: MomentState, onStop: () -> Unit = {}, onAnsweredAboutNews: () -> Unit = {}) = Dressed {
        MomentScreen(state, onRefresh = {}, onStop, onAnsweredAboutNews, onBack = {})
    }

    // Pictures.

    @Test fun light() = picture("moment-light", state(watched))
    @Test @Config(qualifiers = "+night") fun dark() = picture("moment-dark", state(watched))
    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `double text on the smallest phone`() = picture("moment-small-text-2x", state(watched))
    @Test @Config(qualifiers = TABLET) fun tablet() = picture("moment-tablet", state(watched))

    private val hourly get() = watched.copy(versions = invented(18, 12, watched.window.from, gloom = 0.4))
    private val four get() = invented(133, 2, watched.versions!!.covers.from, gloom = 0.45, stepH = 6)
        .let { watched.copy(versions = it, lines = listOf(line("${it.dry} of 133 versions stay dry from 6am to 6pm on Friday."))) }

    private fun line(words: String) = Sentence(words, words)

    @Test fun `hour by hour`() = picture("moment-hourly-light", state(hourly))
    @Test @Config(qualifiers = "+night") fun `hour by hour in the dark`() = picture("moment-hourly-dark", state(hourly))
    @Test fun `four systems`() = picture("moment-133-light", state(four))
    @Test @Config(qualifiers = "+night") fun `four systems in the dark`() = picture("moment-133-dark", state(four))
    @Test fun `one is chosen`() {
        compose.setContent { Screen(state(four)) }
        chooseWithTalkBack(40)
        compose.photograph("moment-chosen")
        compose.assertUsable()
    }

    private val collecting get() = watched.copy(versions = null, lines = listOf(line("We are still collecting the different versions of the forecast.")), dryPct = null)
    private val told get() = watched.copy(notices = listOf(Notice(NoticeKind.Settled, Fixtures.NOW - 30.hours, line("The forecast has settled on dry: 13 of 18 versions agree."))))

    @Test fun collecting() = picture("moment-collecting", state(collecting))
    @Test @Config(sdk = [37]) fun `the question about news`() {
        refused()
        picture("moment-news-question", state(told.copy(versions = null)).copy(answeredAboutNews = false))
    }
    @Test @Config(sdk = [31]) fun `on Android 12`() = picture("moment-android-12", state(watched))
    @Test fun `too far`() = picture("moment-too-far", state(tooFar, name = null))
    @Test @Config(qualifiers = "+night") fun `too far in the dark`() = picture("moment-too-far-dark", state(tooFar, name = null))

    private fun picture(name: String, state: MomentState) {
        compose.setContent { Screen(state) }
        compose.letThemPaint()
        compose.photograph(name)
        compose.assertUsable()
    }

    // The wall.

    private val wall get() = compose.onNode(hasContentDescription("versions of the forecast", substring = true))

    /** The wall listens once its skies are painted. */
    private fun waitForTheWall() = compose.waitUntil(10_000) {
        compose.onAllNodes(hasContentDescription("versions of the forecast", substring = true)).fetchSemanticsNodes().isNotEmpty()
    }

    private fun chooseWithTalkBack(place: Int) {
        waitForTheWall()
        wall.performSemanticsAction(SemanticsActions.SetProgress) { set -> assertTrue(set(place.toFloat())) }
        compose.waitForIdle()
    }

    private fun assertChosen(place: Int) = wall.assert(hasStateDescription("Version $place of 18"))

    @Test fun `to TalkBack the wall is one thing, with a summary and a value it can change`() {
        compose.setContent { Screen(state(watched)) }
        waitForTheWall()
        wall.assert(hasContentDescription("18 versions of the forecast, each as a small sky, from grim to glorious. 13 of 18 stay dry. The other 5 are writing a strongly worded letter."))
        wall.assertRangeInfoEquals(ProgressBarRangeInfo(0f, 0f..17f, 16))
        assertEquals(0, wall.fetchSemanticsNode().children.size)
        chooseWithTalkBack(17)
        assertChosen(18)
        assertTrue("${compose.texts()}", "Dry from 6am to 6pm." in compose.texts())
        chooseWithTalkBack(0)
        assertTrue("${compose.texts()}", "A washout from 6am to 6pm." in compose.texts() || "A washout from 6am to 12pm." in compose.texts())
    }

    @Test fun `a tap picks the sky under the finger`() {
        compose.setContent { Screen(state(watched)) }
        waitForTheWall()
        wall.performTouchInput { click(topLeft + Offset(20f, 20f)) }
        assertChosen(1)
        wall.performTouchInput { click(bottomRight - Offset(20f, 20f)) }
        assertChosen(18)
    }

    @Test fun `the buttons walk through the skies and stop at the ends`() {
        compose.setContent { Screen(state(watched)) }
        waitForTheWall()
        val grimmer = compose.onNodeWithContentDescription("A grimmer version")
        val better = compose.onNodeWithContentDescription("A more glorious version")
        grimmer.assertIsNotEnabled()
        better.performScrollTo().performClick()
        assertChosen(1)
        better.performClick()
        grimmer.performClick()
        assertChosen(1)
        grimmer.assertIsNotEnabled()
        chooseWithTalkBack(17)
        better.assertIsNotEnabled()
    }

    @Test fun `arrow keys walk along the wall and off its end`() {
        val passedOn = mutableListOf<Key>()
        compose.setContent {
            Box(Modifier.onKeyEvent { event -> false.also { if (event.type == KeyEventType.KeyDown) passedOn += event.key } }) { Screen(state(watched)) }
        }
        waitForTheWall()
        wall.requestFocus()
        fun press(key: Key) = wall.performKeyInput { pressKey(key) }
        press(Key.DirectionRight)
        assertChosen(1)
        press(Key.DirectionRight)
        assertChosen(2)
        press(Key.DirectionLeft)
        press(Key.DirectionDown)
        assertChosen(7)
        wall.assertIsFocused()
        press(Key.DirectionDown)
        assertChosen(13)
        assertEquals(emptyList<Key>(), passedOn)
        press(Key.DirectionDown)
        assertChosen(13)
        assertEquals("Android moves the focus when nobody wants the key", listOf(Key.DirectionDown), passedOn)
    }

    @Test fun `new versions change into each other and what is said changes with them`() {
        val after = watched.copy(versions = invented(17, 2, watched.versions!!.covers.from, gloom = 0.2, stepH = 6))
        var state by mutableStateOf(state(watched))
        compose.setContent { Screen(state) }
        chooseWithTalkBack(17)
        compose.mainClock.autoAdvance = false
        Snapshot.withMutableSnapshot { state = state(after) }
        repeat(12) {
            compose.mainClock.advanceTimeBy(50)
            Thread.sleep(5)
        }
        compose.photograph("moment-changing")
        compose.mainClock.autoAdvance = true
        compose.letThemPaint()
        wall.assertRangeInfoEquals(ProgressBarRangeInfo(0f, 0f..16f, 15))
        assertTrue("that sky is gone", "Tap a sky for its hours." in compose.texts())
        compose.photograph("moment-changed")
    }

    @Test fun `a finger that slides over the wall picks sky after sky, and feels every one`() {
        val hand = Hand()
        compose.setContent { CompositionLocalProvider(LocalHapticFeedback provides hand) { Screen(state(watched)) } }
        waitForTheWall()
        wall.performTouchInput { swipe(topLeft + Offset(20f, 20f), topRight + Offset(-20f, 20f)) }
        assertChosen(6)
        assertEquals(6, hand.ticks)
        wall.performTouchInput { swipe(topRight + Offset(-20f, 20f), topRight + Offset(-20f, 200f)) }
        assertChosen(6)
    }

    @Test fun `since their last visit it was`() {
        val before = invented(18, 2, watched.versions!!.covers.from, gloom = 0.6, stepH = 6)
        compose.setContent { Screen(state(watched).copy(before = before)) }
        waitForTheWall()
        assertTrue("It was ${before.dry} of 18 when you last looked." in compose.texts())
    }

    // The words.

    private fun texts(state: MomentState): List<String> {
        compose.setContent { Screen(state) }
        compose.waitForIdle()
        return compose.texts()
    }

    private fun List<String>.has(text: String) = assertTrue("$this", any { text in it })
    private fun List<String>.hasNo(text: String) = assertTrue("$this", none { text in it })

    @Test fun `what the skies cover is said when that is more than was asked for`() =
        texts(state(watched)).has("Each sky shows 6am to 6pm, because these forecasts come in steps of 6 hours.")

    @Test fun `every kind of sky is counted in words`() {
        val versions = watched.versions!!.copy(skies = listOf(listOf(SkyStep.Unknown, SkyStep.Dry), listOf(SkyStep.Washout, SkyStep.Dry), listOf(SkyStep.Damp, SkyStep.Wet), listOf(SkyStep.Damp, SkyStep.Damp), listOf(SkyStep.Dry, SkyStep.Dry)), of = 5, dry = 1)
        val texts = texts(state(watched.copy(versions = versions)))
        for (count in listOf("1 dry", "1 damp", "1 wet", "1 washed out", "1 with hours missing")) texts.has(count)
    }

    @Test fun `too far says when to look, once`() {
        val texts = texts(state(tooFar, name = null))
        texts.has("79 nights to go")
        texts.hasNo("We look again")
        assertEquals("$texts", 1, texts.count { "14 March" in it })
    }

    @Test fun `while collecting there is no count and no chance`() {
        val texts = texts(state(collecting))
        texts.has("The wall of versions goes up here when we have them.")
        texts.has("We look again at 1pm.")
        texts.hasNo("chance")
    }

    @Test fun `a chance without the rain forecast says what it is made from`() {
        val missing = watched.copy(missing = listOf(Input.Rain))
        texts(state(missing)).has("That comes from these versions alone")
    }

    /** As the server says it once the versions agree. */
    @Test fun `the count is as large in every headline`() {
        val sentence = "The forecast has settled on dry: 13 of 18 versions agree."
        compose.setContent { Screen(state(watched.copy(lines = listOf(line(sentence))))) }
        val layouts = mutableListOf<TextLayoutResult>()
        compose.onNode(hasText("13 of 18", substring = true)).performSemanticsAction(SemanticsActions.GetTextLayoutResult) { assertTrue(it(layouts)) }
        val text = layouts.single()
        val count = text.layoutInput.text.text.indexOf("13 of 18")
        fun height(at: Int) = text.getBoundingBox(at).height
        assertTrue("${text.layoutInput.text}", height(count) > 1.8f * height(0))
        assertEquals("on a line of its own", text.getLineForOffset(count), text.getLineForOffset(count - 1) + 1)
    }

    @Test fun `a chance that nobody can work out is not there`() = texts(state(watched.copy(dryPct = null))).hasNo("chance")

    @Test fun `a chance that is in the sentence already is not said twice`() =
        texts(state(watched.copy(lines = listOf(line("This is our final answer: a 70% chance of staying dry."))))).hasNo("Our own chance")

    @Test fun `yesterday's words are left out`() {
        val texts = texts(state(watched).copy(moment = stale(watched, 30.hours)))
        texts.hasNo("stay dry")
        texts.has("we have left out what we said")
    }

    @Test fun `one that is over says so and makes no promises`() {
        val texts = texts(state(watched).copy(moment = stale(watched, 8.days)))
        texts.has("Been and gone")
        for (promise in listOf("We look again", "Our own chance", "stay dry.")) texts.hasNo(promise)
    }

    @Test fun `one that the server has forgotten says so`() = texts(MomentState(fresh(null))).has("You are not watching this any more.")

    @Test fun `what we said is still there to read`() {
        val texts = texts(state(told))
        texts.has("What we have said so far")
        texts.has("The forecast has settled on dry")
        texts.has("Yesterday, 3:12am")
    }

    @Test fun `a state this version does not know is no reason to say nothing`() =
        texts(state(watched.copy(state = MomentStateOnServer.Unknown))).has("13 of 18")

    @Test fun `nothing is said twice`() {
        val texts = texts(state(told).copy(answeredAboutNews = false)).filter { it.length > 24 }
        assertEquals(texts.distinct(), texts)
    }

    @Test fun `stopping is asked about first`() {
        var stopped = 0
        compose.setContent { Screen(state(watched), onStop = { stopped++ }) }
        val button = compose.onNodeWithText("Stop watching")
        button.performScrollTo().performClick()
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(0, stopped)
        button.performScrollTo().performClick()
        compose.onAllNodesWithText("Stop watching")[1].performClick()
        assertEquals(1, stopped)
    }

    @Test fun `why it could not be stopped`() = texts(state(watched).copy(problem = ApiError.Offline)).has("We could not reach our server")

    // Notifications.

    private fun refused() = shadowOf(app.getSystemService(NotificationManager::class.java)).setNotificationsEnabled(false)

    @Test @Config(sdk = [31]) fun `Android 12 needs no permission, so nobody is asked`() {
        refused()
        val texts = texts(state(watched).copy(answeredAboutNews = false))
        texts.hasNo("Shall we tell you?")
        texts.has("Notifications are off")
    }

    @Test @Config(sdk = [37]) fun `the reason comes before Android's own question, and no is an answer`() {
        refused()
        var answered by mutableStateOf(false)
        compose.setContent { Screen(state(watched).copy(answeredAboutNews = answered), onAnsweredAboutNews = { answered = true }) }
        val texts = compose.texts()
        texts.has("At most three notifications for each moment")
        texts.has("its forecast also stays on your lock screen")
        assertTrue("in sight under the wall: $texts", texts.indexOf("Shall we tell you?") < texts.indexOf("13 dry"))
        texts.hasNo("Notifications are off")
        compose.onNodeWithText("Not now").performScrollTo().performClick()
        compose.waitForIdle()
        compose.texts().hasNo("Shall we tell you?")
        compose.texts().has("Notifications are off")
        compose.onNodeWithText("Notification settings").performScrollTo().performClick()
        val opened = shadowOf(app).nextStartedActivity
        assertEquals(Settings.ACTION_APP_NOTIFICATION_SETTINGS, opened.action)
        assertEquals(app.packageName, opened.getStringExtra(Settings.EXTRA_APP_PACKAGE))
    }

    @Test fun `with notifications on there is nothing to say about them`() {
        val texts = texts(state(watched).copy(answeredAboutNews = false))
        texts.hasNo("Shall we tell you?")
        texts.hasNo("Notifications are off")
    }

    // Where it comes from.

    private fun saveOne() = runBlocking { app.container.watch.start(watched.asked, MomentLabel("Barbecue", "Royal Observatory, Greenwich")) }

    @Test fun `it finds its moment and what they call it`() {
        saveOne()
        val state = MomentViewModel(app.container, "example-1").state.await("the moment") { (it.moment as? Screen.Fresh)?.value != null }
        assertEquals("Barbecue", state.label?.name)
    }

    @Test fun `the next visit starts from the wall they saw on this one`() {
        saveOne()
        assertNull(MomentViewModel(app.container, "example-1").state.await("the moment") { it.moment is Screen.Fresh }.before)
        val next = MomentViewModel(app.container, "example-1").state.await("the moment") { it.moment is Screen.Fresh }
        assertEquals(watched.versions, next.before)
    }

    @Test fun `a moment that an old copy does not have is asked for before it is called gone`() {
        saveOne()
        val asked = app.fixtures.asked.size
        val state = MomentViewModel(app.container, "example-9").state.await("an answer") { it.moment is Screen.Shown }
        assertNull((state.moment as Screen.Shown).value)
        assertEquals(listOf("GET /v1/moments"), app.fixtures.asked.drop(asked).distinct())
    }

    @Test fun `without a signal an old copy cannot call it gone`() {
        saveOne()
        app.fixtures.brokenWith = 0
        val model = MomentViewModel(app.container, "example-9")
        assertEquals(Screen.Failed(ApiError.Offline), model.state.await("the problem") { it.moment != Screen.Loading }.moment)
    }

    @Test fun `stopping goes back to the list, and says why if it cannot`() {
        saveOne()
        val model = MomentViewModel(app.container, "example-1")
        model.state.await("the moment") { it.moment is Screen.Fresh }
        app.fixtures.brokenWith = 0
        model.stop()
        model.state.await("the problem") { it.problem == ApiError.Offline }
        app.fixtures.brokenWith = null
        model.stop()
        val back = MutableStateFlow(false)
        CoroutineScope(Dispatchers.Main).launch { model.stopped.collect { back.value = true } }
        back.await("the way back") { it }
        assertTrue("DELETE /v1/moments/example-1" in app.fixtures.asked)
    }
}
