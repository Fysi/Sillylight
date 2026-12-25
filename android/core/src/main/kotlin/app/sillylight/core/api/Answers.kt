@file:UseSerializers(UtcSerializer::class)

package app.sillylight.core.api

import kotlin.time.Instant
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers

@Serializable
data class Answers(
    val timeZone: String,
    val mood: Mood,
    /** When the oldest forecast input behind them was made. */
    val oldestAt: Instant,
    /** False when a raw model stands in for the usual forecast. */
    val calibrated: Boolean,
    /** One of each kind, in the order to show them. */
    @Serializable(KnownAnswers::class) val answers: List<Answer>,
    val sources: List<Source>,
)

@Serializable
data class Answer(
    val kind: AnswerKind,
    val label: Label,
    val line: Sentence? = null,
    val window: Window? = null,
    val usedPatch: Boolean,
    @Serializable(KnownInputs::class) val missing: List<Input>,
)

internal object KnownAnswers : KnownOnly<Answer>(Answer.serializer(), { it.kind != AnswerKind.Unknown })

@Serializable(with = AnswerKind.Wire::class)
enum class AnswerKind {
    Washing, Windscreen, DriestHour, Unknown;

    internal object Wire : OpenEnum<AnswerKind>("AnswerKind", entries, Unknown)
}

@Serializable
class AnswersRequest(val cell: CellPoint, val patch: Patch, val voice: Voice? = null, val locale: String? = null)
