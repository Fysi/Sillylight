@file:OptIn(ExperimentalSerializationApi::class)
@file:UseSerializers(UtcSerializer::class)

package app.sillylight.core.api

import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.KSerializer
import kotlinx.serialization.KeepGeneratedSerializer
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.Transient
import kotlinx.serialization.UseSerializers
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonClassDiscriminator
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.JsonEncoder
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject

/** Sending one of these, or a [PatchRequest], is the only time an exact position leaves the phone. */
@Serializable
class PreviewRequest(val pin: Pin)

@Serializable
class PatchRequest(val pin: Pin, val standingOn: StandingOn? = null)

@Serializable(with = StandingOn.Wire::class)
enum class StandingOn {
    Ground, Roof, Unknown;

    internal object Wire : OpenEnum<StandingOn>("StandingOn", entries, Unknown)
}

@Serializable
@JsonClassDiscriminator("status")
sealed interface PreviewReply {
    @Serializable
    @SerialName("ready")
    class Ready(val preview: Preview) : PreviewReply

    /** This area's scan is being fetched. Send the same request again after the wait. */
    @Serializable
    @SerialName("preparing")
    data class Preparing(val retryAfterSecs: Int) : PreviewReply

    /** Nobody has flown a scan here, or we may not use it. */
    @Serializable
    @SerialName("not_covered")
    data object NotCovered : PreviewReply

    @Serializable
    @SerialName("source_busy")
    data class SourceBusy(val retryAfterSecs: Int) : PreviewReply

    @Serializable
    @SerialName(UNKNOWN_TAG)
    data object Unknown : PreviewReply
}

/** The meanings are the same as for a [PreviewReply]. */
@Serializable
@JsonClassDiscriminator("status")
sealed interface PatchReply {
    @Serializable
    @SerialName("ready")
    class Ready(val patch: Patch) : PatchReply

    @Serializable
    @SerialName("preparing")
    data class Preparing(val retryAfterSecs: Int) : PatchReply

    @Serializable
    @SerialName("not_covered")
    data object NotCovered : PatchReply

    @Serializable
    @SerialName("source_busy")
    data class SourceBusy(val retryAfterSecs: Int) : PatchReply

    @Serializable
    @SerialName(UNKNOWN_TAG)
    data object Unknown : PatchReply
}

/** Heights around the pin, for drawing the relief and its moving shade. */
@Serializable
class Preview(
    val survey: Survey,
    val sources: List<Source>,
    val width: Int,
    val height: Int,
    val cellM: Double,
    /**
     * Base64 of little-endian 16-bit numbers, row by row from the north-west corner: centimetres above [baseM],
     * buildings and trees included. 65535 is a gap.
     */
    val heightsCm: String,
    /** The same grid without buildings and trees. */
    val groundCm: String,
    val baseM: Double,
    /** Where the pin landed, in cells from the north-west corner. */
    val pinCol: Double,
    val pinRow: Double,
    /** `lat = a + b*col + c*row`, then the same three for `lon`. */
    val toLatLon: List<Double>,
    /** Degrees clockwise from true north to the top of the grid. */
    val gridNorthDeg: Double,
    /** Base64 PNG of the same view, shaded. */
    val reliefPng: String,
)

/** The scan under the pin. */
@Serializable
data class Survey(
    val id: String,
    val name: String,
    /** As its publisher puts it. Show it: a new extension will not be in an old scan. */
    val flown: String,
    val cellM: Double,
)

/**
 * The sky from an area about 5 m across. It can reveal where it was made, so it is treated like an address and never
 * prints itself.
 *
 * It goes back to the server exactly as it came. Writing it out again from these fields would lose whatever this
 * version does not know, and the server refuses a patch with a word it did not write.
 */
