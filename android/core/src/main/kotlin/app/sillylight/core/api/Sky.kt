@file:UseSerializers(UtcSerializer::class)

package app.sillylight.core.api

import kotlin.time.Instant
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers

/** The sky now, and anything worth looking up for. */
@Serializable
data class Sky(
    val timeZone: String,
    val mood: Mood,
    val sun: Sun,
    val live: LiveSky,
    @Serializable(KnownSkyMoments::class) val moments: List<SkyMoment>,
    val radarAt: Instant? = null,
    val oldestAt: Instant? = null,
    val calibrated: Boolean? = null,
    @Serializable(KnownInputs::class) val missing: List<Input>,
    val sources: List<Source>,
)

@Serializable
data class Sun(
    val altitudeDeg: Double,
    /** Clockwise from true north. */
    val bearingDeg: Double,
    val rises: Instant? = null,
    val sets: Instant? = null,
)

/** What to draw this hour. Null means not known, so do not draw it. */
@Serializable
data class LiveSky(
    val cloudPct: Double? = null,
    val rainMmH: Double? = null,
    val snowPct: Int? = null,
    val windMs: Double? = null,
    val windFromDeg: Double? = null,
    val visibilityM: Double? = null,
) {
    init {
        require(cloudPct == null || cloudPct in SENSIBLE_PERCENT) { "not a percentage" }
        require(windMs == null || windMs in SENSIBLE_METRES_A_SECOND) { "not a wind speed" }
        require(rainMmH == null || rainMmH >= 0.0) { "not an amount of rain" }
    }
}

@Serializable
data class SkyMoment(val kind: SkyMomentKind, val label: Label, val line: Sentence, val window: Window? = null)

internal object KnownSkyMoments : KnownOnly<SkyMoment>(SkyMoment.serializer(), { it.kind != SkyMomentKind.Unknown })

@Serializable(with = SkyMomentKind.Wire::class)
enum class SkyMomentKind {
    Rainbow, Sunset, FirstFrost, Unknown;

    internal object Wire : OpenEnum<SkyMomentKind>("SkyMomentKind", entries, Unknown)
}
