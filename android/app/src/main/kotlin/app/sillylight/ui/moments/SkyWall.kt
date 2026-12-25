package app.sillylight.ui.moments

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.TargetBasedAnimation
import androidx.compose.animation.core.VectorConverter
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onVisibilityChanged
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.SkyStep
import app.sillylight.core.api.Versions
import app.sillylight.core.moments.SmallSky
import app.sillylight.core.moments.SmallSkyPainter
import app.sillylight.core.moments.WallGrid
import app.sillylight.core.moments.placesBefore
import app.sillylight.core.moments.steps
import app.sillylight.core.moments.wallGrid
import app.sillylight.core.moments.worst
import kotlin.math.roundToInt
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Every version of one day as its own small sky, grim to glorious.
 *
 * When [versions] changes the skies change into each other and slide to their new places, starting from [before] if they
 * have seen an earlier wall. To TalkBack it is one thing with a [summary], and its value is which sky is [chosen].
 */
@Composable
fun SkyWall(
    versions: Versions,
    before: Versions?,
    cell: CellPoint,
    chosen: Int?,
    onChoose: (Int) -> Unit,
    summary: String,
    chosenWords: String?,
    modifier: Modifier = Modifier,
) = BoxWithConstraints(modifier.fillMaxWidth()) {
    val steps = versions.steps ?: return@BoxWithConstraints
    val dark = isSystemInDarkTheme()
    val grid = remember(versions, maxWidth) { wallGrid(versions.skies.size, steps, maxWidth.value, TALLEST) }
    val spring = MaterialTheme.motionScheme.slowSpatialSpec<Float>()
    var change by remember { mutableStateOf<Change?>(null) }
    val sinceChange = remember { mutableLongStateOf(0) }
    LaunchedEffect(versions, grid, dark) {
        val next = withContext(Dispatchers.Default) {
            val old = change?.to ?: before?.takeIf { it != versions }?.let { hang(it, cell, dark, maxWidth.value) }
            Change(old, hang(versions, cell, dark, grid), spring)
        }
        sinceChange.longValue = 0
        change = next
        val speed = animationSpeed()
        val started = if (speed > 0f) withFrameNanos { it } else 0
        while (speed > 0f && sinceChange.longValue < next.lasts) {
            withFrameNanos { now -> sinceChange.longValue = ((now - started) / speed).toLong() }
        }
        sinceChange.longValue = next.lasts
    }

    var inSight by remember { mutableStateOf(true) }
    val seconds = remember { mutableFloatStateOf(0f) }
    LaunchedEffect(inSight) { if (inSight) whileItRains { seconds.floatValue = it } }

    val grown = remember { Animatable(0f) }
    val quick = MaterialTheme.motionScheme.fastSpatialSpec<Float>()
    LaunchedEffect(chosen) {
        grown.snapTo(0f)
        grown.animateTo(1f, quick)
    }

    val interactions = remember { MutableInteractionSource() }
    val focused by interactions.collectIsFocusedAsState()
    val count = versions.skies.size
    val choose by rememberUpdatedState(onChoose)
    val current by rememberUpdatedState(chosen)
    val haptics = LocalHapticFeedback.current
    val frame = MaterialTheme.colorScheme.primary
    val ring = MaterialTheme.colorScheme.onSurface
    val ground = MaterialTheme.colorScheme.surface
    val hung = change
    Box(
        Modifier.fillMaxWidth().height(grid.height.dp).onVisibilityChanged { inSight = it }
            .drawBehind {
                if (!focused) return@drawBehind
                val room = 6.dp.toPx()
                drawRoundRect(
                    frame, Offset(-room, -room), Size(size.width + 2 * room, size.height + 2 * room),
                    CornerRadius(4 * room), Stroke(3.dp.toPx()),
                )
            }
            // There is nothing to choose from until the skies are painted.
            .then(if (hung == null) Modifier else Modifier
                .pointerInput(grid, count) {
                    detectTapGestures { choose(grid.nearest(it.x.toDp().value, it.y.toDp().value, count)) }
                }
                // It begins sideways, because up and down moves the page, and may then go anywhere on the wall.
                .pointerInput(grid, count) {
                    var under: Int? = null // Not `current`, because a finger can cross two skies between two frames.
                    detectHorizontalDragGestures(onDragStart = { under = current }) { finger, _ ->
                        finger.consume()
                        val place = grid.nearest(finger.position.x.toDp().value, finger.position.y.toDp().value, count)
                        if (place == under) return@detectHorizontalDragGestures
                        under = place
                        haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                        choose(place)
                    }
                }
                .onKeyEvent { event ->
                    val move = grid.move(event.key) ?: return@onKeyEvent false
                    val next = if (chosen == null) 0 else chosen + move
                    if (event.type == KeyEventType.KeyDown && next in 0 until count) choose(next)
                    next in 0 until count // Or the focus could never leave the wall.
                }
                .focusable(interactionSource = interactions)
                .clearAndSetSemantics {
                    contentDescription = summary
                    chosenWords?.let { stateDescription = it }
                    progressBarRangeInfo = ProgressBarRangeInfo((chosen ?: 0).toFloat(), 0f..(count - 1f).coerceAtLeast(0f), (count - 2).coerceAtLeast(0))
                    setProgress { place ->
                        choose(place.roundToInt().coerceIn(0, count - 1))
                        true
                    }
                }),
    ) {
        if (hung == null) return@Box
        val brush = remember { Path() }
        // Three layers, so that a drop of rain does not redraw the skies behind it.
        Spacer(
            Modifier.matchParentSize().drawBehind {
                for (sky in hung.at(sinceChange.longValue)) if (sky.place != chosen) drawPicture(hung, sky, brush)
            },
        )
        Spacer(
            Modifier.matchParentSize().drawBehind {
                for (sky in hung.at(sinceChange.longValue)) if (sky.place != chosen) drawRain(hung, sky, brush, seconds.floatValue)
            },
        )
        Spacer(
            Modifier.matchParentSize().drawBehind {
                val sky = hung.at(sinceChange.longValue).find { it.place != null && it.place == chosen } ?: return@drawBehind
                val large = sky.copy(area = sky.area.grownBy(1f + 0.3f * grown.value))
                val edge = large.onScreen(density)
                val round = CornerRadius(large.corner * density)
                drawRoundRect(ground, edge.topLeft, edge.size, round, Stroke(8.dp.toPx()))
                drawPicture(hung, large, brush)
                drawRain(hung, large, brush, seconds.floatValue)
                drawRoundRect(ring, edge.topLeft, edge.size, round, Stroke(2.5.dp.toPx()))
            },
        )
    }
}

