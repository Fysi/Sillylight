package app.sillylight.ui.patch

import android.graphics.Bitmap
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.core.graphics.createBitmap
import app.sillylight.core.api.StandingOn
import app.sillylight.core.patch.Block
import app.sillylight.core.patch.Picture
import app.sillylight.core.patch.Relief
import app.sillylight.core.patch.ReliefPaint
import app.sillylight.core.patch.Scan
import app.sillylight.core.patch.Skylines
import app.sillylight.core.patch.Spot
import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.SunPosition
import app.sillylight.ui.theme.primaryAt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.withContext

/**
 * One finished picture, and what the marks on top of it need to know.
 *
 * @property top rows that stay empty however far this is tilted
 */
class ReliefImage(val pixels: ImageBitmap, val scan: Scan, val tilt: Float, val block: Block?, val top: Int, val fromOutside: Double)

/** Paints pictures of one scan, one at a time and never on the main thread. */
private class Painter(private val around: Surroundings, private val patch: PatchView?, private val paint: ReliefPaint, private val base: Rgb) {
    private val terrain = around.terrain
    private val flat = Picture(terrain.width, terrain.height)
    private val relief by lazy {
        Relief(around.scan, terrain, paint).also { relief -> patch?.skylines?.let { relief.agreeWith(it, patch.middle, patch.standingOn) } }
    }
    private val block by lazy { patch?.let { Block(terrain, it.middle, it.sideM, finer = 3) } }
    private val mostTilt by lazy { patch?.let { block?.tiltThatShows(it.middle, PATCH_REACH_M) } ?: 0f }
    private val top by lazy { block?.top(mostTilt) ?: 0 }
    private val tilted by lazy { block?.let { Picture(it.width, it.height) } }

    // One on the screen, one on its way there, and one to paint on.
    private val bitmaps by lazy { (tilted ?: flat).let { size -> List(3) { createBitmap(size.width, size.height) } } }
    private var turn = 0

    fun paint(sun: SunPosition, rise: Float): ReliefImage {
        relief.draw(sun, flat)
        val tilt = rise.coerceIn(0f, 1f) * mostTilt
        tilted?.let { block?.draw(flat, base, tilt, it) }
        val picture = tilted ?: flat
        turn = (turn + 1) % bitmaps.size
        val bitmap: Bitmap = bitmaps[turn]
        bitmap.setPixels(picture.argb, 0, picture.width, 0, 0, picture.width, picture.height)
        return ReliefImage(bitmap.asImageBitmap(), around.scan, tilt, block, top, relief.fromOutside(sun))
    }
}

/** What to look at closely: a tilted block [sideM] wide around the patch, instead of the plan of everything. */
class PatchView(val middle: Spot, val sideM: Double, val skylines: Skylines?, val standingOn: StandingOn)

@Composable
fun reliefPaint(): ReliefPaint = if (isSystemInDarkTheme()) ReliefPaint.Dark else ReliefPaint.Light

/**
 * The painted board that the model stands on. It has the wallpaper's hue, but how light it is stays the same: well
 * away from the ground in the sun, which is lighter, and from the page around it.
 */
fun modelBase(scheme: ColorScheme, dark: Boolean): Rgb =
    Rgb.srgb(scheme.primaryAt(if (dark) 45.0 else 32.0).toArgb() and 0xFFFFFF)

/**
 * The scan under the [sun], painted again whenever that moves. A finger can move faster than a slow phone paints, so
 * it always goes on with the latest and leaves out what was in between.
 *
 * @param patch null for the plan of the whole scan
 * @param rise from 0, seen from straight above, to 1, tilted as far as nothing hides the patch
 */
@Composable
fun rememberReliefImage(around: Surroundings, patch: PatchView?, sun: () -> SunPosition, rise: () -> Float): State<ReliefImage?> {
    val paint = reliefPaint()
    val base = modelBase(MaterialTheme.colorScheme, isSystemInDarkTheme())
    val image = remember { mutableStateOf<ReliefImage?>(null) }
    LaunchedEffect(around, patch, paint, base) {
        val painter = Painter(around, patch, paint, base)
        snapshotFlow { sun() to rise() }.conflate().collect { (sun, rise) ->
            image.value = withContext(Dispatchers.Default) { painter.paint(sun, rise) }
        }
    }
    return image
}

/** From the middle of a patch to its outermost points and a little more. */
const val PATCH_REACH_M = 2.5
