package app.sillylight.ui.now

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Sky
import app.sillylight.core.load.Screen
import app.sillylight.core.now.DayLine
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.liveAt
import app.sillylight.core.time.LocalTimes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.Instant

/**
 * The hour that somebody has dragged the day to. The sky, the numbers and the ribbon all read it, so they cannot
 * disagree. At rest it is now, and moves on with the clock.
 */
@Stable
class DayHand(line: DayLine, val times: LocalTimes) {
    /** A newer forecast or a later minute does not move the hand. */
    var line: DayLine by mutableStateOf(line)

    private val start = line.now
    private val seconds = Animatable(0f)

    val at: Instant get() = timeOf(seconds.value)

    /** Which of the line's stops it is at. 0 is now. */
    val stop: Int get() = line.stop(at)

    /** The stop it is on its way to. Somebody who presses "later" three times means three hours, however fast they press. */
    val aim: Int get() = line.stop(timeOf(seconds.targetValue))

    val sky: SkyState get() = line.sky(at)

    suspend fun follow(fraction: Float) = seconds.snapTo(secondsTo(line.time(fraction)))

    suspend fun goTo(stop: Int, how: FiniteAnimationSpec<Float>) {
        // From where it is seen to be, which is not where it was left if the clock has moved on since.
        seconds.snapTo(secondsTo(at))
        seconds.animateTo(secondsTo(line.stops[stop.coerceIn(line.stops.indices)]), how)
    }

    private fun timeOf(seconds: Float) = line.time(line.fraction(start + seconds.toDouble().seconds))

    private fun secondsTo(time: Instant) = (time - start).inWholeMilliseconds / 1000f
}

/** Null when there is no forecast, or none for this hour. */
@Composable
fun rememberDayHand(forecast: Screen<Forecast>, sky: Screen<Sky>): DayHand? {
    if (forecast !is Screen.Shown) return null
    val (value, now) = forecast.value to forecast.now
    val live = sky.liveAt(now)
    val line = remember(value, now, live) { DayLine.of(value, now, live) } ?: return null
    return remember(value.cell) { DayHand(line, LocalTimes(value.timeZone)) }.also { it.line = line }
}
