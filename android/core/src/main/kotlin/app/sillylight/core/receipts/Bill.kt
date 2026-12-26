package app.sillylight.core.receipts

import app.sillylight.core.api.Check
import app.sillylight.core.api.MeasuredBy
import app.sillylight.core.api.RainEvent
import app.sillylight.core.time.LocalTimes

/** What became of one day's forecast. */
enum class Outcome { Rained, StayedDry, NotMeasuredYet, CannotTell }

val Check.outcome: Outcome
    get() = when {
        pending -> Outcome.NotMeasuredYet
        happened == null -> Outcome.CannotTell
        happened -> Outcome.Rained
        else -> Outcome.StayedDry
    }

/** The other thing happened. 50% leans neither way, so it can never miss. A day nobody measured is no miss and no hit. */
val Check.missed: Boolean
    get() = outcome == Outcome.Rained && saidPct < 50 || outcome == Outcome.StayedDry && saidPct > 50

/** The miss that was furthest out, and of equals the newest, as the server picks it. Replayed or not. */
fun List<Check>.worst(): Check? =
    filter { it.missed }.maxWithOrNull(compareBy<Check> { if (it.outcome == Outcome.Rained) 100 - it.saidPct else it.saidPct }.thenBy { it.date })

/** The forecast calls 0.2 mm rain. The radar cannot see that little, so where it is the judge we are asked about more. */
val RainEvent.isMoreThanForecast: Boolean get() = minMm > 0.2

/** From one hour of the day to another, by the clock there. */
data class HoursOfDay(val from: Int, val to: Int)

/** What most lines of a bill have in common, so that it is said once and only the exceptions repeat it. */
class SmallPrint(checks: List<Check>, private val times: LocalTimes) {
    val rain: RainEvent? = checks.map { it.event }.commonest()
    val hours: HoursOfDay? = checks.map { hours(it) }.commonest()

    /** Null when nothing was measured, or by something this version has no name for. */
    val measuredBy: MeasuredBy? = checks.mapNotNull { it.measuredBy }.filter { it != MeasuredBy.Unknown }.commonest()

    fun hoursIfOdd(check: Check): HoursOfDay? = hours(check).takeIf { it != hours }
    fun rainIfOdd(check: Check): RainEvent? = check.event.takeIf { it != rain }
    fun measuredByIfOdd(check: Check): MeasuredBy? = check.measuredBy?.takeIf { it != measuredBy }

    private fun hours(check: Check) = HoursOfDay(times.hour(check.window.from), times.hour(check.window.to))

    private fun <T> List<T>.commonest(): T? = groupingBy { it }.eachCount().maxByOrNull { it.value }?.key
}