/** What an arrow key does to the place. */
private fun WallGrid.move(key: Key): Int? = when (key) {
    Key.DirectionLeft -> -1
    Key.DirectionRight -> 1
    Key.DirectionUp -> -columns
    Key.DirectionDown -> columns
    else -> null
}

/** A wall that is ready to be drawn. */
private class Hung(val skies: List<SmallSky>, val grid: WallGrid, val painter: SmallSkyPainter) {
    val pictures = mutableMapOf<Pair<SmallSky, Int>, ImageBitmap>().let { alike ->
        // A few variations are enough for a wall not to look printed, and spare the memory of a hundred pictures.
        skies.mapIndexed { place, sky -> alike.getOrPut(sky to place % VARIATIONS) { painter.picture(sky, place % VARIATIONS) } }
    }

    /** In dp. */
    fun area(place: Int) = Rect(Offset(grid.left(place), grid.top(place)), Size(grid.skyWidth, grid.skyHeight))

    /** Better weather is rounder, which is one more way to tell them apart without colour. */
    fun corner(place: Int): Float = minOf(grid.skyWidth, grid.skyHeight) * when (skies[place].worst) {
        SkyStep.Dry -> 0.42f
        SkyStep.Damp -> 0.28f
        SkyStep.Wet -> 0.16f
        SkyStep.Washout, SkyStep.Unknown -> 0.06f
    }
}

