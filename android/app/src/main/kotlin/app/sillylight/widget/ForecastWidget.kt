package app.sillylight.widget

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.graphics.Typeface
import android.text.StaticLayout
import android.text.TextPaint
import android.text.format.DateFormat
import android.util.TypedValue
import android.util.TypedValue.COMPLEX_UNIT_DIP
import android.util.TypedValue.COMPLEX_UNIT_SP
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.ColorFilter
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.GlanceTheme
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.LocalContext
import androidx.glance.LocalSize
import androidx.glance.action.actionStartActivity
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.appWidgetBackground
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.provideContent
import androidx.glance.appwidget.updateAll
import androidx.glance.background
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.padding
import androidx.glance.layout.size
import androidx.glance.layout.width
import androidx.glance.material3.ColorProviders
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextStyle
import app.sillylight.MainActivity
import app.sillylight.R
import app.sillylight.container
import app.sillylight.core.sky.skyPalette
import app.sillylight.core.sky.skyState
import app.sillylight.core.time.LocalTimes
import app.sillylight.core.widget.WidgetSays
import app.sillylight.core.widget.forWidget
import app.sillylight.ui.theme.SLATE
import app.sillylight.ui.theme.skyColorScheme
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext

/** What the widget shows, from the app's own copy of the forecast. It never waits for the network. */
sealed interface OnWidget {
    data object NoPlace : OnWidget
    data object TooOld : OnWidget

    /** [seed] is the colour of the sky, or null for the colours of the wallpaper. */
    class Forecast(val says: WidgetSays, val seed: Int?) : OnWidget
}

suspend fun Context.onWidget(): OnWidget = with(container) {
    val cell = whereabouts.value.value.place?.cell ?: return OnWidget.NoPlace
    val question = api.forecast(cell)
    val now = clock.now()
    val copy = withContext(Dispatchers.IO) { replies.load(question.key, question.serializer, now) }
    val says = copy?.forWidget(now, settings.value.value.plainWords) ?: return OnWidget.TooOld
    OnWidget.Forecast(says, skyPalette(skyState(cell, now, live = null)).seed.toArgb().takeUnless { settings.value.value.wallpaperColours })
}

/** The same, and arranges the next drawing for when this one stops being true. */
private suspend fun Context.toDraw(): OnWidget = onWidget().also { content ->
    if (content is OnWidget.Forecast) redrawWidgetsIn(content.says.until - container.clock.now())
}

/** Glance keeps a drawing alive for a while and does not start another one meanwhile, so that one has to be told. */
private val redraws = MutableStateFlow(0)

suspend fun Context.redrawWidgets() {
    if (!hasWidgets()) return
    redraws.update { it + 1 }
    ForecastWidget().updateAll(this)
}

fun Context.hasWidgets(): Boolean =
    AppWidgetManager.getInstance(this).getAppWidgetIds(ComponentName(this, ForecastWidgetReceiver::class.java)).isNotEmpty()

class ForecastWidget : GlanceAppWidget(errorUiLayout = R.layout.widget_message) {
    // The real size, because what fits also depends on how large somebody has set their text.
    override val sizeMode = SizeMode.Exact

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val first = context.toDraw()
        provideContent {
            val content by remember { redraws.map { context.toDraw() } }.collectAsState(first)
            WidgetContent(content)
        }
    }
}

@Composable
internal fun WidgetContent(content: OnWidget) {
    val forecast = content as? OnWidget.Forecast
    val seed = forecast?.seed
    val colours = when {
        forecast?.says?.isSevere == true -> SEVERE
        seed == null -> GlanceTheme.colors
        else -> remember(seed) {
            ColorProviders(light = skyColorScheme(seed, dark = false, contrast = 0.0), dark = skyColorScheme(seed, dark = true, contrast = 0.0))
        }
    }
    GlanceTheme(colours) {
        Box(
            GlanceModifier.fillMaxSize().appWidgetBackground().background(GlanceTheme.colors.primaryContainer)
                .cornerRadius(android.R.dimen.system_app_widget_background_radius)
                .clickable(actionStartActivity<MainActivity>()).padding(horizontal = SIDE, vertical = 6.dp),
            contentAlignment = Alignment.CenterStart,
        ) {
            when (content) {
                OnWidget.NoPlace -> Label(LocalContext.current.getString(R.string.widget_choose), 14)
                OnWidget.TooOld -> Label(LocalContext.current.getString(R.string.widget_refresh), 14)
                is OnWidget.Forecast -> Forecast(content.says)
            }
        }
    }
}

