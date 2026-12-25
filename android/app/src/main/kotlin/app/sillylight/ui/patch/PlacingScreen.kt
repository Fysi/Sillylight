@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sillylight.ui.patch

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.Pin
import app.sillylight.core.patch.Cover
import app.sillylight.core.patch.Scan
import app.sillylight.core.patch.Spot
import app.sillylight.core.sky.SunPosition
import kotlin.math.roundToInt

/** The area from above under a cross that stays where it is. The picture moves, by finger or by button. */
@Composable
fun PlacingScreen(state: PatchState.Placing, cross: Pin, doors: PatchDoors) = PatchPage(doors.settings) { room ->
    val scan = state.around.scan
    fun move(from: Pin, eastM: Double, northM: Double): Pin {
        val to = scan.spotOf(from).moved(eastM, northM)
        return scan.pinAt(Spot(to.rightM.coerceIn(0.0, scan.surface.widthM), to.downM.coerceIn(0.0, scan.surface.heightM))).also(doors.moveCross)
    }
    val plan = @Composable { modifier: Modifier -> Plan(state, cross, ::move, doors.settle, modifier) }
    val controls = @Composable { modifier: Modifier ->
        Column(modifier.verticalScroll(rememberScrollState()).padding(top = 12.dp, bottom = 16.dp), Arrangement.spacedBy(12.dp)) {
            Text(stringResource(R.string.patch_place_title), Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmallEmphasized)
            Nudges { eastM, northM ->
                move(cross, eastM, northM)
                doors.settle()
            }
            // Under the buttons, which would otherwise move whenever this takes another line.
            Under(scan, scan.spotOf(cross))
            Button(
                doors.confirm, modifier = Modifier.fillMaxWidth().heightIn(min = ButtonDefaults.MediumContainerHeight),
                shapes = ButtonDefaults.shapesFor(ButtonDefaults.MediumContainerHeight),
            ) { Text(stringResource(R.string.patch_confirm), style = MaterialTheme.typography.titleMediumEmphasized) }
            // Under this one for the same reason.
            Edge(state.more)
            AboutTheScan(state)
            WayOut(state.replaces, doors)
        }
    }
    if (room.isWide) {
        Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
            plan(Modifier.weight(1f).fillMaxHeight().padding(start = 16.dp, bottom = 16.dp).clip(MaterialTheme.shapes.extraLarge))
            controls(Modifier.weight(1f).padding(end = 24.dp))
        }
    } else {
        Column {
            plan(Modifier.fillMaxWidth().height(minOf(room.width, room.height * 0.52f)))
            controls(Modifier.widthIn(max = 640.dp).align(Alignment.CenterHorizontally).padding(horizontal = 20.dp))
        }
    }
}

@Composable
private fun ColumnScope.AboutTheScan(state: PatchState.Placing) {
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    state.withinM?.let {
        val metres = it.roundToInt().coerceAtLeast(1)
        Text(LocalResources.current.getQuantityString(R.plurals.patch_located_within, metres, metres), style = MaterialTheme.typography.bodyMedium)
    }
    Text(
        stringResource(R.string.patch_survey, state.around.scan.survey.name, state.around.scan.survey.flown) + " " +
            stringResource(R.string.patch_plan_light),
        style = MaterialTheme.typography.bodySmall, color = quiet,
    )
}

