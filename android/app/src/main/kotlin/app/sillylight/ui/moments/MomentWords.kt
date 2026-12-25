package app.sillylight.ui.moments

import android.content.Context
import android.text.format.DateFormat
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import app.sillylight.R
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Place
import app.sillylight.core.api.SkyStep
import app.sillylight.core.api.Window
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.moments.Spell
import app.sillylight.core.time.DayLabel
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.day
import app.sillylight.ui.common.clock
import kotlin.time.Instant

/** Like "Saturday, 12pm to 4pm". */
@Composable
fun span(times: LocalTimes, window: Window, now: Instant): String =
    stringResource(R.string.moments_span, LocalResources.current.day(times.day(window.from, now)), times.clock(window.from), times.clock(window.to))

/** Like "Fri 1 Jan, 12pm to 4pm": for words that somebody may read on another day than the one they were written on. */
fun Context.datedSpan(times: LocalTimes, window: Window): String {
    val hours24 = DateFormat.is24HourFormat(this)
    val day = resources.day(DayLabel.OnDate(times.date(window.from)))
    return getString(R.string.moments_span, day, times.clock(window.from, hours24), times.clock(window.to, hours24))
}

/** What they call it. Without a name of its own, a moment goes by its day and hours. */
@Composable
fun title(label: MomentLabel?, times: LocalTimes, window: Window): String =
    label?.name ?: LocalContext.current.datedSpan(times, window)

/** The server only has a cell, so the name of the place comes from the phone. */
@Composable
fun placeName(label: MomentLabel?, cell: CellPoint, place: Place): String =
    label?.place ?: place.name.takeIf { place.cell == cell } ?: stringResource(R.string.moments_cell, cell.lat, cell.lon)

/** Like "Damp from 6am to 12pm." */
@Composable
fun words(spell: Spell, times: LocalTimes): String {
    val sentence = when (spell.step) {
        SkyStep.Dry -> R.string.moments_spell_dry
        SkyStep.Damp -> R.string.moments_spell_damp
        SkyStep.Wet -> R.string.moments_spell_wet
        SkyStep.Washout -> R.string.moments_spell_washout
        SkyStep.Unknown -> R.string.moments_spell_unknown
    }
    return stringResource(sentence, times.clock(spell.window.from), times.clock(spell.window.to))
}