/** The sentence whole or not at all: half of "Dry until about 5pm, then rain" is wrong. */
@Composable
private fun Forecast(says: WidgetSays) {
    val context = LocalContext.current
    val room = LocalSize.current.run { DpSize(width - SIDE * 2, height - 12.dp) }
    // The numbers grow with the user's text size only a little, or there would be no room left for the sentence.
    val limit = if (room.height >= 94.dp) 1.3f else 1f
    val scale = context.fontScale.coerceAtMost(limit)
    val beside = DpSize(room.width - 88.dp * scale, room.height - 18.dp * scale)
    val below = DpSize(room.width, room.height - 60.dp * scale)
    val words = listOfNotNull(says.warning, says.sentence)
    for (some in listOf(words, words.take(1)).distinct()) {
        val text = some.joinToString("\n")
        val (wide, tall) = listOf(beside, below).map { context.sizeFor(text, it) }
        if (wide > 0 && wide >= tall) return Wide(says, text, wide, if (room.height >= 72.dp * scale) 40 else 28, limit)
        if (tall > 0) return Tall(says, text, tall, limit)
    }
    Small(says)
}

@Composable
private fun Wide(says: WidgetSays, text: String, size: Int, degrees: Int, limit: Float) = Row(verticalAlignment = Alignment.CenterVertically) {
    Column {
        Temperature(says, capped(degrees, limit))
        Rain(says, capped(14, limit))
    }
    Spacer(GlanceModifier.width(16.dp))
    Column(GlanceModifier.defaultWeight()) {
        Label(text, size, FontWeight.Medium)
        Updated(says, limit)
    }
}

@Composable
private fun Tall(says: WidgetSays, text: String, size: Int, limit: Float) = Column {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Temperature(says, capped(28, limit))
        Spacer(GlanceModifier.width(12.dp))
        Rain(says, capped(14, limit))
    }
    Label(text, size, FontWeight.Medium)
    Updated(says, limit)
}

private val Context.fontScale get() = resources.configuration.fontScale

/** A text size that grows with the user's, but no further than [limit] times. */
@Composable
private fun capped(size: Int, limit: Float): Int = LocalContext.current.fontScale.let { (size * minOf(it, limit) / it).toInt() }

/** One row of a home screen has no room for larger text, and half a number helps nobody. */
@Composable
private fun Small(says: WidgetSays) = Row(verticalAlignment = Alignment.CenterVertically) {
    val context = LocalContext.current
    val rain = capped(13, limit = 1f)
    if (says.warning == null) {
        Temperature(says, capped(24, limit = 1f))
    } else {
        Image(
            ImageProvider(R.drawable.ic_now_warning), context.getString(R.string.widget_warning, says.warning), GlanceModifier.size(24.dp),
            colorFilter = ColorFilter.tint(GlanceTheme.colors.onPrimaryContainer),
        )
    }
    Spacer(GlanceModifier.width(8.dp))
    Column {
        Row {
            if (says.warning != null) {
                Temperature(says, rain)
                Spacer(GlanceModifier.width(6.dp))
            }
            Rain(says, rain)
        }
        Label(context.getString(R.string.widget_at, says.clock()), capped(12, limit = 1f))
    }
}

@Composable
private fun Temperature(says: WidgetSays, size: Int) {
    val context = LocalContext.current
    Label(says.tempC?.let { context.getString(R.string.degrees, it) } ?: "?", size, FontWeight.Medium)
}

@Composable
private fun Rain(says: WidgetSays, size: Int) {
    val context = LocalContext.current
    Label(says.rainPct?.let { context.getString(R.string.widget_rain, it) } ?: context.getString(R.string.widget_rain_unknown), size, FontWeight.Medium)
}

/** The time and not the age, which would be wrong a minute later. */
@Composable
private fun Updated(says: WidgetSays, limit: Float) =
    Label(LocalContext.current.getString(R.string.widget_updated, says.clock()), capped(12, limit))

@Composable
private fun WidgetSays.clock() = LocalTimes(timeZone).clock(at, DateFormat.is24HourFormat(LocalContext.current))

@Composable
private fun Label(text: String, size: Int, weight: FontWeight = FontWeight.Normal) =
    Text(text, style = TextStyle(GlanceTheme.colors.onPrimaryContainer, size.sp, weight))

/** The largest size in which the whole [text] fits, or 0. A home screen draws with the same font as we measure with. */
private fun Context.sizeFor(text: String, room: DpSize): Int {
    val (width, height) = listOf(room.width, room.height).map { TypedValue.applyDimension(COMPLEX_UNIT_DIP, it.value, resources.displayMetrics).toInt() }
    if (width <= 0) return 0
    // Smaller than what somebody asked for, if it has to be, but never smaller than anybody else sees.
    val smallest = (14 / fontScale.coerceAtLeast(1f)).roundToInt()
    return (28 downTo smallest).firstOrNull { size ->
        val paint = TextPaint().apply {
            textSize = TypedValue.applyDimension(COMPLEX_UNIT_SP, size.toFloat(), resources.displayMetrics)
            typeface = Typeface.create(Typeface.SANS_SERIF, 500, false)
        }
        text.split(' ', '\n').all { paint.measureText(it) <= width } &&
            StaticLayout.Builder.obtain(text, 0, text.length, paint, width).build().height <= height
    } ?: 0
}

private val SIDE = 12.dp

/** The two that a widget wears, as at the top of the screen that it leads to. */
private val SEVERE = ColorProviders(lightColorScheme(primaryContainer = SLATE, onPrimaryContainer = Color.White))
