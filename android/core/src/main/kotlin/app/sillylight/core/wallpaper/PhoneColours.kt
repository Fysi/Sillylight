package app.sillylight.core.wallpaper

import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.SkyPalette
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.skyPalette
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant

/**
 * The colours that the phone was told to wear, [since] when. Each time Android builds the look of every app again, and
 * some of them start their screen anew, so it should hear of new ones rarely.
 *
 * Material You takes little more than the hue of a colour, and the blues of the night, the day and the clouds are nearly
 * one hue. Dawn and dusk are not, but go through three hues in about two hours. So each of them gives the phone one
 * colour, the first that can be seen, and clouds that come and go do not take it away again.
 */
class PhoneColours(sky: SkyState, private val since: Instant) {
    enum class Light { Night, Twilight, Day }

    val palette: SkyPalette = skyPalette(sky)

    /** Null when clouds hide a dawn or a dusk. */
    val light: Light? = when {
        palette.seed.isWarm -> Light.Twilight
        skyPalette(sky.copy(cloudCover = 0.0)).seed.isWarm -> null
        else -> if (sky.sun.altitude > 0.0) Light.Day else Light.Night
    }

    /** What to tell the phone [now]: these again, unless they have become wrong and are not new themselves. */
    fun next(sky: SkyState, now: Instant): PhoneColours {
        val new = PhoneColours(sky, now)
        val patience = when {
            new.light == null -> return this
            new.light != light -> 1.hours
            // In the north of Scotland the sun stays this low all day in December.
            light == Light.Twilight && new.palette.seed != palette.seed -> 4.hours
            else -> return this
        }
        return if (now - since < patience) this else new
    }

    private val Rgb.isWarm get() = red > blue
}
