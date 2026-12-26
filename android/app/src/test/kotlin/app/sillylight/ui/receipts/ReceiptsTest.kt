package app.sillylight.ui.receipts

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import app.sillylight.AppContainer
import app.sillylight.Backend
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.MeasuredBy
import app.sillylight.core.api.RainEvent
import app.sillylight.core.api.Receipts
import app.sillylight.core.load.Screen
import app.sillylight.core.receipts.HomeQuestion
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
import app.sillylight.ui.stale
import app.sillylight.ui.texts
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.time.Duration.Companion.days
import okio.Buffer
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
class ReceiptsTest {
    @get:Rule val compose = createComposeRule()

    private val receipts get() = fixture(Receipts.serializer(), "receipts")

    @Composable
    private fun Receipts(
        state: Screen<Receipts>,
        plainWords: Boolean = false,
        asking: Asking = Asking.About(HomeQuestion.Frost),
        onAnswer: (HomeQuestion, Boolean) -> Unit = { _, _ -> },
    ) = Dressed(plainWords = plainWords) {
        ReceiptsScreen(ReceiptsState(state, asking = asking), onRefresh = {}, onAnswer, onSettings = {})
    }

    // Pictures.

    @Test fun light() = picture("receipts-light", fresh(receipts))

    @Test @Config(qualifiers = "+night") fun dark() = picture("receipts-dark", fresh(receipts))

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `double text on the smallest phone`() = picture("receipts-small-text-2x", fresh(receipts))

    @Test @Config(qualifiers = "w411dp-h2400dp-xhdpi") fun `all of it`() = picture("receipts-whole-light", fresh(receipts))

    @Test @Config(qualifiers = "w411dp-h2400dp-night-xhdpi") fun `all of it in the dark`() = picture("receipts-whole-dark", fresh(receipts))

    @Test @Config(qualifiers = "w320dp-h5000dp-xhdpi", fontScale = 2f)
    fun `all of it at double text`() = picture("receipts-whole-small-text-2x", fresh(receipts))

    @Test @Config(qualifiers = TABLET) fun tablet() = picture("receipts-tablet", fresh(receipts))

    @Test fun `nothing yet`() = picture("receipts-none", fresh(receipts.copy(here = emptyList(), worstMiss = null, score = null, region = emptyList())))

    private fun Receipts.onItsFirstDay() = copy(here = here.take(1), worstMiss = null, score = null, region = emptyList())

    @Test fun `the first day`() = picture("receipts-first-day", fresh(receipts.onItsFirstDay()))

    @Test fun offline() = picture("receipts-offline", stale(receipts))

    @Test fun failed() = picture("receipts-failed", Screen.Failed(SERVER_ERROR))

    private fun picture(name: String, state: Screen<Receipts>) {
        compose.setContent { Receipts(state) }
        compose.photograph(name)
        compose.assertUsable()
    }

    // The bill.

