package app.sillylight.ui

import androidx.compose.material3.ColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import app.sillylight.Fixtures
import app.sillylight.app
import app.sillylight.core.api.ApiJson
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.ProblemCode
import app.sillylight.core.load.Screen
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.sunPosition
import app.sillylight.ui.common.LocalPlainWords
import app.sillylight.ui.theme.SillylightTheme
import app.sillylight.ui.theme.wallpaperColours
import com.github.takahirom.roborazzi.captureRoboImage
import kotlin.time.Duration
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlinx.serialization.KSerializer
import org.junit.Assert.assertEquals

const val PHONE = "w411dp-h914dp-xhdpi"
const val SMALL_PHONE = "w320dp-h640dp-xhdpi"
const val SMALL_PHONE_ON_ITS_SIDE = "w640dp-h320dp-land-xhdpi"
const val TABLET = "w1000dp-h800dp-mdpi"

/** The sky over Greenwich at the time of the fixtures. */
val FIXTURE_SKY = SkyState(sunPosition(51.48, 0.0, Fixtures.NOW), cloudCover = 0.4, rainMmPerHour = 0.0, windMs = 3.0)

val SERVER_ERROR = ApiError.Refused(ProblemCode.UpstreamUnavailable, null, 5.minutes, "a1b2c3")

fun <T> fixture(serializer: KSerializer<T>, name: String): T = ApiJson.decodeFromString(serializer, app.fixtures.reply(name))

fun <T> fresh(value: T): Screen<T> = Screen.Fresh(value, Fixtures.NOW - 3.minutes, Fixtures.NOW)

fun <T> stale(value: T, age: Duration = 9.hours, error: ApiError? = ApiError.Offline): Screen<T> =
    Screen.Stale(value, Fixtures.NOW, Fixtures.NOW + age, error)

/** A screen as the app would dress it: in the colours of the wallpaper, and here that is the one Android begins with. */
@Composable
fun Dressed(colours: ColorScheme = wallpaperColours(), plainWords: Boolean = false, content: @Composable () -> Unit) {
    SillylightTheme(colours) {
        CompositionLocalProvider(LocalPlainWords provides plainWords, content = content)
    }
}

/** A picture for people to look at, in app/build/outputs/roborazzi. Nothing compares it with an older one. */
fun SemanticsNodeInteractionsProvider.photograph(name: String): SemanticsNodeInteraction =
    onRoot().also { it.captureRoboImage("build/outputs/roborazzi/$name.png") }

/** Everything that can be tapped has a name, room for a thumb if it is in sight, and no text is cut off. */
fun SemanticsNodeInteractionsProvider.assertUsable() {
    val faults = mutableListOf<String>()
    for (node in onAllNodes(hasClickAction()).fetchSemanticsNodes()) {
        val name = node.config.getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
            node.config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text }
        if (name.all(String::isBlank)) faults += "something to tap at ${node.boundsInRoot} has no name"
        val smallest = with(node.layoutInfo.density) { 48.dp.roundToPx() }
        val size = node.touchBoundsInRoot
        // Compose reports no more of it than is in sight, so what is scrolled away cannot be measured.
        if (node.boundsInRoot.height < node.size.height - 1 || node.boundsInRoot.width < node.size.width - 1) continue
        if (size.width < smallest - 1 || size.height < smallest - 1) faults += "$name is too small to tap: $size"
    }
    onRoot(useUnmergedTree = true).fetchSemanticsNode().withAll { node ->
        val layouts = mutableListOf<TextLayoutResult>()
        val isText = node.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action?.invoke(layouts) == true
        if (isText && layouts.any(::isCutOff)) faults += "cut off: ${layouts.first().layoutInput.text}"
        if (isText) layouts.flatMap(::brokenWords).forEach { faults += "broken in two: $it" }
    }
    assertEquals("", faults.joinToString("\n"))
}

/** Not `hasVisualOverflow`, which is also true for a short line in a wide space. */
private fun isCutOff(text: TextLayoutResult) = text.didOverflowHeight || (0 until text.lineCount).any { line ->
    text.isLineEllipsized(line) || text.getLineRight(line) > text.size.width + 1 || text.getLineLeft(line) < -1
}

/** Words that did not fit on a line of their own. Longer ones, such as a web address, may have to break somewhere. */
private fun brokenWords(text: TextLayoutResult): List<String> {
    val all = text.layoutInput.text.text
    return Regex("""\p{L}{1,14}""").findAll(all).filter { word ->
        (0 until text.lineCount - 1).any { text.getLineEnd(it) in word.range.first + 1..word.range.last }
    }.map { it.value }.toList()
}

/** Every text on the screen, in reading order. */
fun SemanticsNodeInteractionsProvider.texts(): List<String> = buildList {
    onRoot(useUnmergedTree = true).fetchSemanticsNode().withAll { node ->
        node.config.getOrNull(SemanticsProperties.Text)?.forEach { add(it.text) }
    }
}

private fun SemanticsNode.withAll(look: (SemanticsNode) -> Unit) {
    look(this)
    for (child in children) child.withAll(look)
}
