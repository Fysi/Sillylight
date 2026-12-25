package app.sillylight.core.now

import app.sillylight.core.api.Answers
import app.sillylight.core.api.AnswersRequest
import app.sillylight.core.api.ApiClient
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Patch
import app.sillylight.core.api.Question
import app.sillylight.core.store.Whereabouts

/** The user's own patch, when the place they look at is where it lies. */
fun Whereabouts.patchAt(cell: CellPoint): Patch? = garden?.takeIf { it.pin.cell == cell }?.patch

/** The answers for a garden. The key says which rounded place they are for and nothing about the patch. */
fun ApiClient.answersFor(patch: Patch, cell: CellPoint): Question<Answers> =
    Question("garden " + answers(cell).key, Answers.serializer()) { answers(AnswersRequest(cell, patch)) }
