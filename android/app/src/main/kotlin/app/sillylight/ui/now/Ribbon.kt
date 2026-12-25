@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sillylight.ui.now

import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.day
import kotlin.math.roundToInt
import kotlin.time.Instant
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch

/**
 * The hours ahead in one picture: the light of the day from left to right, the temperature as a line in its likely range,
 * and the chance of rain as bars. A finger on it moves [hand], and with it the sky and every number.
 *
 * Dragging goes back to now on release. A tap, the buttons, the arrow keys and TalkBack stay where they went.
 */
@Composable
fun Ribbon(hand: DayHand, modifier: Modifier = Modifier) {
    val scope = rememberCoroutineScope()
    val motion = MaterialTheme.motionScheme
    val haptics = LocalHapticFeedback.current
    val currentHand by rememberUpdatedState(hand)
    var dragging by remember { mutableStateOf(false) }
    LaunchedEffect(hand) {
        snapshotFlow { hand.stop }.drop(1).collect { if (dragging) haptics.performHapticFeedback(HapticFeedbackType.SegmentTick) }
    }
    fun goTo(stop: Int) {
        scope.launch { currentHand.goTo(stop, motion.slowSpatialSpec()) }
    }

    val aim by remember(hand) { derivedStateOf { hand.aim } }
    val focus = remember { MutableInteractionSource() }
    val focused by focus.collectIsFocusedAsState()
    val inset = with(LocalDensity.current) { RIBBON_INSET.toPx() }
    fun fraction(x: Float, width: Int) = ((x - inset) / (width - 2 * inset)).coerceIn(0f, 1f)
    val stops = hand.line.stops.lastIndex
    val summary = summary(hand)
    val spoken = spoken(hand, aim)

    Box(
        modifier.fillMaxWidth().height(ribbonHeight())
            .border(3.dp, if (focused) MaterialTheme.colorScheme.primary else Color.Transparent, RIBBON_SHAPE)
            .clip(RIBBON_SHAPE)
            // Now is at the left edge, where a drag would otherwise mean "back".
            .systemGestureExclusion()
            .pointerInput(Unit) {
                detectHorizontalDragGestures(
                    onDragStart = {
                        dragging = true
                        haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
                    },
                    onDragEnd = { dragging = false; goTo(0) },
                    onDragCancel = { dragging = false; goTo(0) },
                ) { change, _ -> fraction(change.position.x, size.width).let { scope.launch { currentHand.follow(it) } } }
            }
            .pointerInput(Unit) {
                detectTapGestures { with(currentHand.line) { goTo(stop(time(fraction(it.x, size.width)))) } }
            }
            .onKeyEvent { event ->
                val to = when (event.key) {
                    Key.DirectionLeft -> aim - 1
                    Key.DirectionRight -> aim + 1
                    Key.MoveHome, Key.Escape -> if (aim == 0) return@onKeyEvent false else 0
                    else -> return@onKeyEvent false
                }
                if (to !in 0..stops) return@onKeyEvent false
                if (event.type == KeyEventType.KeyDown) goTo(to)
                true
            }
            .focusable(interactionSource = focus)
            .semantics(mergeDescendants = true) {
                contentDescription = summary
                stateDescription = spoken
                progressBarRangeInfo = ProgressBarRangeInfo(aim.toFloat(), 0f..stops.toFloat(), stops - 1)
                setProgress { goTo(it.roundToInt()); true }
            },
    ) {
        RibbonPicture(hand)
        RibbonMarker(hand, grown = dragging)
    }
}

/** The way without a finger on the picture. [hint] is what stands between the buttons while the hand rests on now. */
@Composable
fun RibbonButtons(hand: DayHand, modifier: Modifier = Modifier, hint: @Composable () -> Unit) {
    val scope = rememberCoroutineScope()
    val motion = MaterialTheme.motionScheme
    val aim by remember(hand) { derivedStateOf { hand.aim } }
    fun goTo(stop: Int) {
        scope.launch { hand.goTo(stop, motion.slowSpatialSpec()) }
    }
    Row(modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        FilledTonalIconButton({ goTo(aim - 1) }, IconButtonDefaults.shapes(), Modifier.size(48.dp), enabled = aim > 0) {
            Icon(painterResource(R.drawable.ic_now_earlier), stringResource(R.string.now_earlier))
        }
        Box(Modifier.weight(1f), Alignment.Center) {
            if (aim == 0) hint() else TextButton({ goTo(0) }) { Text(stringResource(R.string.now_back_to_now)) }
        }
        FilledTonalIconButton({ goTo(aim + 1) }, IconButtonDefaults.shapes(), Modifier.size(48.dp), enabled = aim < hand.line.stops.lastIndex) {
            Icon(painterResource(R.drawable.ic_now_later), stringResource(R.string.now_later))
        }
    }
}

/** What somebody sees at a glance, for those who listen. */
@Composable
private fun summary(hand: DayHand): String {
    val resources = LocalResources.current
    val line = hand.line
    val degrees = line.hours.mapNotNull { it.tempC.middle }
    val wettest = line.hours.filter { it.rainPct != null }.maxByOrNull { it.rainPct!! }
    val peak = wettest?.let { stringResource(R.string.now_ribbon_rain, it.rainPct!!, dayTime(hand, it.at)) }
    return remember(line, resources) {
        listOfNotNull(
            resources.getString(R.string.now_ribbon),
            if (degrees.isEmpty()) null else resources.getString(R.string.now_ribbon_degrees, resources.degrees(degrees.min()), resources.degrees(degrees.max())),
            peak,
        ).joinToString(" ")
    }
}

/** Like "Saturday, 3pm: 7 degrees, 35% chance of rain". */
@Composable
fun spoken(hand: DayHand, stop: Int): String {
    val at = hand.line.stops[stop.coerceAtMost(hand.line.stops.lastIndex)]
    return LocalResources.current.spokenHour(dayTime(hand, at), hand.line.hour(at))
}

/** Like "Now" or "Saturday, 3pm". */
@Composable
fun dayTime(hand: DayHand, at: Instant): String = if (hand.line.stop(at) == 0) stringResource(R.string.now_this_hour) else
    stringResource(R.string.now_day_time, LocalResources.current.day(hand.times.day(at, hand.line.now)), hand.times.clock(at))

private val RIBBON_SHAPE = RoundedCornerShape(28.dp)
