package app.sillylight.core.store

import kotlinx.serialization.Serializable

@Serializable
data class Settings(
    /** Leave out the jokes. */
    val plainWords: Boolean = false,
    /** Colours from the phone's wallpaper instead of the sky. */
    val wallpaperColours: Boolean = false,
)
