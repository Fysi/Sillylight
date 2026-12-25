package app.sillylight.ui.common

import android.content.res.Resources
import android.text.format.DateFormat
import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext
import app.sillylight.R
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Input
import app.sillylight.core.api.Label
import app.sillylight.core.api.ProblemCode
import app.sillylight.core.api.Sentence
import app.sillylight.core.time.DayLabel
import app.sillylight.core.time.LocalTimes
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.util.Locale
import kotlin.time.Duration
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.Instant
import kotlinx.datetime.toJavaDayOfWeek
import kotlinx.datetime.toJavaLocalDate

/** Whether the user asked for the facts without the jokes. */
val LocalPlainWords = staticCompositionLocalOf { false }

/** The server sends both, so the switch works without a signal. */
val Sentence.words: String
    @Composable @ReadOnlyComposable get() = shown(LocalPlainWords.current)

/** Follows the phone's 24-hour setting. */
@Composable
@ReadOnlyComposable
fun LocalTimes.clock(at: Instant): String = clock(at, DateFormat.is24HourFormat(LocalContext.current))

/** Like "Updated 3 hours ago". */
fun Resources.updated(age: Duration): String = when {
    age < 1.minutes -> getString(R.string.updated_now)
    age.inWholeHours < 1 -> age.inWholeMinutes.toInt().let { getQuantityString(R.plurals.updated_minutes, it, it) }
    age.inWholeDays < 2 -> age.inWholeHours.toInt().let { getQuantityString(R.plurals.updated_hours, it, it) }
    else -> age.inWholeDays.toInt().let { getQuantityString(R.plurals.updated_days, it, it) }
}

/** Like "Today", "Saturday" or "Fri 1 Jan". */
fun Resources.day(label: DayLabel): String = when (label) {
    DayLabel.Yesterday -> getString(R.string.day_yesterday)
    DayLabel.Today -> getString(R.string.day_today)
    DayLabel.Tomorrow -> getString(R.string.day_tomorrow)
    is DayLabel.Weekday -> label.day.toJavaDayOfWeek().getDisplayName(TextStyle.FULL, Locale.UK)
    is DayLabel.OnDate -> SHORT_DATE.format(label.date.toJavaLocalDate())
}

/** What went wrong and what to do about it. */
fun Resources.error(error: ApiError): String = when (error) {
    ApiError.Offline -> getString(R.string.error_offline)
    is ApiError.Unreadable -> getString(R.string.error_unreadable)
    is ApiError.Refused -> listOfNotNull(
        getString(
            when (error.code) {
                ProblemCode.NotCovered -> R.string.error_not_covered
                ProblemCode.RateLimited -> R.string.error_rate_limited
                ProblemCode.LimitReached -> R.string.error_limit_reached
                ProblemCode.OverBudget -> R.string.error_over_budget
                ProblemCode.PatchOutdated -> R.string.error_patch_outdated
                ProblemCode.NotFound -> R.string.error_not_found
                ProblemCode.TryAgain, ProblemCode.UpstreamUnavailable -> R.string.error_upstream
                ProblemCode.InvalidRequest, ProblemCode.Unauthorized, ProblemCode.MethodNotAllowed, ProblemCode.Internal,
                ProblemCode.Unknown -> R.string.error_server
            },
        ),
        error.retryAfter?.let { wait(it) },
    ).joinToString(" ")
}

private fun Resources.wait(time: Duration): String {
    // Rounded up, so that trying again at the time it says works.
    val minutes = (time + 59.seconds).inWholeMinutes.toInt()
    return if (minutes <= 90) getQuantityString(R.plurals.error_wait_minutes, minutes, minutes)
    else (minutes + 59).div(60).let { getQuantityString(R.plurals.error_wait_hours, it, it) }
}

/** Like "The oldest number here is 3 hours old". */
fun Resources.oldest(age: Duration): String = when {
    age < 1.hours -> getString(R.string.oldest_recent)
    age < 2.days -> age.inWholeHours.toInt().let { getQuantityString(R.plurals.oldest_hours, it, it) }
    else -> age.inWholeDays.toInt().let { getQuantityString(R.plurals.oldest_days, it, it) }
}

/** Like "Not available: wind, gusts". Null when nothing is missing. */
fun Resources.missing(inputs: List<Input>): String? = inputs.map { getString(it.label) }.distinct()
    .takeIf { it.isNotEmpty() }?.let { getString(R.string.missing, it.joinToString()) }

private val Input.label: Int
    @StringRes get() = when (this) {
        Input.Temperature -> R.string.input_temperature
        Input.FeelsLike -> R.string.input_feels_like
        Input.Rain -> R.string.input_rain
        Input.Snow -> R.string.input_snow
        Input.Lightning -> R.string.input_lightning
        Input.Wind -> R.string.input_wind
        Input.Gusts -> R.string.input_gusts
        Input.WindDirection -> R.string.input_wind_direction
        Input.Humidity -> R.string.input_humidity
        Input.Cloud -> R.string.input_cloud
        Input.Visibility -> R.string.input_visibility
        Input.Pressure -> R.string.input_pressure
        Input.Uv -> R.string.input_uv
        Input.Radiation -> R.string.input_radiation
        Input.Radar -> R.string.input_radar
        Input.Warnings -> R.string.input_warnings
        Input.Outlook -> R.string.input_outlook
        Input.Versions -> R.string.input_versions
        Input.Patch -> R.string.input_patch
        Input.Unknown -> R.string.input_unknown
    }

/** How much weight an answer can bear. */
fun Resources.label(label: Label): String = getString(
    when (label) {
        Label.Measured -> R.string.label_measured
        Label.GoodEstimate -> R.string.label_good_estimate
        Label.RuleOfThumb -> R.string.label_rule_of_thumb
        Label.Experimental -> R.string.label_experimental
        Label.JustForFun -> R.string.label_just_for_fun
        Label.Unknown -> R.string.label_unknown
    },
)

private val SHORT_DATE = DateTimeFormatter.ofPattern("EEE d MMM", Locale.UK)
