@file:UseSerializers(UtcSerializer::class)

package app.sillylight.core.receipts

import app.sillylight.core.api.ReportKind
import app.sillylight.core.api.UtcSerializer
import app.sillylight.core.time.LocalTimes
import kotlin.time.Instant
import kotlinx.datetime.Month
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers

/** Something people know at a glance and no instrument of ours can see. */
enum class HomeQuestion(val yes: ReportKind, val no: ReportKind) {
    Frost(ReportKind.FrostHere, ReportKind.NoFrostHere),
    Washing(ReportKind.WashingDried, ReportKind.WashingStillDamp),
}

/** When each question was last answered, so that nobody is asked twice in a day. */
@Serializable
data class Answered(val at: Map<HomeQuestion, Instant> = emptyMap())

/**
 * Only what makes sense to ask now: frost on a car while it is still there, in the months that have any, and washing
 * once it has had the day to dry, in the months when people hang it out. The hours and months are our judgement.
 */
fun questionNow(now: Instant, times: LocalTimes, answered: Answered): HomeQuestion? {
    val hour = times.hour(now)
    val month = times.date(now).month
    val question = when {
        hour in 5..10 && (month >= Month.OCTOBER || month <= Month.APRIL) -> HomeQuestion.Frost
        hour in 14..20 && month in Month.MARCH..Month.OCTOBER -> HomeQuestion.Washing
        else -> null
    }
    return question?.takeIf { asked -> answered.at[asked]?.let { times.date(it) } != times.date(now) }
}
