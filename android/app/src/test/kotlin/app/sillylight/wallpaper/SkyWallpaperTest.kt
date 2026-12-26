package app.sillylight.wallpaper

import android.app.Activity
import android.app.WallpaperManager
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProviderInfo
import android.content.ComponentName
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.os.Looper
import android.service.wallpaper.WallpaperService
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.testing.TestListenableWorkerBuilder
import app.sillylight.app
import app.sillylight.widget.ForecastWidgetReceiver
import app.sillylight.widget.WidgetWork
import app.sillylight.widget.askEveryHour
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowWallpaperManager
import org.robolectric.util.ReflectionHelpers
import org.robolectric.util.ReflectionHelpers.ClassParameter

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SkyWallpaperTest {
    private val component = ComponentName(app, SkyWallpaper::class.java)

    /** As the system does, from what the manifest says about the service. */
    private fun theSkyBecomesTheWallpaper() {
        shadowOf(app).grantPermissions("android.permission.SET_WALLPAPER_COMPONENT")
        ReflectionHelpers.callInstanceMethod<Any>(
            WallpaperManager.getInstance(app), "setWallpaperComponent", ClassParameter.from(ComponentName::class.java, component),
        )
    }

    @After fun anotherWallpaper() = ReflectionHelpers.setStaticField(ShadowWallpaperManager::class.java, "wallpaperInfo", null)

    private fun engine(isPreview: Boolean): WallpaperService.Engine {
        val engine = Robolectric.setupService(SkyWallpaper::class.java).onCreateEngine()
        val system = ReflectionHelpers.newInstance(Class.forName("android.service.wallpaper.WallpaperService\$IWallpaperEngineWrapper"))
        ReflectionHelpers.setField(system, "mIsPreview", isPreview)
        ReflectionHelpers.setField(WallpaperService.Engine::class.java, engine, "mIWallpaperEngine", system)
        engine.onCreate(PaperSurface())
        return engine
    }

    private fun aWidget() = shadowOf(AppWidgetManager.getInstance(app))
        .addBoundWidget(1, AppWidgetProviderInfo().apply { provider = ComponentName(app, ForecastWidgetReceiver::class.java) })

    private fun theLastWidgetIsTakenOff() {
        app.sendBroadcast(Intent(AppWidgetManager.ACTION_APPWIDGET_DISABLED).setComponent(ComponentName(app, ForecastWidgetReceiver::class.java)))
        shadowOf(Looper.getMainLooper()).idle()
    }

    private fun hourly() = WorkManager.getInstance(app).getWorkInfosForUniqueWork("widget hourly").get().map { it.state }

    @Test fun `it asks for forecasts while it is the wallpaper`() {
        theSkyBecomesTheWallpaper()
        val first = engine(isPreview = false)
        assertEquals(listOf(WorkInfo.State.ENQUEUED), hourly())
        first.onDestroy()
        assertEquals("Android only made a new engine", listOf(WorkInfo.State.ENQUEUED), hourly())
        val second = engine(isPreview = false)
        anotherWallpaper()
        second.onDestroy()
        assertEquals(listOf(WorkInfo.State.CANCELLED), hourly())
    }

    @Test fun `a preview starts nothing and stops nothing`() {
        engine(isPreview = true).onDestroy()
        assertEquals(emptyList<WorkInfo.State>(), hourly())
        app.askEveryHour()
        engine(isPreview = true).onDestroy()
        assertEquals(listOf(WorkInfo.State.ENQUEUED), hourly())
    }

    @Test fun `taking off the last widget keeps the work for the wallpaper`() {
        theSkyBecomesTheWallpaper()
        engine(isPreview = false)
        theLastWidgetIsTakenOff()
        assertEquals(listOf(WorkInfo.State.ENQUEUED), hourly())
    }

    @Test fun `another wallpaper keeps the work for the widget`() {
        aWidget()
        engine(isPreview = false).onDestroy()
        assertEquals(listOf(WorkInfo.State.ENQUEUED), hourly())
    }

    @Test fun `the work ends itself when nothing of ours is on the home screen any more`() {
        app.askEveryHour()
        runBlocking { TestListenableWorkerBuilder<WidgetWork>(app).build().doWork() }
        assertEquals(listOf(WorkInfo.State.CANCELLED), hourly())
    }

    private val activity by lazy { Robolectric.buildActivity(Activity::class.java).get() }
    private val packages = shadowOf(app.packageManager)

    private fun thereIsAnAppFor(action: String) {
        val wallpapers = ComponentName("com.example", action)
        packages.addActivityIfNotPresent(wallpapers)
        packages.addIntentFilterForActivity(wallpapers, IntentFilter(action).apply { addCategory(Intent.CATEGORY_DEFAULT) })
    }

    @Test fun `the offer opens the system's preview of it`() {
        packages.setSystemFeature(PackageManager.FEATURE_LIVE_WALLPAPER, true)
        shadowOf(app).checkActivities(true)
        thereIsAnAppFor("android.service.wallpaper.LIVE_WALLPAPER_CHOOSER")
        val open = activity.offerSkyWallpaper()!!
        open()
        assertEquals("no preview here", "android.service.wallpaper.LIVE_WALLPAPER_CHOOSER", shadowOf(activity).nextStartedActivity.action)
        thereIsAnAppFor("android.service.wallpaper.CHANGE_LIVE_WALLPAPER")
        open()
        val preview = shadowOf(activity).nextStartedActivity
        assertEquals("android.service.wallpaper.CHANGE_LIVE_WALLPAPER", preview.action)
        assertEquals(component, preview.getParcelableExtra("android.service.wallpaper.extra.LIVE_WALLPAPER_COMPONENT", ComponentName::class.java))
        assertNull(shadowOf(activity).nextStartedActivity)
    }

    @Test fun `a phone without live wallpapers is offered none`() {
        packages.setSystemFeature(PackageManager.FEATURE_LIVE_WALLPAPER, false)
        assertNull(activity.offerSkyWallpaper())
    }
}
