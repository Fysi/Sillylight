package app.sillylight.ui.theme

import androidx.compose.material3.ColorScheme
import com.materialkolor.dynamiccolor.ColorSpec.SpecVersion
import com.materialkolor.hct.Hct
import com.materialkolor.scheme.SchemeMonochrome
import com.materialkolor.scheme.SchemeTonalSpot

/** A wallpaper, as what Android makes of it. */
class Wallpaper(val name: String, private val scheme: (dark: Boolean, contrast: Double) -> ColorScheme) {
    fun colours(dark: Boolean, contrast: Double = 0.0) = scheme(dark, contrast)
}

/** Android 16 follows the newer of the two rules, and phones before it the older. */
private fun wallpaper(name: String, colour: Hct, rules: SpecVersion = SpecVersion.SPEC_2025) =
    Wallpaper(name) { dark, contrast -> SchemeTonalSpot(listOf(colour), dark, contrast, rules).toColorScheme() }

/** For somebody who asked their phone for greys. Some roles are then the other way round. */
private val GREY = Wallpaper("grey") { dark, contrast -> SchemeMonochrome(listOf(Hct.fromInt(0xFF808080.toInt())), dark, contrast).toColorScheme() }

/** Four that are as different as wallpapers get, for the pictures. */
val FOUR_WALLPAPERS = listOf("green" to 0xFF3D8B37, "pink" to 0xFFFF1493, "blue" to 0xFF0A2A8A).map { (name, colour) ->
    wallpaper(name, Hct.fromInt(colour.toInt()))
} + GREY

/** Twelve hues round the circle, and none. */
val EVERY_WALLPAPER = (0 until 360 step 30).flatMap { hue ->
    listOf(SpecVersion.SPEC_2021, SpecVersion.SPEC_2025).map { wallpaper("hue $hue, $it", Hct.from(hue.toDouble(), 60.0, 50.0), it) }
} + GREY
