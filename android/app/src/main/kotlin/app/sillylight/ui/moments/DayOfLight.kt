package app.sillylight.ui.moments

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import app.sillylight.core.api.CellPoint
import app.sillylight.core.moments.DayAndHours
import app.sillylight.core.moments.daylight
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.sky.toColor

/**
 * A bar for every hour from midnight to [until], in the light of that hour at that place. The hours of [chosen] stand
 * tall. It says nothing about the weather, and the words beside it have the hours.
 */
@Composable
fun DayOfLight(chosen: DayAndHours, times: LocalTimes, cell: CellPoint, until: Int, modifier: Modifier = Modifier) {
    val dark = isSystemInDarkTheme()
    val light = remember(chosen.date, times, cell, dark) { daylight(chosen.date, cell, times, dark).map { it.toColor() } }
    Canvas(modifier) {
        val step = size.width / until
        val width = step * 0.7f
        for (hour in 0 until until) {
            val height = if (hour in chosen.from until chosen.to) size.height else size.height * 0.4f
            val at = Offset(hour * step + (step - width) / 2, (size.height - height) / 2)
            drawRoundRect(light[hour], at, Size(width, height), CornerRadius(width / 2))
        }
    }
}