/** @param move takes the cross from a pin so many metres to the east and to the north, and says where it ended up */
@Composable
private fun Plan(
    state: PatchState.Placing, cross: Pin, move: (from: Pin, eastM: Double, northM: Double) -> Pin, onSettle: () -> Unit, modifier: Modifier,
) {
    val scan = state.around.scan
    // The sun comes up over the picture when it opens, which shows at once what stands up and what lies flat.
    val height = remember { Animatable(4f) }
    val spring = MaterialTheme.motionScheme.slowEffectsSpec<Float>()
    LaunchedEffect(Unit) { height.animateTo(PLAN_SUN_HEIGHT, spring) }
    val image by rememberReliefImage(state.around, patch = null, sun = { SunPosition(height.value.toDouble(), PLAN_SUN_BEARING) }, rise = { 0f })

    var widthM by remember { mutableFloatStateOf(START_WIDTH_M) }
    var widthPx by remember { mutableFloatStateOf(1f) }
    val currentCross by rememberUpdatedState(cross)
    val currentMove by rememberUpdatedState(move)
    val currentOnSettle by rememberUpdatedState(onSettle)
    fun zoom(by: Float) {
        widthM = (widthM / by).coerceIn(CLOSEST_M, FURTHEST_M)
    }
    val described = stringResource(R.string.patch_plan_described)
    Box(modifier) {
        Canvas(
            Modifier.fillMaxSize().clipToBounds()
                .onSizeChanged { widthPx = it.width.toFloat() }
                .semantics { contentDescription = described }
                .pointerInput(Unit) {
                    awaitEachGesture {
                        awaitFirstDown(requireUnconsumed = false)
                        // Kept here, because a finger can move several times before the next frame is composed.
                        var at = currentCross
                        do {
                            val event = awaitPointerEvent()
                            val (pan, zoom) = event.calculatePan() to event.calculateZoom()
                            if (zoom != 1f) zoom(zoom)
                            if (pan != Offset.Zero) {
                                val perPx = widthM / widthPx.toDouble()
                                at = currentMove(at, -pan.x * perPx, pan.y * perPx)
                            }
                            event.changes.forEach { it.consume() }
                        } while (event.changes.any { it.pressed })
                        currentOnSettle()
                    }
                },
        ) {
            val perM = size.width / widthM
            image?.let { shown ->
                // For a moment after the next piece has come this is still the one before.
                val spot = shown.scan.spotOf(cross)
                drawImage(
                    shown.pixels,
                    dstOffset = IntOffset((size.width / 2 - spot.rightM * perM).roundToInt(), (size.height / 2 - spot.downM * perM).roundToInt()),
                    dstSize = IntSize((shown.scan.surface.widthM * perM).roundToInt(), (shown.scan.surface.heightM * perM).roundToInt()),
                    filterQuality = FilterQuality.Medium,
                )
            }
            cross((PATCH_REACH_M * perM).toFloat())
        }
        if (image == null) LoadingIndicator(Modifier.align(Alignment.Center))
        North(scan.gridNorthDeg, Modifier.align(Alignment.TopEnd).padding(12.dp))
        Scale(widthPx / widthM, Modifier.align(Alignment.BottomStart).padding(12.dp))
        Column(Modifier.align(Alignment.BottomEnd).padding(8.dp)) {
            Press(R.drawable.ic_patch_closer, R.string.patch_closer) { zoom(ZOOM_STEP) }
            Press(R.drawable.ic_patch_further, R.string.patch_further) { zoom(1 / ZOOM_STEP) }
        }
    }
}

/** The cross, and round it the circle that the answer will be about. */
private fun DrawScope.cross(radius: Float) {
    for ((colour, extra) in listOf(INK to 2.5.dp.toPx(), Color.White to 0f)) {
        drawCircle(colour, radius, style = Stroke(2.dp.toPx() + extra))
        for (way in listOf(Offset(1f, 0f), Offset(-1f, 0f), Offset(0f, 1f), Offset(0f, -1f))) {
            drawLine(colour, center + way * 4.dp.toPx(), center + way * 16.dp.toPx(), 2.5.dp.toPx() + extra, StrokeCap.Round)
        }
    }
}

