@file:UseSerializers(UtcSerializer::class)

package app.sillylight.core.api

import kotlin.time.Instant
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers

/** Newest first. */
@Serializable
data class Moments(val moments: List<Moment>)

/** Something being watched. What the user calls it is not here, because it stays on their phone. */
@Serializable
data class Moment(
    val id: String,
    val cell: CellPoint,
    val timeZone: String,
    val window: Window,
    val kind: MomentKind,
    val mood: Mood,
    val state: MomentState,
    val dryPct: Int? = null,
    /** Null until it comes into range, and when [missing] says so. */
    val versions: Versions? = null,
    /** When it comes into range, if it is not there yet. */
    val answerFrom: Instant? = null,
    val lookedAt: Instant? = null,
    val nextLookAt: Instant,
    val lines: List<Sentence>,
    /**
     * At most three in a moment's life, oldest first and only ever added to. Phones count how many they have shown,
     * so one of a kind this version does not know stays in the list.
     */
    val notices: List<Notice>,
    @Serializable(KnownInputs::class) val missing: List<Input>,
    val sources: List<Source>,
)

@Serializable(with = MomentKind.Wire::class)
enum class MomentKind {
    StaysDry, Unknown;

    internal object Wire : OpenEnum<MomentKind>("MomentKind", entries, Unknown)
}

@Serializable(with = MomentState.Wire::class)
enum class MomentState {
    TooFar, Watching, Settled, Over, Unknown;

    internal object Wire : OpenEnum<MomentState>("MomentState", entries, Unknown)
}

/** The same day as each forecast version sees it. */
@Serializable
data class Versions(
    val issuedAt: Instant? = null,
    /** Can be longer than the moment, because global models have fixed six-hour steps. */
    val covers: Window,
    val stepH: Int,
    val dry: Int,
    val of: Int,
    /** One row for each version, grim to glorious, one step after another from the start of [covers]. */
    val skies: List<List<SkyStep>>,
) {
    init {
        require(dry in 0..of) { "more dry versions than versions" }
        require(stepH > 0) { "steps without length" }
    }
}

/** An unknown step keeps its place in the row. Leaving it out would move every later step to the wrong time. */
@Serializable(with = SkyStep.Wire::class)
enum class SkyStep {
    Dry, Damp, Wet, Washout, Unknown;

    internal object Wire : OpenEnum<SkyStep>("SkyStep", entries, Unknown)
}

@Serializable
data class Notice(val kind: NoticeKind, val at: Instant, val line: Sentence)

@Serializable(with = NoticeKind.Wire::class)
enum class NoticeKind {
    Settled, Flipped, Final, Unknown;

    internal object Wire : OpenEnum<NoticeKind>("NoticeKind", entries, Unknown)
}

/** [window] is 1 to 24 whole clock hours, starting within a year. */
@Serializable
data class NewMoment(val cell: CellPoint, val window: Window, val kind: MomentKind)

@Serializable
data class Suggestions(val timeZone: String, val suggestions: List<Suggestion>, val sources: List<Source>)

@Serializable
data class Suggestion(val name: String, val window: Window)

/** [at] is when it happened, within the last week. */
@Serializable
data class NewReport(val cell: CellPoint, val at: Instant, val kind: ReportKind)

@Serializable(with = ReportKind.Wire::class)
enum class ReportKind {
    FrostHere, NoFrostHere, WashingDried, WashingStillDamp, Unknown;

    internal object Wire : OpenEnum<ReportKind>("ReportKind", entries, Unknown)
}

/** Whoever holds [token] can read and delete this phone's moments, so it never prints itself. */
@Serializable
class NewInstall(val token: String) {
    override fun toString() = "NewInstall(hidden)"
}
