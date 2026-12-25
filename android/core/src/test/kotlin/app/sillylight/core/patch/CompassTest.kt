package app.sillylight.core.patch

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CompassTest {
    @Test fun `eight winds, and north on both sides of zero`() {
        assertEquals(Compass.North, Compass.of(0.0))
        assertEquals(Compass.North, Compass.of(-22.0))
        assertEquals(Compass.North, Compass.of(338.0))
        assertEquals(Compass.NorthEast, Compass.of(23.0))
        assertEquals(Compass.South, Compass.of(180.0))
        assertEquals(Compass.West, Compass.of(-90.0))
    }

    @Test fun `a seat is so many metres this way`() {
        assertEquals(Way(2.5, Compass.NorthEast), Way.to(1.8, 1.8, 0.0))
        assertEquals(Way(2.5, Compass.North), Way.to(0.0, 2.5, 1.5))
        assertEquals(Way(1.0, Compass.SouthWest), Way.to(-0.7, -0.8, 0.0))
        assertNull("the middle", Way.to(0.0, 0.0, 1.0))
        assertNull("as good as the middle", Way.to(0.1, -0.1, 1.0))
    }

    @Test fun `the grid can be turned far enough to matter`() {
        assertEquals(Compass.North, Way.to(1.0, 2.5, 0.0)!!.towards)
        assertEquals(Compass.NorthEast, Way.to(1.0, 2.5, 3.0)!!.towards)
    }
}