@OptIn(ExperimentalSerializationApi::class)
@Serializable(with = Patch.AsItCame::class)
@KeepGeneratedSerializer
class Patch private constructor(
    val version: Int,
    val madeAt: Instant,
    val survey: Survey,
    val sources: List<Source>,
    val standingOn: StandingOn,
    /** Height of what is overhead at ground level: a roof, a tree or a parked van. */
    val coveredByM: Double? = null,
    /** Share of the surroundings that the scan covers. Gaps count as open sky, so say so when it is low. */
    val coveragePct: Double,
    /** The middle first. */
    val points: List<PatchPoint>,
) {
    init {
        require(points.isNotEmpty()) { "a patch of nothing" }
    }

    @Transient
    private lateinit var asItCame: JsonObject

    override fun equals(other: Any?) = other is Patch && other.asItCame == asItCame
    override fun hashCode() = asItCame.hashCode()
    override fun toString() = "Patch(hidden)"

    internal object AsItCame : KSerializer<Patch> {
        override val descriptor: SerialDescriptor get() = generatedSerializer().descriptor

        override fun deserialize(decoder: Decoder): Patch {
            val json = (decoder as JsonDecoder).json
            val asItCame = decoder.decodeJsonElement().jsonObject
            return json.decodeFromJsonElement(generatedSerializer(), asItCame).also { it.asItCame = asItCame }
        }

        override fun serialize(encoder: Encoder, value: Patch) =
            (encoder as JsonEncoder).encodeJsonElement(value.asItCame)
    }
}

@Serializable
class PatchPoint(
    val eastM: Double,
    val northM: Double,
    /** Share of the sky that is open. */
    val skyPct: Double,
    /**
     * Base64 of 720 little-endian 16-bit numbers: skyline height in hundredths of a degree, every half degree
     * clockwise from true north.
     */
    val skyline: String,
)

/** [date] is a local date, today when left out. */
@Serializable
class SunRequest(
    val cell: CellPoint,
    val patch: Patch,
    val date: LocalDate? = null,
    val voice: Voice? = null,
    val locale: String? = null,
)

/** One day in one patch. */
@Serializable
data class GardenDay(
    val timeZone: String,
    val mood: Mood,
    /** Local midnight. */
    val from: Instant,
    val stepMin: Int,
    /** Share of the patch in sun under a clear sky, one for each [stepMin] minutes from [from]. */
    val litPct: List<Int>,
    /** Stretches when most of the patch is lit. */
    val windows: List<Window>,
    val hours: List<GardenHour>,
    val bestSeat: Seat? = null,
    val season: Season,
    val lines: List<Sentence>,
    val oldestAt: Instant? = null,
    /** False when a raw model stands in for the usual forecast. */
    val calibrated: Boolean? = null,
    @Serializable(KnownInputs::class) val missing: List<Input>,
    val sources: List<Source>,
) {
    init {
        require(hours.isInOrder { it.at }) { "hours are out of order" }
        require(stepMin > 0 && litPct.all { it in 0..100 }) { "not shares of a patch" }
    }
}

@Serializable
data class GardenHour(
    val at: Instant,
    /** Minutes lit under a clear sky. */
    val litMin: Int,
    /** Chance that the sky is clear enough to notice. Null when there is no cloud forecast that far ahead. */
    val clearPct: Int? = null,
)

/** Metres from the middle of the patch. */
@Serializable
data class Seat(val eastM: Double, val northM: Double, val litMin: Int, val window: Window)

/** When the sun leaves the patch and comes back. A range of dates when nearby points disagree. */
@Serializable
@JsonClassDiscriminator("kind")
sealed interface Season {
    @Serializable
    @SerialName("all_year")
    data object AllYear : Season

    @Serializable
    @SerialName("returns")
    data class Returns(val earliest: LocalDate, val latest: LocalDate) : Season

    @Serializable
    @SerialName("leaves")
    data class Leaves(val earliest: LocalDate, val latest: LocalDate) : Season

    @Serializable
    @SerialName("never")
    data object Never : Season

    /** The scan has too many gaps to say. The server calls this `unknown`. */
    @Serializable
    @SerialName("unknown")
    data object TooManyGaps : Season

    /** An answer added after this version was built. */
    @Serializable
    @SerialName(UNKNOWN_TAG)
    data object Unknown : Season
}

/** Never sent by the server. It only gives the `Unknown` member of a union a name of its own. */
internal const val UNKNOWN_TAG = "?"
