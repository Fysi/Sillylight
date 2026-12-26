package app.sillylight.wallpaper

import android.animation.ValueAnimator
import android.app.KeyguardManager
import android.app.WallpaperColors
import android.content.Context
import android.graphics.Color
import android.os.PowerManager
import android.os.SystemClock
import android.view.SurfaceHolder
import app.sillylight.AppContainer
import app.sillylight.core.api.Question
import app.sillylight.core.sky.Rgb
import app.sillylight.core.wallpaper.KnownSky
import app.sillylight.core.wallpaper.PhoneColours
import app.sillylight.ui.sky.FRAME_MILLIS
import app.sillylight.ui.sky.WRAP_SECONDS
import kotlin.time.Duration.Companion.minutes
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext

/**
 * Draws the sky on one [surface] while somebody can see it: once a minute, and for a few seconds in motion when it
 * appears or there may be a new forecast. Out of sight it only looks whether the phone's colours are still right.
 */
internal class SkyOnTheWall(
    context: Context,
    private val container: AppContainer,
    private val surface: SurfaceHolder,
    private val onNewColours: () -> Unit,
) {
    val isVisible = MutableStateFlow(false)

    private val painter = SkyPainter(context)
    private val power = context.getSystemService(PowerManager::class.java)
    private val keyguard = context.getSystemService(KeyguardManager::class.java)
    private val scope = MainScope()

    // Android asks for the first picture and the first colours at once, and would dress the phone in a wrong answer.
    private var known = runBlocking { container.knownSky() }
    private var told = container.clock.now().let { PhoneColours(known.at(it), it) }
    private var seconds = 0f

    /** Not those of the sky at this moment but those that were last announced, however often Android asks. */
    val colours: WallpaperColors
        get() = with(told.palette) {
            // Never the hint for dark text: the upper sky is made to carry white.
            val hints = if (told.light == PhoneColours.Light.Night) WallpaperColors.HINT_SUPPORTS_DARK_THEME else 0
            WallpaperColors(seed.toColor(), horizon.toColor(), zenith.toColor(), hints)
        }

    init {
        val place = container.whereabouts.value.map { it.place?.cell }.distinctUntilChanged()
        scope.launch {
            combine(isVisible, place, redraws) { visible, _, _ -> visible }.collectLatest { visible ->
                known = container.knownSky()
                tellThePhone()
                if (!visible) return@collectLatest
                draw()
                if (painter.moves && ValueAnimator.areAnimatorsEnabled() && !power.isPowerSaveMode) move()
                while (true) {
                    delay(1.minutes)
                    tellThePhone()
                    draw()
                }
            }
        }
    }

    fun stop() = scope.cancel()

    fun draw() {
        val canvas = surface.lockHardwareCanvas() ?: return // Android is not ready for it, and will ask again.
        try {
            painter.paint(canvas, known.at(container.clock.now()), seconds % WRAP_SECONDS)
        } finally {
            surface.unlockCanvasAndPost(canvas)
        }
    }

    /** Clouds and rain do not stop dead but come to rest. */
    private suspend fun move() {
        val began = SystemClock.uptimeMillis()
        var last = began
        while (last - began < MOVES_MILLIS) {
            delay(FRAME_MILLIS)
            val now = SystemClock.uptimeMillis()
            val pace = ((MOVES_MILLIS - (now - began)) / SLOWS_MILLIS).coerceIn(0f, 1f)
            seconds += (now - last) / 1000f * pace
            last = now
            draw()
        }
    }

    /** Only while the phone is locked or its screen is off, because an app in use might start its screen again. */
    private fun tellThePhone() {
        if (power.isInteractive && !keyguard.isKeyguardLocked) return
        val now = container.clock.now()
        val next = told.next(known.at(now), now)
        if (next === told) return
        told = next
        onNewColours()
    }

    private companion object {
        const val MOVES_MILLIS = 6000L
        const val SLOWS_MILLIS = 2000f
    }
}

/** From the copies that the app keeps, so that it needs no network. */
private suspend fun AppContainer.knownSky(): KnownSky {
    val cell = (whereabouts.value.value.place ?: AppContainer.GREENWICH).cell
    val now = clock.now()
    fun <T : Any> copy(question: Question<T>) = replies.load(question.key, question.serializer, now)
    return withContext(Dispatchers.IO) { KnownSky(cell, copy(api.sky(cell)), copy(api.forecast(cell))) }
}

private fun Rgb.toColor(): Color = Color.valueOf(toArgb())
