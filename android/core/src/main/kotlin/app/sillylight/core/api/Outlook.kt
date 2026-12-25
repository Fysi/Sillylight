@file:UseSerializers(UtcSerializer::class)

package app.sillylight.core.api

import kotlin.time.Instant
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers

/** Two weeks in six-hour parts. In the first days it is a second opinion; after that it is the forecast. */
@Serializable
data class Outlook(
    val timeZone: String,
    val issuedAt: Instant,
    val mood: Mood,
    val secondOpinion: Sentence? = null,
    /** If so, show the WeatherNext credit line from [sources]. */
    val includesWeathernext: Boolean,
    val parts: List<OutlookPart>,
    @Serializable(KnownInputs::class) val missing: List<Input>,
    val sources: List<Source>,
) {
    init {
        require(parts.isInOrder { it.from }) { "parts are out of order" }
    }
}

/** Six hours, rounded. Null means not known. */
@Serializable
data class OutlookPart(
    val from: Instant,
    val to: Instant,
    val lowC: Int? = null,
    val highC: Int? = null,
    /** Chance of 0.5 mm or more in the six hours. */
    val rainPct: Int? = null,
    val cloudPct: Int? = null,
    val windMs: Int? = null,
    /** How many independent forecasting systems are behind it. */
    val systems: Int,
) {
    init {
        require(listOfNotNull(lowC, highC).all { it.toDouble() in SENSIBLE_CELSIUS }) { "not a temperature in Celsius" }
        require(listOfNotNull(rainPct, cloudPct).all { it in 0..100 }) { "not a percentage" }
    }
}
