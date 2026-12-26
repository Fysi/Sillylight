package app.sillylight.wallpaper

import android.app.WallpaperColors
import android.app.WallpaperManager
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.service.wallpaper.WallpaperService
import android.view.SurfaceHolder
import app.sillylight.container
import app.sillylight.widget.askEveryHour
import app.sillylight.widget.stopAskingUnlessShown
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update

/**
 * The sky over the user's place as the phone's wallpaper, so that Material You dresses the whole phone in the weather.
 * It has no words and no numbers, and [SkyOnTheWall] does all of the work.
 */
class SkyWallpaper : WallpaperService() {
    override fun onCreateEngine(): Engine = SkyEngine()

    /** Android makes one for the home screen, one for a lock screen of its own, and one for each preview. */
    private inner class SkyEngine : Engine() {
        private lateinit var sky: SkyOnTheWall

        override fun onCreate(surfaceHolder: SurfaceHolder) {
            super.onCreate(surfaceHolder)
            sky = SkyOnTheWall(this@SkyWallpaper, container, surfaceHolder, ::notifyColorsChanged)
            if (!isPreview) askEveryHour()
        }

        override fun onVisibilityChanged(visible: Boolean) {
            sky.isVisible.value = visible
        }

        override fun onSurfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = sky.draw()
        override fun onSurfaceRedrawNeeded(holder: SurfaceHolder) = sky.draw()
        override fun onComputeColors(): WallpaperColors = sky.colours

        override fun onDestroy() {
            super.onDestroy()
            sky.stop()
            if (!isPreview) stopAskingUnlessShown()
        }
    }
}

internal val redraws = MutableStateFlow(0)

/** There may be a newer forecast on the phone. */
internal fun redrawSkyWallpaper() = redraws.update { it + 1 }

internal fun Context.hasSkyWallpaper(): Boolean {
    val manager = WallpaperManager.getInstance(this)
    val onLockScreen = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) manager.getWallpaperInfo(WallpaperManager.FLAG_LOCK) else null
    return listOfNotNull(manager.wallpaperInfo, onLockScreen).any { it.packageName == packageName }
}

/** Android's own preview, where people decide. Null where there are no live wallpapers. */
internal fun Context.offerSkyWallpaper(): (() -> Unit)? {
    if (!packageManager.hasSystemFeature(PackageManager.FEATURE_LIVE_WALLPAPER)) return null
    val preview = Intent(WallpaperManager.ACTION_CHANGE_LIVE_WALLPAPER)
        .putExtra(WallpaperManager.EXTRA_LIVE_WALLPAPER_COMPONENT, ComponentName(this, SkyWallpaper::class.java))
    val everyLiveWallpaper = Intent(WallpaperManager.ACTION_LIVE_WALLPAPER_CHOOSER)
    return { if (!opened(preview)) opened(everyLiveWallpaper) }
}

/** Asking beforehand whether there is an app for it would need a line in the manifest for each. */
private fun Context.opened(intent: Intent): Boolean =
    try {
        startActivity(intent)
        true
    } catch (_: ActivityNotFoundException) {
        false
    }
