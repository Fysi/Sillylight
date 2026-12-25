package app.sillylight.ui.patch

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import app.sillylight.core.patch.Block
import app.sillylight.core.patch.Spot
import kotlin.math.min

/** Goes from 0 to 1 once, when the screen opens: the plan stands up and becomes a model. */
@Composable
fun rememberRise(): () -> Float {
    val rise = remember { Animatable(0f) }
    val spring = MaterialTheme.motionScheme.slowEffectsSpec<Float>()
    LaunchedEffect(Unit) { rise.animateTo(1f, spring) }
    return { rise.value }
}

/**
 * A model of a garden on the page as if on a table. A finger going across it takes the sun with it, and the shade
 * follows the finger: from left to right in the north of the world, as the day does.
 *
 * @param description what there is to see, for people who cannot
 * @param onDrag called with the share of the width that a finger has moved
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun Model(
    image: State<ReliefImage?>, description: String, onDrag: (Float) -> Unit, modifier: Modifier = Modifier, marks: DrawScope.(Placed) -> Unit = {},
) {
    var width by remember { mutableIntStateOf(1) }
    Box(
        modifier
            .onSizeChanged { width = it.width }
            .draggable(rememberDraggableState { onDrag(it / width) }, Orientation.Horizontal)
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        val isThere by remember(image) { derivedStateOf { image.value != null } }
        if (!isThere) LoadingIndicator()
        Canvas(Modifier.fillMaxSize()) {
            val shown = image.value ?: return@Canvas
            val placed = Placed(shown, size)
            val rows = shown.pixels.height - shown.top
            drawImage(
                shown.pixels, IntOffset(0, shown.top), IntSize(shown.pixels.width, rows),
                IntOffset(placed.left.toInt(), (size.height - rows * placed.scale).toInt()),
                IntSize((shown.pixels.width * placed.scale).toInt(), (rows * placed.scale).toInt()),
                filterQuality = FilterQuality.Medium,
            )
            marks(placed)
        }
    }
}

/** Room for a model as wide as this. Most are a little lower, and a very tall one is drawn smaller. */
fun Modifier.modelHeight(most: Dp): Modifier = layout { measurable, constraints ->
    val height = min(constraints.maxWidth / MODEL_ASPECT, most.toPx()).toInt()
    val placeable = measurable.measure(constraints.copy(minHeight = height, maxHeight = height))
    layout(placeable.width, height) { placeable.place(0, 0) }
}

/** A picture of a block, as large as there is room for and standing on the bottom of it. */
class Placed(image: ReliefImage, room: Size) {
    private val block: Block = checkNotNull(image.block) { "only for a model" }
    private val tilt = image.tilt
    val scale = min(room.width / image.pixels.width, room.height / (image.pixels.height - image.top))
    val left = (room.width - image.pixels.width * scale) / 2
    private val top = room.height - image.pixels.height * scale

    /** How long [metres] are along the ground, which is the same to the north as to the east. */
    fun length(metres: Double): Float = (metres * block.scale).toFloat() * scale

    /** Where something at [spot] is, on top of whatever stands there. */
    fun at(spot: Spot): Offset = block.place(spot, tilt).let { (x, y) -> Offset(left + x * scale, top + y * scale) }
}

/** The circle that everything on the page is about, and the pin in the middle of it. */
fun DrawScope.patchRing(placed: Placed, middle: Spot) {
    val pin = placed.at(middle)
    // White on a dark edge, because the picture under it is sometimes light and sometimes dark.
    drawCircle(INK, placed.length(PATCH_REACH_M), pin, style = Stroke(5.dp.toPx()))
    drawCircle(Color.White, placed.length(PATCH_REACH_M), pin, style = Stroke(2.5.dp.toPx()))
    drawCircle(INK, 6.dp.toPx(), pin)
    drawCircle(Color.White, 4.dp.toPx(), pin)
}

/** A chair in a bubble over its spot, or under it where it would hide the pin. */
fun DrawScope.chair(placed: Placed, spot: Spot, above: Boolean, icon: Painter, disc: Color, ink: Color) {
    val foot = placed.at(spot)
    val radius = 19.dp.toPx()
    val middle = foot + Offset(0f, (if (above) -1 else 1) * (radius + 16.dp.toPx()))
    drawLine(INK, foot, middle, 6.dp.toPx(), StrokeCap.Round)
    drawLine(Color.White, foot, middle, 3.dp.toPx(), StrokeCap.Round)
    drawCircle(INK, 5.dp.toPx(), foot)
    drawCircle(Color.White, 3.5.dp.toPx(), foot)
    drawCircle(Color.White, radius + 2.5.dp.toPx(), middle)
    drawCircle(disc, radius, middle)
    val side = 24.dp.toPx()
    translate(middle.x - side / 2, middle.y - side / 2) {
        with(icon) { draw(Size(side, side), colorFilter = ColorFilter.tint(ink)) }
    }
}

internal const val MODEL_ASPECT = 0.94f
internal val INK = Color(0xB3202428)
