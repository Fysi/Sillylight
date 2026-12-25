package app.sillylight.ui.place

import app.sillylight.app
import app.sillylight.container
import app.sillylight.ui.await
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PlaceTest {
    @Test fun `a place that was searched for and chosen is where every screen looks`() {
        val model = PlaceViewModel(app.container)
        model.search("SE10 8XJ")
        val found = model.state.await("places") { it is PlaceState.Found } as PlaceState.Found
        model.choose(found.places.last())
        assertEquals("SE10 8XJ", app.container.whereabouts.value.await("the choice") { it.place != null }.place?.name)
    }

    @Test fun `a failed search says why`() {
        app.fixtures.brokenWith = 503
        val model = PlaceViewModel(app.container)
        model.search("Greenwich")
        model.state.await("a reason") { it is PlaceState.Failed }
    }
}
