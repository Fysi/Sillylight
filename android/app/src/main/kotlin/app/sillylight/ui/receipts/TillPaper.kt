package app.sillylight.ui.receipts

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import app.sillylight.core.receipts.Paper
import app.sillylight.ui.sky.toColor
import kotlin.math.floor

/** The colours of the paper that the content is printed on. */
val LocalPaper = staticCompositionLocalOf { Paper.Light }

/** A strip of till paper, torn off at both ends. It comes out of the printer once, line by line. */
@Composable
fun TillPaper(narrow: Boolean, content: @Composable ColumnScope.() -> Unit) {
    val paper = if (isSystemInDarkTheme()) Paper.Dark else Paper.Light
    var printed by rememberSaveable { mutableStateOf(false) }
    val out = remember { Animatable(if (printed) 1f else 0f) }
    LaunchedEffect(Unit) {
        out.animateTo(1f, tween(1_300, easing = LineByLine))
        printed = true
    }
    CompositionLocalProvider(LocalPaper provides paper, LocalContentColor provides paper.ink.toColor()) {
        Column(
            // As wide as paper gets, in the middle of a tablet.
            Modifier.fillMaxWidth().wrapContentWidth().widthIn(max = 440.dp).fillMaxWidth()
                .shadow(3.dp, TornPaper, clip = true).background(paper.paper.toColor())
                // Only the length changes, so that every line stands where it will stay.
                .layout { measurable, constraints ->
                    val whole = measurable.measure(constraints)
                    layout(whole.width, (whole.height * out.value).toInt()) { whole.place(0, 0) }
                }
                .padding(horizontal = if (narrow) 12.dp else 20.dp, vertical = 28.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            content = content,
        )
    }
}

private val LineByLine = Easing { time ->
    val lines = time * 16
    val line = floor(lines)
    (line + ((lines - line) * 2).coerceAtMost(1f)) / 16
}

/** Small teeth, uneven like those of a cutter that has seen better days. Always the same ones. */
private object TornPaper : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        val teeth = (size.width / with(density) { 9.dp.toPx() }).toInt().coerceAtLeast(1)
        val wide = size.width / teeth
        fun depth(tooth: Int) = wide * (0.45f + 0.3f * ((tooth * 7) % 5) / 4)
        return Outline.Generic(
            Path().apply {
                moveTo(0f, depth(0))
                for (tooth in 0 until teeth) {
                    lineTo((tooth + 0.5f) * wide, 0f)
                    lineTo((tooth + 1) * wide, depth(tooth))
                }
                lineTo(size.width, size.height - depth(teeth))
                for (tooth in teeth downTo 1) {
                    lineTo((tooth - 0.5f) * wide, size.height)
                    lineTo((tooth - 1) * wide, size.height - depth(tooth))
                }
                close()
            },
        )
    }
}

@Composable
fun DashedLine(double: Boolean = false) {
    val ink = LocalPaper.current.faint.toColor()
    Canvas(Modifier.fillMaxWidth().height(if (double) 6.dp else 2.dp)) {
        val dashes = PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 4.dp.toPx()))
        for (y in if (double) listOf(1.dp.toPx(), size.height - 1.dp.toPx()) else listOf(size.height / 2)) {
            drawLine(ink, Offset(0f, y), Offset(size.width, y), 1.5.dp.toPx(), pathEffect = dashes)
        }
    }
}

/**
 * Every bill has one. The bars are the chances on it, so no two fortnights look alike, and a short bill has them more
 * than once. It says nothing new.
 */
@Composable
fun BarCode(chances: List<Int>) {
    val ink = LocalPaper.current.ink.toColor()
    Canvas(Modifier.fillMaxWidth().height(44.dp)) {
        // A thin bar and a gap after each, as in the ones on food.
        val bars = List(maxOf(chances.size, 14)) { chances[it % chances.size] }
        val unit = size.width / bars.sumOf { it / 20 + 4 }
        var x = 0f
        for (chance in bars) {
            val wide = (chance / 20 + 1) * unit
            drawRect(ink, Offset(x, 0f), Size(wide, size.height))
            drawRect(ink, Offset(x + wide + unit, 0f), Size(unit * 0.6f, size.height))
            x += wide + 3 * unit
        }
    }
}
