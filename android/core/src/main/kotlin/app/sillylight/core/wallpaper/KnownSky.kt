package app.sillylight.core.wallpaper

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Sky
import app.sillylight.core.load.Screen
import app.sillylight.core.now.DayLine
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.liveAt
import app.sillylight.core.sky.skyState
import app.sillylight.core.store.Copy
import app.sillylight.core.widget.LONGEST_SHOWN
import kotlin.time.Instant

/** What the phone can say about the sky over one place without asking anybody. */
class KnownSky(private val cell: CellPoint, private val live: Copy<Sky>?, private val forecast: Copy<Forecast>?) {

    /** As the server saw it if that was just now, otherwise as forecast for this hour, and otherwise only the time of day. */
    fun at(now: Instant): SkyState {
        val seen = live?.let { Screen.Stale(it.value, it.at, now, error = null).liveAt(now) }
        val hours = forecast?.takeIf { seen == null && now - it.at < LONGEST_SHOWN }?.let { DayLine.of(it.value, now, live = null) }
        return hours?.sky(now) ?: skyState(cell, now, seen)
    }
}
