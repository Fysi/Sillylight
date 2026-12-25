package app.sillylight.ui.now

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.Check
import app.sillylight.core.api.Receipts
import app.sillylight.core.load.Screen
import app.sillylight.core.time.DayLabel
import app.sillylight.ui.common.day
import app.sillylight.ui.common.words

/** For somebody who has just told us where they live: how we did there, and the way to their garden. */
@Composable
internal fun Fortnight(receipts: Screen<Receipts>, doors: NowDoors) {
    Surface(Modifier.fillMaxWidth().padding(bottom = 16.dp), shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.primaryContainer) {
        // It grows when the receipts arrive, and the day under it moves along.
        Column(Modifier.animateContentSize(MaterialTheme.motionScheme.defaultSpatialSpec()).padding(20.dp), Arrangement.spacedBy(12.dp)) {
            Part(receipts) { shown ->
                // Before the first check there is only the garden to offer.
                if (shown.value.here.none { it.happened != null }) return@Part
                Text(stringResource(R.string.now_fortnight), Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLargeEmphasized)
                shown.value.score?.let { Text(it.words, style = MaterialTheme.typography.bodyLarge) }
                Checks(shown.value.here.asReversed())
                Text(stringResource(R.string.now_fortnight_key), style = MaterialTheme.typography.bodySmall)
            }
            Text(stringResource(R.string.now_garden_why), style = MaterialTheme.typography.bodyLarge)
            @OptIn(ExperimentalLayoutApi::class)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(doors.garden, ButtonDefaults.shapes()) { Text(stringResource(R.string.now_find_garden)) }
                TextButton(doors.welcomed, ButtonDefaults.shapes()) { Text(stringResource(R.string.now_not_now)) }
            }
        }
    }
}

/** What we said as bars, oldest first, and under each what fell. A day that nobody could measure has a dash. */
@Composable
private fun Checks(days: List<Check>) {
    val ink = MaterialTheme.colorScheme.onPrimaryContainer
    val resources = LocalResources.current
    val words = remember(days, resources) {
        days.joinToString(" ") { day ->
            val what = when (day.happened) {
                true -> R.string.now_fortnight_rained
                false -> R.string.now_fortnight_dry
                null -> R.string.now_fortnight_unmeasured
            }
            resources.getString(what, resources.day(DayLabel.OnDate(day.date)), day.saidPct)
        }
    }
    Canvas(Modifier.fillMaxWidth().height(84.dp).semantics { contentDescription = words }) {
        val step = size.width / days.size
        val wide = (step - 4.dp.toPx()).coerceAtMost(20.dp.toPx())
        val dot = 5.dp.toPx()
        val ground = size.height - 4 * dot
        days.forEachIndexed { n, day ->
            val middle = step * (n + 0.5f)
            val area = Rect(middle - wide / 2, ground * (1 - day.saidPct / 100f), middle + wide / 2, ground)
            val corner = CornerRadius(minOf(4.dp.toPx(), area.width / 2, area.height))
            drawPath(Path().apply { addRoundRect(RoundRect(area, topLeft = corner, topRight = corner)) }, ink, alpha = 0.7f)
            val drop = Offset(middle, size.height - dot * 1.4f)
            when (day.happened) {
                true -> drawPath(drop(drop, dot), ink)
                false -> drawPath(drop(drop, dot), ink, style = Stroke(1.5.dp.toPx()))
                null -> drawLine(ink, drop - Offset(dot / 2, 0f), drop + Offset(dot / 2, 0f), 1.5.dp.toPx())
            }
        }
    }
}

/** A drop of water around [middle]. */
private fun drop(middle: Offset, radius: Float) = Path().apply {
    val top = middle.y - 1.9f * radius
    moveTo(middle.x, top)
    cubicTo(middle.x + 0.3f * radius, top + 0.8f * radius, middle.x + radius, middle.y - 0.6f * radius, middle.x + radius, middle.y)
    arcTo(Rect(middle, radius), 0f, 180f, false)
    cubicTo(middle.x - radius, middle.y - 0.6f * radius, middle.x - 0.3f * radius, top + 0.8f * radius, middle.x, top)
    close()
}
