package app.sillylight.core.patch

import app.sillylight.core.api.Survey
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * A garden that does not exist, to show what the screen does before anybody has said where they are. It says so beside
 * the picture. A terrace of houses along the north-west, fences, a shed, and trees at the bottom of the garden.
 */
fun exampleGarden(): Scan {
    val size = 112
    val cell = 0.5
    val ground = FloatArray(size * size) { (0.6 * sin((it % size) * 0.03) + 0.012 * (it / size)).toFloat() }
    val above = FloatArray(size * size) {
        val x = (it % size + 0.5) * cell
        val y = (it / size + 0.5) * cell
        var top = 0.0
        // Roofs with their ridge from west to east, and a lower extension behind every second house.
        if (x in 4.0..52.0 && y in 9.0..18.0) top = 5.2 + 3.2 * (1 - abs(y - 13.5) / 4.5)
        if (y in 18.0..22.0 && ((x in 12.0..16.0) || (x in 28.0..32.0))) top = 3.0
        if (y in 12.5..14.5 && ((x in 11.0..12.5) || (x in 27.0..28.5) || (x in 43.0..44.5))) top = 9.6
        if (y > 18 && y < 44 && listOf(4.0, 20.0, 36.0).any { fence -> abs(x - fence) < 0.3 }) top = max(top, 1.8)
        if (y in 43.5..44.1) top = max(top, 1.8)
        if (x in 31.0..34.5 && y in 38.5..42.0) top = max(top, 2.6)
        for ((right, down, radius, height) in TREES) {
            val away = hypot(x - right, y - down) / radius
            // Lumps from a few sines, so that it is the same tree every time.
            val lumps = 0.5 * sin(x * 1.9 + y * 0.8) + 0.4 * sin(y * 2.3 - x * 1.1) + 0.3 * sin(x * 2.9 - y * 1.3)
            if (away < 1) top = max(top, height * (0.35 + 0.65 * sqrt(1 - away * away)) + lumps)
        }
        top.toFloat()
    }
    return Scan(
        surface = Grid(size, size, cell, FloatArray(size * size) { ground[it] + above[it] }),
        ground = Grid(size, size, cell, ground),
        gridNorthDeg = 0.0,
        pin = Spot(27.5, 30.0),
        survey = Survey("", "", "", cell),
        sources = emptyList(),
        toLatLon = listOf(0.0, 0.0, -cell, 0.0, cell, 0.0),
    )
}

private data class Tree(val right: Double, val down: Double, val radius: Double, val height: Double)

private val TREES = listOf(Tree(41.0, 38.0, 4.2, 9.0), Tree(24.0, 41.0, 2.4, 5.0), Tree(12.0, 33.0, 3.4, 7.0), Tree(47.0, 51.0, 5.0, 11.0), Tree(20.0, 51.0, 3.6, 8.0))
