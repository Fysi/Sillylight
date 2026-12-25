package app.sillylight.core.receipts

import app.sillylight.core.sky.Rgb

/** Till paper. It has colours of its own because paper is not made of sky. In the dark theme the lights are off. */
data class Paper(val paper: Rgb, val ink: Rgb, val faint: Rgb) {
    companion object {
        val Light = Paper(paper = Rgb.srgb(0xFFFDF5), ink = Rgb.srgb(0x26241F), faint = Rgb.srgb(0x6A6558))
        val Dark = Paper(paper = Rgb.srgb(0x2E2C27), ink = Rgb.srgb(0xF2EDDF), faint = Rgb.srgb(0xB5AF9F))
    }
}
