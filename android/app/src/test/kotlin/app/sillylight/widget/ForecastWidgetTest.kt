package app.sillylight.widget

import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.core.view.descendants
import androidx.core.view.drawToBitmap
import androidx.glance.appwidget.ExperimentalGlanceRemoteViewsApi
import androidx.glance.appwidget.GlanceRemoteViews
import app.sillylight.Fixtures
import app.sillylight.R
import app.sillylight.app
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Mood
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.sky.skyPalette
import app.sillylight.core.sky.skyState
import app.sillylight.core.store.Copy
import app.sillylight.core.widget.forWidget
import app.sillylight.ui.fixture
import app.sillylight.ui.theme.SLATE
import com.github.takahirom.roborazzi.captureRoboImage
import kotlin.time.Duration.Companion.hours
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Builds the real `RemoteViews` and inflates them the way a launcher does. */
@OptIn(ExperimentalGlanceRemoteViewsApi::class)
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [37], qualifiers = "xhdpi")
class ForecastWidgetTest {
    private val forecast = fixture(Forecast.serializer(), "forecast")
    private val warned = forecast.copy(
        mood = Mood.Hazard,
        warnings = forecast.warnings.copy(status = WarningStatus.Active, active = listOf("Yellow warning of wind")),
    )

    /** From one by two cells to most of a home screen. */
    private val small = DpSize(130.dp, 60.dp)
    private val square = DpSize(160.dp, 170.dp)
    private val strip = DpSize(330.dp, 74.dp)
    private val wide = DpSize(330.dp, 150.dp)
    private val large = DpSize(330.dp, 260.dp)

    private fun content(forecast: Forecast = this.forecast, plainWords: Boolean = false): OnWidget {
        val says = Copy(forecast, Fixtures.NOW).forWidget(Fixtures.NOW, plainWords)!!
        return OnWidget.Forecast(says, skyPalette(skyState(says.cell, Fixtures.NOW, live = null)).seed.toArgb())
    }

    private fun drawn(content: OnWidget, size: DpSize): View {
        val views = runBlocking { GlanceRemoteViews().compose(app, size) { WidgetContent(content) }.remoteViews }
        val activity = Robolectric.buildActivity(ComponentActivity::class.java).setup().get()
        val parent = FrameLayout(activity)
        parent.addView(views.apply(activity, parent))
        val density = app.resources.displayMetrics.density
        activity.setContentView(parent, ViewGroup.LayoutParams((size.width.value * density).toInt(), (size.height.value * density).toInt()))
        shadowOf(Looper.getMainLooper()).idle()
        return parent
    }

    private fun View.texts() = (this as ViewGroup).descendants.filterIsInstance<TextView>().map { it.text.toString() }.toList()

    /** Nothing may be cut off, whatever the size. */
    private fun View.assertWhole() {
        for (text in (this as ViewGroup).descendants.filterIsInstance<TextView>()) {
            val layout = text.layout
            assertTrue("${text.text} does not fit", layout.height <= text.height && (0 until layout.lineCount).none { layout.getEllipsisCount(it) > 0 })
            var bottom = text.bottom
            var above = text.parent as ViewGroup
            while (above != this) {
                assertTrue("${text.text} ends at $bottom of ${above.height}", bottom <= above.height)
                bottom += above.top
                above = above.parent as ViewGroup
            }
        }
    }

    private fun picture(name: String, content: OnWidget = content()) {
        for ((shape, size) in listOf("small" to small, "square" to square, "strip" to strip, "wide" to wide, "large" to large)) {
            val view = drawn(content, size)
            view.captureRoboImage("build/outputs/roborazzi/widget-$name-$shape.png")
            view.assertWhole()
            assertTrue("$shape: ${view.texts()}", view.texts().containsAll(listOf("2°", "10% rain")) && view.texts().any { "9:12am" in it })
        }
    }

    @Test fun light() = picture("light")

    @Test @Config(qualifiers = "+night") fun dark() = picture("dark")

    @Test @Config(fontScale = 2f) fun `double text`() = picture("text-2x")

    @Test fun `a hazard`() = picture("hazard", content(warned))

    @Test @Config(sdk = [31]) fun `Android 12`() = picture("android12")

    @Test fun `the sentence is there whole, or not at all`() {
        for (size in listOf(square, strip, wide, large)) assertTrue("$size", forecast.headline.text in drawn(content(), size).texts())
        assertEquals(listOf("2°", "10% rain", "at 9:12am"), drawn(content(), small).texts())
    }

    @Test fun `it uses plain words when somebody asked for them`() {
        val texts = drawn(content(plainWords = true), wide).texts()
        assertTrue("$texts", forecast.headline.plain in texts)
    }

    @Test fun `a warning is quoted, and even the smallest one says that there is one`() {
        assertTrue(drawn(content(warned), wide).texts().any { it.startsWith("Yellow warning of wind") })
        val icons = (drawn(content(warned), small) as ViewGroup).descendants.filterIsInstance<ImageView>().mapNotNull { it.contentDescription }.toList()
        assertEquals(listOf("Official warning: Yellow warning of wind"), icons)
    }

    @Test fun `with a warning it wears neither the wallpaper nor the sky`() {
        val says = Copy(warned, Fixtures.NOW).forWidget(Fixtures.NOW, plainWords = false)!!
        val looks = listOf(null, 0xFFFF1493.toInt(), 0xFF3D8B37.toInt()).map { seed ->
            drawn(OnWidget.Forecast(says, seed), wide).drawToBitmap()
        }
        assertTrue(looks.all(looks[0]::sameAs))
        val corner = looks[0].getPixel(looks[0].width / 2, 8)
        assertEquals(SLATE.toArgb(), corner)
    }

    @Test fun `a number that we do not have is not zero`() {
        val unknown = forecast.copy(hours = forecast.hours.map { it.copy(tempC = null, rainPct = null) })
        assertEquals(listOf("?", "rain unknown", "at 9:12am"), drawn(content(unknown), small).texts())
    }

    @Test fun `without a forecast worth showing it says what to do`() {
        assertEquals(listOf(app.getString(R.string.widget_refresh)), drawn(OnWidget.TooOld, small).texts())
        assertEquals(listOf(app.getString(R.string.widget_choose)), drawn(OnWidget.NoPlace, small).texts())
        drawn(OnWidget.TooOld, wide).captureRoboImage("build/outputs/roborazzi/widget-too-old.png")
    }

    @Test fun `the list of widgets shows something like the real one`() {
        val activity = Robolectric.buildActivity(ComponentActivity::class.java).setup().get()
        activity.setContentView(activity.layoutInflater.inflate(R.layout.widget_preview, null), ViewGroup.LayoutParams(660, 300))
        shadowOf(Looper.getMainLooper()).idle()
        activity.findViewById<View>(android.R.id.background).captureRoboImage("build/outputs/roborazzi/widget-preview.png")
    }
}
