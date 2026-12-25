package app.sillylight.core.moments

import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Moment
import app.sillylight.core.api.MomentState
import app.sillylight.core.api.Suggestion
import kotlin.time.Instant

/** Soonest first, because that is the one they came for. What is over goes last, newest first. */
fun List<Moment>.inOrder(now: Instant): List<Moment> {
    val (over, ahead) = partition { it.isOver(now) }
    return ahead.sortedBy { it.window.from } + over.sortedByDescending { it.window.to }
}

/** Whichever says so first: the server, or the phone with an old copy. */
fun Moment.isOver(now: Instant): Boolean = state == MomentState.Over || window.isOver(now)

/** The days worth offering here: still to come, and not being watched already. The first is the next one. */
fun List<Suggestion>.worthWatching(watched: List<Moment>, cell: CellPoint, now: Instant): List<Suggestion> =
    filter { it.window.canBeWatched(now) && watched.none { moment -> moment.cell == cell && moment.window == it.window } }
