@file:UseSerializers(UtcSerializer::class)

package app.sillylight.core.api

import kotlin.math.abs
import kotlin.math.round
import kotlin.time.Instant
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers

/** A sentence ready to show. [plain] is the same fact without the joke. */
@Serializable
data class Sentence(val text: String, val plain: String) {
    fun shown(plainWords: Boolean): String = if (plainWords) plain else text
}

/** Half the time the number lands between [p25] and [p75], and four times in five between [p10] and [p90]. */
@Serializable
data class Range(val p10: Double, val p25: Double, val p50: Double, val p75: Double, val p90: Double) {
    internal fun within(sensible: ClosedRange<Double>) = listOf(p10, p25, p50, p75, p90).all { it in sensible }
}

/** From [from] up to [to]. */
@Serializable
data class Window(val from: Instant, val to: Instant) {
    init {
        require(from <= to) { "a window ends before it starts" }
    }

    /** Then what we said about it is no longer advice. */
    fun isOver(now: Instant) = to <= now
}

/**
 * A place rounded to 0.01 degrees, which is all the server learns about where someone looks. It cannot be made from
 * anything finer, so an exact position cannot slip into a web address.
 */
@Serializable
data class CellPoint(val lat: Double, val lon: Double) {
    init {
        require(lat in -90.0..90.0 && lon in -180.0..180.0) { "not on the globe" }
        require(isRounded(lat) && isRounded(lon)) { "not rounded to 0.01 degrees" }
    }

    companion object {
        fun containing(lat: Double, lon: Double) = CellPoint(rounded(lat), rounded(lon))

        // Adding zero turns -0.0 into 0.0.
        private fun rounded(degrees: Double) = round(degrees * 100.0) / 100.0 + 0.0
        private fun isRounded(degrees: Double) = abs(degrees * 100.0 - round(degrees * 100.0)) < 1e-6
    }
}

/** An exact position, which may be someone's home. It never prints itself, so it cannot reach a log or a crash report. */
@Serializable
class Pin(val lat: Double, val lon: Double) {
    init {
        require(lat in -90.0..90.0 && lon in -180.0..180.0) { "not on the globe" }
    }

    val cell: CellPoint get() = CellPoint.containing(lat, lon)

    override fun equals(other: Any?) = other is Pin && other.lat == lat && other.lon == lon
    override fun hashCode() = 31 * lat.hashCode() + lon.hashCode()
    override fun toString() = "Pin(hidden)"
}

/** One data source. [credit] is the exact line its licence asks us to show. */
@Serializable
data class Source(
    val id: String,
    val name: String,
    val url: String,
    @SerialName("class") val licenceClass: LicenceClass,
    val licence: String,
    val licenceUrl: String,
    val credit: String,
    val modified: Boolean,
)

@Serializable(with = LicenceClass.Wire::class)
enum class LicenceClass {
    ShareAlike, WeatherNext, Open, Unknown;

    internal object Wire : OpenEnum<LicenceClass>("LicenceClass", entries, Unknown)
}

/** How the whole screen speaks. */
@Serializable(with = Mood.Wire::class)
enum class Mood {
    Witty, Plain, Hazard, Unknown;

    internal object Wire : OpenEnum<Mood>("Mood", entries, Unknown)
}

@Serializable(with = Voice.Wire::class)
enum class Voice {
    Witty, Plain, Unknown;

    internal object Wire : OpenEnum<Voice>("Voice", entries, Unknown)
}

/** How much weight an answer can bear. Shown beside it. */
@Serializable(with = Label.Wire::class)
enum class Label {
    Measured, GoodEstimate, RuleOfThumb, Experimental, JustForFun, Unknown;

    internal object Wire : OpenEnum<Label>("Label", entries, Unknown)
}

/** Something a reply should have had and may list as missing. */
@Serializable(with = Input.Wire::class)
enum class Input {
    Temperature, FeelsLike, Rain, Snow, Lightning, Wind, Gusts, WindDirection, Humidity, Cloud, Visibility, Pressure,
    Uv, Radiation, Radar, Warnings, Outlook, Versions, Patch, Unknown;

    internal object Wire : OpenEnum<Input>("Input", entries, Unknown)
}

internal object KnownInputs : KnownOnly<Input>(Input.serializer(), { it != Input.Unknown })

internal val SENSIBLE_CELSIUS = -90.0..60.0
internal val SENSIBLE_PERCENT = 0.0..100.0
internal val SENSIBLE_METRES_A_SECOND = 0.0..120.0

/** Screens use these times as list keys, and a repeated key crashes them. */
internal fun <T, C : Comparable<C>> List<T>.isInOrder(by: (T) -> C) = zipWithNext().all { (a, b) -> by(a) < by(b) }
