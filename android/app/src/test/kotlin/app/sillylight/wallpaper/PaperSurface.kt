package app.sillylight.wallpaper

import android.graphics.Canvas
import android.graphics.Rect
import android.graphics.RenderNode
import android.view.Surface
import android.view.SurfaceHolder
import app.sillylight.ui.sky.ShaderTest

internal const val WIDTH = 90
internal const val HEIGHT = 200

/** Keeps what was drawn on it last. */
internal class PaperSurface : SurfaceHolder {
    var drawings = 0
    private val node = RenderNode("wallpaper").apply { setPosition(0, 0, WIDTH, HEIGHT) }

    override fun lockHardwareCanvas(): Canvas = node.beginRecording()
    override fun unlockCanvasAndPost(canvas: Canvas) {
        node.endRecording()
        drawings++
    }

    fun picture() = ShaderTest.render(WIDTH, HEIGHT) { it.drawRenderNode(node) }

    override fun lockCanvas() = error("the shader needs a hardware canvas")
    override fun lockCanvas(dirty: Rect?) = lockCanvas()
    override fun getSurface(): Surface = error("nobody needs it")
    override fun getSurfaceFrame() = Rect(0, 0, WIDTH, HEIGHT)
    override fun isCreating() = false
    override fun addCallback(callback: SurfaceHolder.Callback?) = Unit
    override fun removeCallback(callback: SurfaceHolder.Callback?) = Unit
    override fun setFixedSize(width: Int, height: Int) = Unit
    override fun setSizeFromLayout() = Unit
    override fun setFormat(format: Int) = Unit
    override fun setKeepScreenOn(screenOn: Boolean) = Unit
    @Deprecated("Android ignores it") override fun setType(type: Int) = Unit
}
