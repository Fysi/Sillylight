package app.sillylight.core.sky

import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt

/** A colour in linear light, 0 to 1 per channel, so mixing behaves like real light. */
data class Rgb(val red: Double, val green: Double, val blue: Double) {

    fun mix(other: Rgb, amount: Double): Rgb {
        val t = amount.coerceIn(0.0, 1.0)
        return Rgb(
            red + (other.red - red) * t,
            green + (other.green - green) * t,
            blue + (other.blue - blue) * t,
        )
    }

    fun scale(factor: Double): Rgb = Rgb(red * factor, green * factor, blue * factor)

    /** Relative luminance as WCAG defines it. */
    val luminance: Double get() = 0.2126 * red + 0.7152 * green + 0.0722 * blue

    val grey: Rgb get() = Rgb(luminance, luminance, luminance)

    /** WCAG contrast ratio, 1 to 21. */
    fun contrastWith(other: Rgb): Double {
        val lighter = max(luminance, other.luminance)
        val darker = min(luminance, other.luminance)
        return (lighter + 0.05) / (darker + 0.05)
    }

    /** Opaque 0xAARRGGBB in ordinary sRGB. */
    fun toArgb(): Int =
        (0xFF shl 24) or (encode(red) shl 16) or (encode(green) shl 8) or encode(blue)

    companion object {
        val White = Rgb(1.0, 1.0, 1.0)

        /** From an 0xRRGGBB sRGB value. */
        fun srgb(hex: Int): Rgb = Rgb(decode(hex shr 16), decode(hex shr 8), decode(hex))

        private fun decode(value: Int): Double {
            val c = (value and 0xFF) / 255.0
            return if (c <= 0.04045) c / 12.92 else ((c + 0.055) / 1.055).pow(2.4)
        }

        private fun encode(linear: Double): Int {
            val c = linear.coerceIn(0.0, 1.0)
            val s = if (c <= 0.0031308) c * 12.92 else 1.055 * c.pow(1.0 / 2.4) - 0.055
            return (s * 255.0).roundToInt()
        }
    }
}
