package app.sillylight.ui.sky

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.HardwareRenderer
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.RenderNode
import android.graphics.RuntimeShader
import android.hardware.HardwareBuffer
import android.media.ImageReader
import app.sillylight.app
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Real AGSL compiled and run by the Skia that ships in Robolectric's native Android libraries. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [33, 34, 35, 36, 37])
class ShaderTest {

    @Test fun `uniforms reach the shader`() {
        val shader = RuntimeShader(
            """
            uniform float2 resolution;
            uniform float3 top;
            half4 main(float2 p) { return half4(half3(p.y < resolution.y * 0.5 ? top : float3(0.0, 0.0, 1.0)), 1.0); }
            """.trimIndent(),
        )
        shader.setFloatUniform("resolution", 64f, 64f)
        shader.setFloatUniform("top", 1f, 0f, 0f)
        val image = render(shader, 64, 64)
        assertEquals("top", Integer.toHexString(Color.RED), Integer.toHexString(image.getPixel(32, 8)))
        assertEquals("bottom", Integer.toHexString(Color.BLUE), Integer.toHexString(image.getPixel(32, 56)))
    }

    /** Why widgets cannot simply draw the sky into a bitmap. */
    @Test fun `a plain bitmap canvas refuses runtime shaders`() {
        val shader = RuntimeShader("half4 main(float2 p) { return half4(1.0); }")
        val canvas = Canvas(Bitmap.createBitmap(8, 8, Bitmap.Config.ARGB_8888))
        assertThrows(IllegalArgumentException::class.java) {
            canvas.drawRect(0f, 0f, 8f, 8f, Paint().apply { this.shader = shader })
        }
    }

    @Test fun `the sky shader compiles`() {
        assertNotNull(loadSkyShader(app))
    }

    companion object {
        fun render(shader: RuntimeShader, width: Int, height: Int): Bitmap =
            render(width, height) { it.drawPaint(Paint().apply { this.shader = shader }) }

        /** Through the graphics chip's path, because a plain bitmap refuses runtime shaders. */
        fun render(width: Int, height: Int, draw: (Canvas) -> Unit): Bitmap {
            val node = RenderNode("sky").apply { setPosition(0, 0, width, height) }
            draw(node.beginRecording())
            node.endRecording()
            val usage = HardwareBuffer.USAGE_GPU_COLOR_OUTPUT or HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE
            ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 1, usage).use { reader ->
                val renderer = HardwareRenderer()
                renderer.setSurface(reader.surface)
                renderer.setContentRoot(node)
                renderer.createRenderRequest().setWaitForPresent(true).syncAndDraw()
                val image = checkNotNull(reader.acquireLatestImage()) { "nothing was drawn" }
                return image.use {
                    val plane = it.planes[0]
                    val padded = Bitmap.createBitmap(plane.rowStride / plane.pixelStride, height, Bitmap.Config.ARGB_8888)
                    padded.copyPixelsFromBuffer(plane.buffer)
                    renderer.destroy()
                    Bitmap.createBitmap(padded, 0, 0, width, height)
                }
            }
        }
    }
}
