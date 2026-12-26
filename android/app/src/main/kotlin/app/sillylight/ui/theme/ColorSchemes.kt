package app.sillylight.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import com.materialkolor.dynamiccolor.DynamicScheme
import com.materialkolor.hct.Hct
import com.materialkolor.scheme.SchemeNeutral
import com.materialkolor.scheme.SchemeTonalSpot

/**
 * A full Material colour scheme grown from one sky colour.
 *
 * Not SchemeExpressive: that one rotates the hue on purpose, so a blue sky would give a pink app.
 * MaterialExpressiveTheme is about shape and motion and works with any scheme.
 */
fun skyColorScheme(seed: Int, dark: Boolean, contrast: Double): ColorScheme =
    SchemeTonalSpot(listOf(Hct.fromInt(seed)), dark, contrast).toColorScheme()

/**
 * For severe weather: slate, and greys that go with it. The same on every phone, because a pink wallpaper must not make
 * a red warning look sweet. Not red, because how bad it is, is for the Met Office to say.
 */
fun severeColorScheme(dark: Boolean, contrast: Double): ColorScheme =
    SchemeNeutral(listOf(Hct.fromInt(SLATE.toArgb())), dark, contrast).toColorScheme()

/** Dark enough for white words in both themes. */
val SLATE = Color(0xFF28353E)

/**
 * The hue of the scheme at a lightness that stays the same. For what lies on a picture with colours of its own. The
 * roles that are named "fixed" will not do, because for somebody who asked their phone for greys they are dark.
 */
fun ColorScheme.primaryAt(tone: Double): Color = Hct.fromInt(primary.toArgb()).let { Color(Hct.from(it.hue, it.chroma, tone).toInt()) }

internal fun DynamicScheme.toColorScheme(): ColorScheme = ColorScheme(
    primary = Color(primary),
    onPrimary = Color(onPrimary),
    primaryContainer = Color(primaryContainer),
    onPrimaryContainer = Color(onPrimaryContainer),
    inversePrimary = Color(inversePrimary),
    secondary = Color(secondary),
    onSecondary = Color(onSecondary),
    secondaryContainer = Color(secondaryContainer),
    onSecondaryContainer = Color(onSecondaryContainer),
    tertiary = Color(tertiary),
    onTertiary = Color(onTertiary),
    tertiaryContainer = Color(tertiaryContainer),
    onTertiaryContainer = Color(onTertiaryContainer),
    background = Color(background),
    onBackground = Color(onBackground),
    surface = Color(surface),
    onSurface = Color(onSurface),
    surfaceVariant = Color(surfaceVariant),
    onSurfaceVariant = Color(onSurfaceVariant),
    surfaceTint = Color(surfaceTint),
    inverseSurface = Color(inverseSurface),
    inverseOnSurface = Color(inverseOnSurface),
    error = Color(error),
    onError = Color(onError),
    errorContainer = Color(errorContainer),
    onErrorContainer = Color(onErrorContainer),
    outline = Color(outline),
    outlineVariant = Color(outlineVariant),
    scrim = Color(scrim),
    surfaceBright = Color(surfaceBright),
    surfaceContainer = Color(surfaceContainer),
    surfaceContainerHigh = Color(surfaceContainerHigh),
    surfaceContainerHighest = Color(surfaceContainerHighest),
    surfaceContainerLow = Color(surfaceContainerLow),
    surfaceContainerLowest = Color(surfaceContainerLowest),
    surfaceDim = Color(surfaceDim),
    primaryFixed = Color(primaryFixed),
    primaryFixedDim = Color(primaryFixedDim),
    onPrimaryFixed = Color(onPrimaryFixed),
    onPrimaryFixedVariant = Color(onPrimaryFixedVariant),
    secondaryFixed = Color(secondaryFixed),
    secondaryFixedDim = Color(secondaryFixedDim),
    onSecondaryFixed = Color(onSecondaryFixed),
    onSecondaryFixedVariant = Color(onSecondaryFixedVariant),
    tertiaryFixed = Color(tertiaryFixed),
    tertiaryFixedDim = Color(tertiaryFixedDim),
    onTertiaryFixed = Color(onTertiaryFixed),
    onTertiaryFixedVariant = Color(onTertiaryFixedVariant),
)
