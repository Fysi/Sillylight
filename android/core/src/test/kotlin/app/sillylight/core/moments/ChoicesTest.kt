package app.sillylight.core.moments

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Moment
import app.sillylight.core.api.MomentState
import app.sillylight.core.api.Suggestion
import app.sillylight.core.api.Suggestions
import app.sillylight.core.api.Window
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import org.junit.Assert.assertEquals
import org.junit.Test

class ChoicesTest {
    private val moment = decodeOrNull(Moment.serializer(), fixture("moment"))!!
    private val greenwich = moment.cell
    private fun inDays(days: Int) = (FIXTURE_NOW + days.days).let { Window(it, it + 2.hours) }

    @Test fun `soonest first, and what is over last`() {
        fun moment(id: String, days: Int, state: MomentState = MomentState.Watching) = moment.copy(id = id, window = inDays(days), state = state)
        val all = listOf(moment("old", -3), moment("far", 90), moment("yesterday", -1), moment("called off", 1, MomentState.Over), moment("soon", 2))
        assertEquals(listOf("soon", "far", "called off", "yesterday", "old"), all.inOrder(FIXTURE_NOW).map { it.id })
    }

    @Test fun `only days that are to come and not watched here are offered`() {
        val suggestions = decodeOrNull(Suggestions.serializer(), fixture("suggestions"))!!.suggestions + Suggestion("Yesterday", inDays(-1))
        fun offered(watched: List<Moment>, cell: CellPoint = greenwich) = suggestions.worthWatching(watched, cell, FIXTURE_NOW).map { it.name }
        assertEquals(listOf("New Year's Day", "Easter Monday", "Early May bank holiday"), offered(emptyList()))
        val watched = listOf(moment.copy(window = suggestions[0].window))
        assertEquals("Easter Monday", offered(watched).first())
        assertEquals("somewhere else is another matter", "New Year's Day", offered(watched, CellPoint(55.95, -3.2)).first())
    }
}