@Composable
private fun North(gridNorthDeg: Double, modifier: Modifier) = Surface(modifier, CircleShape, MaterialTheme.colorScheme.surface.copy(alpha = 0.88f)) {
    Column(Modifier.rotate(-gridNorthDeg.toFloat()).padding(horizontal = 10.dp, vertical = 6.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Icon(painterResource(R.drawable.ic_patch_north), contentDescription = null, Modifier.size(18.dp))
        Text(stringResource(R.string.patch_north_letter), style = MaterialTheme.typography.labelLargeEmphasized)
    }
}

@Composable
private fun Scale(pxPerM: Float, modifier: Modifier) = Surface(modifier, MaterialTheme.shapes.small, MaterialTheme.colorScheme.surface.copy(alpha = 0.88f)) {
    val metres = if (pxPerM * 10 < with(LocalDensity.current) { 48.dp.toPx() }) 20 else if (pxPerM * 10 > with(LocalDensity.current) { 140.dp.toPx() }) 5 else 10
    val ink = MaterialTheme.colorScheme.onSurface
    Column(Modifier.padding(horizontal = 10.dp, vertical = 6.dp)) {
        Text(stringResource(R.string.patch_scale, metres), style = MaterialTheme.typography.labelLarge)
        Canvas(Modifier.size(with(LocalDensity.current) { (pxPerM * metres).toDp() }, 6.dp)) {
            drawLine(ink, Offset(0f, size.height / 2), Offset(size.width, size.height / 2), 2.dp.toPx())
            for (x in listOf(0f, size.width)) drawLine(ink, Offset(x, 0f), Offset(x, size.height), 2.dp.toPx())
        }
    }
}

/** What the cross is on, and for those who cannot see the picture what is near it. */
@Composable
private fun Under(scan: Scan, spot: Spot) {
    val resources = LocalResources.current
    val above = scan.above(spot)
    val up = resources.metres(above ?: 0.0)
    val under = when (scan.covers.at(spot)) {
        Cover.Unknown -> stringResource(R.string.patch_under_hole)
        Cover.Roof -> stringResource(R.string.patch_under_roof, up)
        Cover.Tree -> stringResource(R.string.patch_under_tree, up)
        Cover.Ground -> if ((above ?: 0.0) >= 0.5) stringResource(R.string.patch_under_low, up) else stringResource(R.string.patch_under_ground)
    }
    // Looks at every cell, so not for every frame of a drag.
    val near = remember(scan, (spot.rightM * 2).roundToInt(), (spot.downM * 2).roundToInt()) {
        listOf(Cover.Roof to R.string.patch_nearest_roof, Cover.Tree to R.string.patch_nearest_tree)
            .mapNotNull { (cover, words) -> scan.nearest(cover, spot)?.let { resources.getString(words, resources.way(it)) } }
    }
    Column(Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }) {
        Text(under, style = MaterialTheme.typography.titleMedium)
        if (near.isNotEmpty()) Text(near.joinToString(" "), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun Nudges(onNudge: (eastM: Double, northM: Double) -> Unit) = FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
    Press(R.drawable.ic_patch_west, R.string.patch_nudge_west) { onNudge(-NUDGE_M, 0.0) }
    Press(R.drawable.ic_patch_north, R.string.patch_nudge_north) { onNudge(0.0, NUDGE_M) }
    Press(R.drawable.ic_patch_south, R.string.patch_nudge_south) { onNudge(0.0, -NUDGE_M) }
    Press(R.drawable.ic_patch_east, R.string.patch_nudge_east) { onNudge(NUDGE_M, 0.0) }
    Text(stringResource(R.string.patch_nudges), Modifier.align(Alignment.CenterVertically), style = MaterialTheme.typography.bodyMedium)
}

@Composable
private fun Press(icon: Int, name: Int, onClick: () -> Unit) {
    val haptics = LocalHapticFeedback.current
    FilledTonalIconButton(
        {
            haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
            onClick()
        },
        shapes = IconButtonDefaults.shapes(),
    ) { Icon(painterResource(icon), stringResource(name)) }
}

@Composable
private fun Edge(more: PatchState.More) {
    val words = when (more) {
        PatchState.More.NotNeeded -> return
        PatchState.More.Asking -> R.string.patch_more_asking
        PatchState.More.NotThere -> R.string.patch_more_not_there
        PatchState.More.Failed -> R.string.patch_more_failed
    }
    Text(stringResource(words), Modifier.semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.bodyMedium)
}

/** As much as a small garden needs. */
private const val START_WIDTH_M = 42f
private const val CLOSEST_M = 14f
private const val FURTHEST_M = 100f
private const val ZOOM_STEP = 1.4f
private const val NUDGE_M = 0.5

/** The light of a summer morning, whatever the date: people know their garden by its shapes, and winter shade hides them. */
private const val PLAN_SUN_HEIGHT = 42f
private const val PLAN_SUN_BEARING = 125.0
