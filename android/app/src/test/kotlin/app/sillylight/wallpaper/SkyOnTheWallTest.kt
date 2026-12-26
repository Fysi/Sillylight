package app.sillylight.wallpaper

import android.animation.ValueAnimator
import android.app.KeyguardManager
import android.app.WallpaperColors
import android.graphics.Bitmap
import android.os.Looper
import android.os.PowerManager
import app.sillylight.AppContainer
import app.sillylight.Backend
import app.sillylight.app
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.skyState
import app.sillylight.ui.sky.ShaderTest
import java.time.Duration
import kotlin.time.Clock
import kotlin.time.Instant
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.GraphicsMode
import org.robolectric.util.ReflectionHelpers
import org.robolectric.util.ReflectionHelpers.ClassParameter

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SkyOnTheWallTest {
    private var now = Instant.parse("2026-12-25T11:00:00Z")
    private val container = app.fixtures.backend().let { real ->
        AppContainer(app, Backend(real.url, real.http, object : Clock { override fun now() = now }))
    }
    private val surface = PaperSurface()
    private var told = 0
    private val sky by lazy { SkyOnTheWall(app, container, surface) { told++ } }
    private val power = shadowOf(app.getSystemService(PowerManager::class.java))
    private val keyguard = shadowOf(app.getSystemService(KeyguardManager::class.java))

    private fun animations(scale: Float) {
        ReflectionHelpers.callStaticMethod<Any?>(ValueAnimator::class.java, "setDurationScale", ClassParameter.from(Float::class.javaPrimitiveType, scale))
    }

    /** Clouds, rain and stars would move by a little between two pictures that should be the same. */
    @Before fun still() = animations(0f)

    @After fun takenDown() {
        sky.stop()
        animations(1f)
    }

    /** Lets the disk answer, which takes no time on the phone's clock. */
    private fun waitFor(what: String, happened: () -> Boolean) {
        repeat(1000) {
            shadowOf(Looper.getMainLooper()).idle()
            if (happened()) return
            Thread.sleep(5)
        }
        throw AssertionError("never saw $what")
    }

    private fun appear() {
        val before = surface.drawings
        sky.isVisible.value = true
        waitFor("a sky") { surface.drawings > before }
    }

    private fun drawingsIn(seconds: Long): Int {
        val before = surface.drawings
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofSeconds(seconds))
        return surface.drawings - before
    }

    private fun goTo(place: Place) = runBlocking { container.whereabouts.update { it.copy(place = place) } }

    /** The fixture has 40% cloud, which hides no dawn. */
    private fun theServerSaw(place: Place) = container.replies.save(container.api.sky(place.cell).key, app.fixtures.reply("sky"), now)

    private fun drawnAs(sky: SkyState): Bitmap = ShaderTest.render(WIDTH, HEIGHT) { SkyPainter(app).paint(it, sky, seconds = 0f) }

    @Test fun `clouds move for some seconds when it appears, and then it draws once a minute`() {
        animations(1f)
        appear()
        assertTrue("moving", drawingsIn(seconds = 5) in 100..160)
        drawingsIn(seconds = 2)
        assertEquals("still", 10, drawingsIn(seconds = 600))
    }

    @Test fun `nothing is drawn while nobody can see it`() {
        appear()
        sky.isVisible.value = false
        assertEquals(0, drawingsIn(seconds = 3600))
        appear()
        assertEquals(1, drawingsIn(seconds = 60))
    }

    @Test fun `nothing moves without animations or in battery saver`() {
        appear()
        assertEquals(0, drawingsIn(seconds = 30))
        animations(1f)
        power.setIsPowerSaveMode(true)
        sky.isVisible.value = false
        assertEquals(0, drawingsIn(seconds = 1))
        appear()
        assertEquals(0, drawingsIn(seconds = 30))
    }

    @Test fun `another place and Delete my data reach it at once`() {
        goTo(AppContainer.GREENWICH)
        theServerSaw(AppContainer.GREENWICH)
        appear()
        val greenwich = surface.picture()
        assertFalse(greenwich.sameAs(drawnAs(skyState(AppContainer.GREENWICH.cell, now, live = null))))

        goTo(OBAN)
        waitFor("Oban") { surface.drawings == 2 }
        assertTrue("only the time of day is known", surface.picture().sameAs(drawnAs(skyState(OBAN.cell, now, live = null))))

        theServerSaw(OBAN)
        redrawSkyWallpaper()
        waitFor("the weather there") { surface.drawings == 3 }
        assertFalse(surface.picture().sameAs(drawnAs(skyState(OBAN.cell, now, live = null))))

        container.deleteMyData()
        val nothingKnown = drawnAs(skyState(AppContainer.GREENWICH.cell, now, live = null))
        waitFor("a sky without any weather") { surface.picture().sameAs(nothingKnown) }
    }

    private fun look() {
        redrawSkyWallpaper()
        repeat(20) {
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(5)
        }
    }

    @Test fun `the phone hears of new colours only while nobody uses it`() {
        now = Instant.parse("2026-12-25T06:00:00Z")
        val night = sky.colours
        assertEquals(WallpaperColors.HINT_SUPPORTS_DARK_THEME, night.colorHints)
        assertEquals("indigo", 0xFF3F6A94.toInt(), night.primaryColor.toArgb())

        now = Instant.parse("2026-12-25T08:10:00Z")
        theServerSaw(AppContainer.GREENWICH)
        look()
        assertEquals("in use", 0, told)
        assertEquals("however often Android asks", night, sky.colours)

        keyguard.setKeyguardLocked(true)
        look()
        look()
        assertEquals("told once", 1, told)
        assertEquals("the orange of a sunrise", 0xFFC75B39.toInt(), sky.colours.primaryColor.toArgb())
        assertEquals(0, sky.colours.colorHints)

        keyguard.setKeyguardLocked(false)
        power.turnScreenOn(false)
        now = Instant.parse("2026-12-25T11:00:00Z")
        look()
        assertEquals("the screen is off", 2, told)
    }

    private companion object {
        val OBAN = Place("Oban", PlaceKind.Settlement, CellPoint(56.41, -5.47))
    }
}
