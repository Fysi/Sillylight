package app.sillylight.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.test.junit4.v2.createComposeRule
import app.sillylight.app
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31, 37])
class ThemeTest {
    @get:Rule val compose = createComposeRule()

    private fun scheme(seed: Int, wallpaperColours: Boolean): ColorScheme {
        lateinit var colours: ColorScheme
        compose.setContent { SillylightTheme(seed, wallpaperColours) { colours = MaterialTheme.colorScheme } }
        compose.waitForIdle()
        return colours
    }

    @Test fun `wallpaper colours come from the system`() =
        assertEquals(dynamicLightColorScheme(app).primary, scheme(AMBER, wallpaperColours = true).primary)

    @Test @Config(qualifiers = "+night")
    fun `wallpaper colours follow dark mode`() =
        assertEquals(dynamicDarkColorScheme(app).primary, scheme(AMBER, wallpaperColours = true).primary)

    @Test fun `sky colours follow the sky`() =
        assertNotEquals(dynamicLightColorScheme(app).primary, scheme(AMBER, wallpaperColours = false).primary)

    @Test fun `text colours are readable in every sky theme and contrast level`() {
        for (seed in listOf(0x3D4FA3, 0x4A56B0, 0x9A4F86, 0xC75B39, 0xB7791F, 0x2C6FB8, 0x1668C7, 0x3F6A94)) {
            for (dark in listOf(false, true)) for (contrast in listOf(0.0, 0.5, 1.0)) {
                val s = skyColorScheme(seed or OPAQUE, dark, contrast)
                val pairs = mapOf(
                    "surface" to (s.onSurface to s.surface),
                    "surface variant" to (s.onSurfaceVariant to s.surfaceContainerHighest),
                    "primary" to (s.onPrimary to s.primary),
                    "primary container" to (s.onPrimaryContainer to s.primaryContainer),
                    "secondary container" to (s.onSecondaryContainer to s.secondaryContainer),
                    "tertiary container" to (s.onTertiaryContainer to s.tertiaryContainer),
                )
                for ((name, pair) in pairs) {
                    val ratio = contrast(pair.first, pair.second)
                    assertTrue("$name on %06x dark=$dark contrast=$contrast: $ratio".format(seed), ratio >= 4.5f)
                }
            }
        }
    }

    private fun contrast(a: Color, b: Color): Float {
        val (light, dark) = listOf(a.luminance(), b.luminance()).sortedDescending()
        return (light + 0.05f) / (dark + 0.05f)
    }

    private companion object {
        const val OPAQUE = 0xFF000000.toInt()
        const val AMBER = 0xFFB7791F.toInt()
    }
}
