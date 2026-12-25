package app.sillylight.ui.theme

import android.app.UiModeManager
import android.content.Context
import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Typography
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily

/**
 * Material 3 Expressive, coloured by the sky unless the user prefers their wallpaper.
 *
 * [skySeed] should change with the hour, not with every animation frame: each new seed works out a whole colour scheme.
 */
@Composable
fun SillylightTheme(skySeed: Int, wallpaperColours: Boolean, content: @Composable () -> Unit) {
    val context = LocalContext.current
    val dark = isSystemInDarkTheme()
    val colours = if (wallpaperColours) {
        if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
    } else {
        remember(skySeed, dark, context) { skyColorScheme(skySeed, dark, contrastPreference(context)) }
    }
    MaterialExpressiveTheme(
        colorScheme = colours,
        motionScheme = MotionScheme.expressive(),
        typography = SillylightTypography,
        content = content,
    )
}

/**
 * Naming a font family matters. Plain `Typography()`, which MaterialExpressiveTheme falls back to, copies the normal
 * styles into the emphasized ones in Material3 1.5.0, so nothing is emphasized.
 */
val SillylightTypography = Typography(fontFamily = FontFamily.Default)

/** The system's contrast setting, -1 to 1. Wallpaper colours follow it by themselves; ours must ask. */
private fun contrastPreference(context: Context): Double =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
        context.getSystemService(UiModeManager::class.java).contrast.toDouble()
    } else {
        0.0
    }
