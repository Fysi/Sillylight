@file:UseSerializers(UtcSerializer::class)

package app.sillylight.core.api

import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers

/** The first days at one place. */
@Serializable
data class Forecast(
    val region: String,
    val cell: CellPoint,
    val timeZone: String,
    /** The place the numbers are really for. */
    val site: Site,
    val issuedAt: Instant,
    /** When the oldest input still in use was made. Show this one's age. */
    val oldestAt: Instant,
    /** After this the sentences may be wrong. Show the hours and their age instead. */
    val validUntil: Instant,
    /** False when a raw model stands in for the usual source. */
    val calibrated: Boolean,
    val mood: Mood,
    /** Show the way to the official warnings above everything else. On any other [Mood.Hazard], right under the headline. */
    val officialFirst: Boolean,
    val headline: Sentence,
    /** The chance behind the headline. A dry headline has the chance of rain in the hours that it calls dry. */
    val chance: HeadlineChance? = null,
    val beside: List<Sentence>,
    val trackRecord: Sentence? = null,
    val warnings: Warnings,
    val days: List<Day>,
    val hours: List<Hour>,
    @Serializable(KnownInputs::class) val missing: List<Input>,
    val sources: List<Source>,
) {
    init {
        require(hours.isInOrder { it.at } && days.isInOrder { it.date }) { "hours or days are out of order" }
        require(hours.size <= MOST_HOURS) { "far too many hours" }
    }

    /** The hour [now] is in, first, and what comes after it. Its first item can be later than now if hours are missing. */
    fun hoursFrom(now: Instant): List<Hour> = hours.filter { it.at > now - 1.hours }

    /** Today and what comes after it. */
    fun daysFrom(now: Instant): List<Day> = days.filter { it.to > now }
}

/** Several times what the server promises. */
private const val MOST_HOURS = 30 * 24

@Serializable
data class HeadlineChance(val pct: Int, val of: ChanceOf, val window: Window) {
    init {
        require(pct in 0..100) { "not a chance" }
    }
}

@Serializable(with = ChanceOf.Wire::class)
enum class ChanceOf {
    Rain, HeavyRain, Snow, Thunder, Ice, Fog, Unknown;

    internal object Wire : OpenEnum<ChanceOf>("ChanceOf", entries, Unknown)
}

@Serializable
data class Site(val name: String? = null, val distanceKm: Double, val altitudeM: Double)

/** Official warnings are linked to, never graded or reworded. */
@Serializable
data class Warnings(
    val status: WarningStatus,
    /** Official titles, word for word. When [WarningStatus.Stale] they are from the last check that worked. */
    val active: List<String>,
    /** When the last of them ends. From then on an old copy must not show them. */
    val activeUntil: Instant? = null,
    val checkedAt: Instant? = null,
    val url: String,
)

@Serializable(with = WarningStatus.Wire::class)
enum class WarningStatus {
    NotConfigured, Clear, Active, Stale, Unknown;

    internal object Wire : OpenEnum<WarningStatus>("WarningStatus", entries, Unknown)
}

@Serializable
data class Day(
    val date: LocalDate,
    val from: Instant,
    val to: Instant,
    val lowC: Int? = null,
    val highC: Int? = null,
    /** Of anything that falls, so it counts snow too. */
    val rainPct: Int? = null,
    /** The highest chance of snow in any one hour, so the chance for the day is at least this. */
    val snowPct: Int? = null,
    val sunrise: Instant? = null,
    val sunset: Instant? = null,
) {
    init {
        require(listOfNotNull(lowC, highC).all { it.toDouble() in SENSIBLE_CELSIUS }) { "not a temperature in Celsius" }
        require(listOfNotNull(rainPct, snowPct).all { it in 0..100 }) { "not a chance" }
    }
}

/** Amounts, chances and gusts cover the hour from [at]. The rest is for [at] itself. Null means not known. */
@Serializable
data class Hour(
    val at: Instant,
    val tempC: Range? = null,
    val feelsC: Range? = null,
    val rainPct: Int? = null,
    val snowPct: Int? = null,
    val lightningPct: Int? = null,
    val windMs: Range? = null,
    val gustMs: Range? = null,
    val windFromDeg: Double? = null,
    val cloudPct: Range? = null,
    val humidityPct: Range? = null,
    val visibilityM: Range? = null,
    val pressureHpa: Double? = null,
    val uv: Double? = null,
) {
    init {
        require(listOfNotNull(tempC, feelsC).all { it.within(SENSIBLE_CELSIUS) }) { "not a temperature in Celsius" }
        require(listOfNotNull(windMs, gustMs).all { it.within(SENSIBLE_METRES_A_SECOND) }) { "not a wind speed" }
        require(listOfNotNull(cloudPct, humidityPct).all { it.within(SENSIBLE_PERCENT) }) { "not a percentage" }
        require(listOfNotNull(rainPct, snowPct, lightningPct).all { it in 0..100 }) { "not a chance" }
    }
}
