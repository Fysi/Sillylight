package app.sillylight.ui.receipts

import androidx.compose.runtime.Composable
import androidx.compose.ui.test.junit4.v2.createComposeRule
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.Receipts
import app.sillylight.core.load.Screen
import app.sillylight.ui.Dressed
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
class ReceiptsTest {
    @get:Rule val compose = createComposeRule()

    private val receipts get() = fixture(Receipts.serializer(), "receipts")

    @Composable
    private fun Receipts(state: Screen<Receipts>, plainWords: Boolean = false) =
        Dressed(plainWords = plainWords) { ReceiptsScreen(state, onRefresh = {}, onSettings = {}) }

    // Pictures.

    @Test fun light() = picture("receipts-light", fresh(receipts))

    @Test @Config(qualifiers = "+night") fun dark() = picture("receipts-dark", fresh(receipts))

    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `double text on the smallest phone`() = picture("receipts-small-text-2x", fresh(receipts))

    @Test fun offline() = picture("receipts-offline", stale(receipts))

    @Test fun failed() = picture("receipts-failed", Screen.Failed(SERVER_ERROR))

    private fun picture(name: String, state: Screen<Receipts>) {
        compose.setContent { Receipts(state) }
        compose.photograph(name)
        compose.assertUsable()
    }

    // What it says.

    @Test fun `plain wording has the same facts without the joke`() {
        compose.setContent { Receipts(fresh(receipts), plainWords = true) }
        val miss = receipts.worstMiss!!
        val texts = compose.texts()
        assertTrue("$texts", miss.plain in texts && miss.text !in texts)
    }

    @Test fun `a day that nobody measured is not a dry day`() {
        val check = receipts.here.first().copy(happened = null, pending = false, measuredBy = null, replayed = false)
        compose.setContent { Receipts(fresh(receipts.copy(here = listOf(check)))) }
        val line = compose.texts().single { "we said ${check.saidPct}%" in it }
        assertTrue(line, line.endsWith("The measurements were not good enough to tell."))
    }

    @Test fun `what we said about another day is left out`() {
        compose.setContent { Receipts(stale(receipts, age = 1.days)) }
        assertTrue(receipts.worstMiss!!.text !in compose.texts())
    }

    // Where it comes from.

    @Test fun `it asks for the receipts of the place on the phone`() {
        val state = ReceiptsViewModel(app.container).state.await("receipts") { it is Screen.Fresh }
        assertEquals(receipts, (state as Screen.Fresh).value)
        assertEquals(listOf("GET /v1/receipts"), app.fixtures.asked)
    }
}