    /** What TalkBack says for the lines and the rows of the chart, in reading order. */
    private fun spoken(): List<String> = compose.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.ContentDescription))
        .fetchSemanticsNodes().flatMap { it.config[SemanticsProperties.ContentDescription] }

    private fun show(change: Receipts.() -> Receipts = { this }) = compose.setContent { Receipts(fresh(receipts.change())) }

    @Test fun `the worst miss comes before the lines, and says so`() {
        show()
        val texts = compose.texts()
        val worst = texts.indexOf("On Saturday we said 15%. It rained on people who believed us.")
        assertTrue("$texts", worst in 0 until texts.indexOf("DAY"))
        assertTrue("$texts", texts.indexOf("TOTAL") > worst)
        val print = texts.single { "We got the reversed lines wrong." in it }
        assertTrue(print, "0.2 mm of rain or more" in print && "Example gauge, 3.2 km away" in print && "Each line is 8am to 8pm." in print)
    }

    @Test fun `where the radar is the judge it says why the chances are lower than on the forecast screen`() {
        var here by mutableStateOf(receipts.here)
        compose.setContent { Receipts(fresh(receipts.copy(here = here))) }
        fun print() = compose.texts().single { "“Said” is the chance" in it }
        assertFalse(print(), "forecast screen" in print())
        here = here.map { it.copy(event = RainEvent(0.5, 12), measuredBy = MeasuredBy.Radar) }
        compose.waitForIdle()
        val said = "“Said” is the chance we had the evening before of 0.5 mm of rain or more. " +
            "The forecast screen shows the chance of 0.2 mm, which is higher. "
        assertTrue(print(), print().startsWith(said))
    }

    @Test fun `with no miss to tell there is no gap for one`() {
        show { onItsFirstDay() }
        val gap = compose.onNodeWithText("DAY", useUnmergedTree = true).getUnclippedBoundsInRoot().top -
            compose.onNodeWithText("Thu 24 Dec").getUnclippedBoundsInRoot().bottom
        assertTrue("$gap", gap < 30.dp)
    }

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `with double text a day has two lines, and they still stand in columns`() {
        show()
        for (words in listOf("Tue 22 Dec", "65%", "not measured yet", "Sat 19 Dec", "HAPPENED")) {
            val layouts = mutableListOf<TextLayoutResult>()
            compose.onNodeWithText(words, useUnmergedTree = true).performSemanticsAction(SemanticsActions.GetTextLayoutResult) { assertTrue(it(layouts)) }
            assertEquals(words, 1, layouts.single().lineCount)
        }
        fun right(words: String) = compose.onNodeWithText(words, useUnmergedTree = true).getUnclippedBoundsInRoot().right
        assertEquals(right("65%"), right("not measured yet"))
    }

    @Test fun `every line says what we said, what happened and whether we were wrong`() {
        show()
        val lines = spoken()
        assertTrue("$lines", "Thu 24 Dec: the chance of rain we gave was 30%. Then: not measured yet." in lines)
        assertTrue("$lines", "Wed 23 Dec: the chance of rain we gave was 20%. Then: stayed dry." in lines)
        assertTrue("$lines", "Sun 20 Dec: the chance of rain we gave was 10%. Then: stayed dry. by rain radar, for 0.5 mm or more" in lines)
        assertTrue("$lines", "Sat 19 Dec: the chance of rain we gave was 15%. Then: rained. We got this one wrong." in lines)
        assertTrue("$lines", "Tue 15 Dec: the chance of rain we gave was 35%. Then: cannot tell." in lines)
        assertEquals(3, lines.count { "wrong" in it })
    }

    @Test fun `replayed lines stand apart under their own name`() {
        show()
        val texts = compose.texts()
        val label = texts.indexOf("Worked out afterwards from archived forecasts.")
        for (check in receipts.here) {
            val line = texts.indexOfFirst { "${check.date.day} Dec" in it && " to " !in it }
            assertEquals("${check.date}", check.replayed, line > label)
        }
    }

    @Test fun `a fortnight of only one kind says which`() {
        show { copy(here = here.filter { it.replayed }, region = emptyList()) }
        assertEquals(1, compose.texts().count { it == "Worked out afterwards from archived forecasts." })
    }

    @Test fun `an old copy keeps its worst miss, with a date in place of the day we called it`() {
        compose.setContent { Receipts(stale(receipts, age = 2.days)) }
        val texts = compose.texts()
        assertTrue("$texts", "Sat 19 Dec: said 15%, rained." in texts)
        assertTrue("$texts", texts.none { "On Saturday" in it })
    }

    @Test fun `an old copy whose worst miss was replayed says so`() {
        compose.setContent { Receipts(stale(receipts.run { copy(here = here.filter { it.replayed }) }, age = 2.days)) }
        assertTrue("${compose.texts()}", "Sat 12 Dec, replayed: said 40%, rained." in compose.texts())
    }

    @Test fun `plain wording holds`() {
        compose.setContent { Receipts(fresh(receipts), plainWords = true) }
        assertTrue("On Saturday 19 December we gave rain a 15% chance, and it rained." in compose.texts())
    }

    @Test fun `an instrument this version does not know is not made up`() {
        show { copy(here = here.map { it.copy(measuredBy = it.measuredBy?.let { MeasuredBy.Unknown }) }, sources = emptyList()) }
        assertTrue(compose.texts().none { "km away" in it || "radar" in it })
        assertTrue(spoken().any { "measured by something else" in it })
    }

    @Test fun `nothing is said twice, and no sign of a format is left`() {
        show()
        val texts = compose.texts()
        // Only the label of what was replayed is needed in two places: on the bill, and over the chart.
        val sentences = texts.filter { it.length > 24 && it != "Worked out afterwards from archived forecasts." }
        assertEquals(sentences.distinct(), sentences)
        assertTrue("$texts", texts.none { "%%" in it || "$" in it })
    }

    @Test fun `with no lines yet it says what will be here and when`() {
        show { copy(here = emptyList(), worstMiss = null, score = null, region = emptyList()) }
        val texts = compose.texts()
        assertTrue("$texts", "Nothing to show yet." in texts && texts.any { "after the first evening" in it })
        assertTrue("$texts", texts.none { it == "TOTAL" || it == "SAID" || it == "Everywhere we forecast" })
    }

    // Everywhere.

    @Test fun `few days are counted and get no percentage`() {
        show()
        compose.onNodeWithText("Live").performScrollTo().performClick()
        val texts = compose.texts()
        assertTrue("$texts", "8 days so far. We wait for 30 before we show percentages, because until then they are mostly luck." in texts)
        assertTrue("$texts", "When we said about 60%, it rained 1 time out of 2." in texts)
        assertTrue("$texts", texts.none { "That is" in it || it == "Does 70% mean 70%?" || "average chance" in it })
        assertTrue("the replayed ones are gone", texts.none { "19" in it && "out of" in it })
    }

    @Test fun `readings that were left out are owned up to`() {
        show()
        assertTrue("${compose.texts()}", "We left out 12 readings, because the gauges missed too many minutes." in compose.texts())
        compose.onNodeWithText("Live").performScrollTo().performClick()
        assertTrue("none were", compose.texts().none { "left out" in it })
    }

    @Test fun `what counts as rain is only said again when it is something else`() {
        show { copy(region = region.map { it.copy(event = RainEvent(1.0, 6)) }) }
        assertTrue("${compose.texts()}", "Here rain means 1 mm or more in 6 hours." in compose.texts())
    }

    @Test fun `each row of the chart is a sentence, and the one next to 70 is written out`() {
        show()
        val seventy = "When we said about 68%, it rained 13 times out of 19. That is 68%."
        assertTrue(seventy in compose.texts())
        val rows = spoken().filter { "When we said" in it }
        assertEquals("$rows", 5, rows.size)
        assertTrue("$rows", rows[3].startsWith("$seventy The truth is probably between "))
        val sizes = rows.map { row -> Regex("between (\\d+)% and (\\d+)%").find(row)!!.groupValues.drop(1).map(String::toInt).let { (from, to) -> to - from } }
        assertTrue("20 days say less than 31: $sizes", sizes[2] > sizes[0])
    }

    private fun skill(pct: Double?): String {
        show { copy(region = listOf(region.single { it.replayed }.copy(skillPct = pct))) }
        return compose.texts().single { "always gives the average chance" in it }
    }

    @Test fun `better than a guess`() = assertTrue("took away 31% of their error" in skill(31.0))
    @Test fun `worse than a guess`() = skill(-12.4).let { assertTrue(it, "would have done better" in it && "12% larger" in it) }
    @Test fun `as good as a guess`() = assertTrue("just as well" in skill(-0.3))
    @Test fun `nothing to compare with`() = assertTrue("cannot compare" in skill(null))

    // The question.

    private val sent = CopyOnWriteArrayList<String>()

    /** The fixtures, with a note of what is sent to them. */
    private val container by lazy {
        val fixtures = app.fixtures.backend()
        val http = fixtures.http.newBuilder().apply {
            interceptors().add(0) { chain ->
                chain.request().body?.let { body -> sent += Buffer().also(body::writeTo).readUtf8() }
                chain.proceed(chain.request())
            }
        }.build()
        AppContainer(app, Backend(fixtures.url, http, fixtures.clock))
    }

    @Test fun `one tap sends the answer, and nobody is asked twice`() {
        val model = ReceiptsViewModel(container)
        model.state.await("the question") { it.asking == Asking.About(HomeQuestion.Frost) }
        model.answer(HomeQuestion.Frost, yes = false)
        model.answer(HomeQuestion.Frost, yes = false)
        model.state.await("thanks") { it.asking == Asking.Answered }
        val report = sent.single { "kind" in it }
        assertTrue(report, "no_frost_here" in report)
        assertEquals(1, app.fixtures.asked.count { it == "POST /v1/reports" })
        val later = ReceiptsViewModel(container).state.await("receipts") { it.receipts is Screen.Fresh }
        assertEquals(Asking.Nothing, later.asking)
    }

    @Test fun `an answer that did not get through can be given again`() {
        val model = ReceiptsViewModel(container)
        model.state.await("the question") { it.asking == Asking.About(HomeQuestion.Frost) }
        app.fixtures.brokenWith = 0
        model.answer(HomeQuestion.Frost, yes = true)
        model.state.await("the failure") { it.asking == Asking.About(HomeQuestion.Frost, error = ApiError.Offline) }
        app.fixtures.brokenWith = null
        model.answer(HomeQuestion.Frost, yes = true)
        model.state.await("thanks") { it.asking == Asking.Answered }
    }

    @Test fun `the question says what the answer is for`() {
        val answers = mutableListOf<Boolean>()
        compose.setContent { Receipts(fresh(receipts), onAnswer = { _, yes -> answers += yes }) }
        val about = "We use your answer to tune our sums for Royal Observatory, Greenwich, in private. It does not count towards any score here."
        assertTrue("${compose.texts()}", about in compose.texts())
        compose.onNodeWithText("Yes").performScrollTo().performClick()
        compose.onNodeWithText("No").performClick()
        assertEquals(listOf(true, false), answers)
    }

    // Where it comes from.

    @Test fun `it asks for the receipts of the place on the phone`() {
        val state = ReceiptsViewModel(app.container).state.await("receipts") { it.receipts is Screen.Fresh }
        assertEquals(receipts, (state.receipts as Screen.Fresh).value)
        assertEquals(listOf("GET /v1/receipts"), app.fixtures.asked)
    }
}
