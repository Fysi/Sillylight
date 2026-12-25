package app.sillylight.core.patch

import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.Rgb.Companion.srgb

/**
 * The colours of the relief: a plaster model on a table by a window. One set for each theme. The difference between sun
 * and shade is in how light a colour is, so it survives any kind of colour blindness, and `ReliefTest` measures it.
 */
class ReliefPaint(
    val ground: Rgb,
    val roof: Rgb,
    val tree: Rgb,
    /** Where the model is cut off at the front. */
    val cut: Rgb,
    /** Stripes over holes in the scan. */
    val hole: Rgb,
    val highSun: Rgb,
    val lowSun: Rgb,
    val sky: Rgb,
    /** For sun in a chart on the app's own background. */
    val sunlit: Rgb,
) {
    companion object {
        val Light = ReliefPaint(
            ground = srgb(0xEBE3CF),
            roof = srgb(0xECD2BE),
            tree = srgb(0x9DB87C),
            cut = srgb(0xB59F86),
            hole = srgb(0x9A9A9A),
            highSun = srgb(0xFFEFCF).scale(0.80),
            lowSun = srgb(0xFFD9A3).scale(0.80),
            sky = srgb(0x92A8DD).scale(0.49),
            sunlit = srgb(0xB26A00),
        )
        val Dark = ReliefPaint(
            ground = srgb(0xC9BEA6),
            roof = srgb(0xCBAF9B),
            tree = srgb(0x6F8F55),
            cut = srgb(0x6B5B4A),
            hole = srgb(0x6E6E6E),
            highSun = srgb(0xFFE3B0).scale(0.70),
            lowSun = srgb(0xFFC98C).scale(0.70),
            sky = srgb(0x6F88BC).scale(0.22),
            sunlit = srgb(0xFFC15A),
        )
    }
}