private fun hang(versions: Versions, cell: CellPoint, dark: Boolean, grid: WallGrid): Hung {
    val steps = versions.skies.first().size
    return Hung(versions.skies, grid, SmallSkyPainter(versions.covers, cell, steps, dark))
}

/** Null when that wall had nothing to hang. */
private fun hang(versions: Versions, cell: CellPoint, dark: Boolean, width: Float): Hung? =
    versions.steps?.let { steps -> hang(versions, cell, dark, wallGrid(versions.skies.size, steps, width, TALLEST)) }

/** One sky at one moment of a change. [area] and [corner] are in dp. [arrived] goes from the old look to the new one. */
private data class Moving(val place: Int?, val old: Int?, val area: Rect, val corner: Float, val arrived: Float)

/** From one wall to the next. All springs run on one clock, so a hundred skies cost no more than one. */
private class Change(val from: Hung?, val to: Hung, spec: FiniteAnimationSpec<Float>) {
    private val before = from?.let { placesBefore(it.skies, to.skies) } ?: to.skies.map { null }
    private val leaving = from?.skies.orEmpty().indices - before.filterNotNull().toSet()
    private val spring = TargetBasedAnimation(spec, Float.VectorConverter, 0f, 1f)

    /** The grimmest go first and the rest follow, like a wave. */
    private val wave = 450.milliseconds.inWholeNanoseconds

    val lasts = spring.durationNanos + wave
    private val settled = to.skies.indices.map { Moving(it, null, to.area(it), to.corner(it), 1f) }

    fun at(nanos: Long): List<Moving> {
        if (nanos >= lasts) return settled
        val gone = leaving.map { old -> Moving(null, old, from!!.area(old).grownBy(1f - progress(old, nanos)), from.corner(old), 0f) }
        return gone + settled.map { new ->
            val place = new.place!!
            val old = before[place]
            val progress = progress(place, nanos)
            if (old == null) new.copy(area = new.area.grownBy(progress))
            else Moving(place, old, lerp(from!!.area(old), new.area, progress), lerp(from.corner(old), new.corner, progress).coerceAtLeast(0f), progress.coerceIn(0f, 1f))
        }
    }

    private fun progress(place: Int, nanos: Long) =
        spring.getValueFromNanos((nanos - wave * place / to.skies.size).coerceIn(0, spring.durationNanos))
}

private fun Rect.grownBy(factor: Float): Rect = inflate((factor.coerceAtLeast(0f) - 1f) / 2 * minDimension)

private fun Moving.onScreen(density: Float) = Rect(area.topLeft * density, area.size * density)

private fun DrawScope.within(sky: Moving, path: Path, draw: DrawScope.(Rect) -> Unit) {
    val area = sky.onScreen(density)
    path.rewind()
    path.addRoundRect(RoundRect(area, CornerRadius(sky.corner * density)))
    clipPath(path) { draw(area) }
}

private fun DrawScope.drawPicture(change: Change, sky: Moving, path: Path) = within(sky, path) { area ->
    sky.old?.let { drawSky(change.from!!.pictures[it], area) }
    sky.place?.let { drawSky(change.to.pictures[it], area, alpha = sky.arrived) }
}

private fun DrawScope.drawRain(change: Change, sky: Moving, path: Path, seconds: Float) = within(sky, path) { area ->
    sky.old?.let { drawRain(change.from!!.painter, change.from.skies[it], area, it, seconds, alpha = 1f - sky.arrived) }
    sky.place?.let { drawRain(change.to.painter, change.to.skies[it], area, it, seconds, alpha = sky.arrived) }
}

/** In dp. Taller than this and a phone cannot show a whole wall at once. */
private const val TALLEST = 420f
private const val VARIATIONS = 4
