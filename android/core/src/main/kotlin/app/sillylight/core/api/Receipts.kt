@file:OptIn(ExperimentalSerializationApi::class)
@file:UseSerializers(UtcSerializer::class)

package app.sillylight.core.api

import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers
import kotlinx.serialization.json.JsonClassDiscriminator

/** What we said the evening before, against what fell. */
@Serializable
data class Receipts(
    val timeZone: String,
    val mood: Mood,
    val score: Sentence? = null,
    /** Firm calls on the same days that nobody could judge, which [score] leaves out. */
    val undecidedCalls: Int,
    val worstMiss: Sentence? = null,
    /** The last fortnight here, newest first. */
    val here: List<Check>,
    /** The whole region. Live and replayed are kept apart. */
    val region: List<Reliability>,
    val sources: List<Source>,
)

@Serializable
data class Check(
    val date: LocalDate,
    val window: Window,
    val event: RainEvent,
    val issuedAt: Instant,
    /** Worked out afterwards from archived forecasts. Label it. */
    val replayed: Boolean,
    val saidPct: Int,
    /** Null while [pending], and when the measurements were not good enough to tell. Never count those either way. */
    val happened: Boolean? = null,
    val pending: Boolean,
    val measuredBy: MeasuredBy? = null,
)

/** What counts as rain in a check. */
@Serializable
data class RainEvent(val minMm: Double, val periodH: Int)

@Serializable
@JsonClassDiscriminator("kind")
sealed interface MeasuredBy {
    @Serializable
    @SerialName("gauge")
    data class Gauge(val name: String, val distanceKm: Double) : MeasuredBy

    @Serializable
    @SerialName("radar")
    data object Radar : MeasuredBy

    @Serializable
    @SerialName(UNKNOWN_TAG)
    data object Unknown : MeasuredBy
}

@Serializable
data class Reliability(
    val event: RainEvent,
    val replayed: Boolean,
    /** Below 30, show counts and no percentages. */
    val days: Int,
    /** Share of the error removed compared with always saying the average. */
    val skillPct: Double? = null,
    val bins: List<Bin>,
    /** Readings left out because the gauge missed too many minutes. */
    val undecided: Int,
)

@Serializable
data class Bin(
    /** The average chance we gave in this bin. */
    val saidPct: Double,
    val happened: Int,
    val of: Int,
)
