package app.sillylight.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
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

    private fun primary(colours: @Composable () -> ColorScheme): Color {
        var primary = Color.Unspecified
        compose.setContent { SillylightTheme(colours()) { primary = MaterialTheme.colorScheme.primary } }
        compose.waitForIdle()
        return primary
    }

    @Test fun `wallpaper colours come from the system`() = assertEquals(dynamicLightColorScheme(app).primary, primary { wallpaperColours() })

    @Test @Config(qualifiers = "+night")
    fun `wallpaper colours follow dark mode`() = assertEquals(dynamicDarkColorScheme(app).primary, primary { wallpaperColours() })

    @Test fun `sky colours follow the sky`() = assertNotEquals(dynamicLightColorScheme(app).primary, primary { skyColours(AMBER) })

    @Test fun `text colours are readable in every sky theme and in severe weather, at every contrast level`() {
        for (seed in listOf(null, 0x3D4FA3, 0x4A56B0, 0x9A4F86, 0xC75B39, 0xB7791F, 0x2C6FB8, 0x1668C7, 0x3F6A94)) {
            for (dark in listOf(false, true)) for (contrast in listOf(0.0, 0.5, 1.0)) {
                val s = if (seed == null) severeColorScheme(dark, contrast) else skyColorScheme(seed or OPAQUE, dark, contrast)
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
                    assertTrue("$name on ${seed?.toString(16) ?: "slate"} dark=$dark contrast=$contrast: $ratio", ratio >= 4.5f)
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
