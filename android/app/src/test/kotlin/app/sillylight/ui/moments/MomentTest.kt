package app.sillylight.ui.moments

import androidx.compose.runtime.Composable
import androidx.compose.ui.test.junit4.v2.createComposeRule
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Moments
import app.sillylight.core.api.Sentence
import app.sillylight.core.install.MomentLabel
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.TABLET
import app.sillylight.ui.assertUsable
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import app.sillylight.ui.photograph
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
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
    private fun Screen(state: MomentState) = Dressed {
        MomentScreen(state, onRefresh = {}, onStop = {}, onAnsweredAboutNews = {}, onBack = {})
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
    @Test fun `too far`() = picture("moment-too-far", state(tooFar, name = null))
    @Test @Config(qualifiers = "+night") fun `too far in the dark`() = picture("moment-too-far-dark", state(tooFar, name = null))

    private fun picture(name: String, state: MomentState) {
        compose.setContent { Screen(state) }
        compose.letThemPaint()
        compose.photograph(name)
        compose.assertUsable()
    }
}
