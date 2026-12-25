package app.sillylight.core.place

import app.sillylight.core.api.Pin
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.store.Whereabouts

/** Leaves the garden alone: people look at the weather elsewhere without moving house. */
fun Whereabouts.lookingAt(place: Place): Whereabouts {
    // Where the phone was is one entry, however often it was asked.
    val others = recent.filterNot { it.isSame(place) || (it.isWhereThePhoneWas && place.isWhereThePhoneWas) }
    return copy(place = place, recent = (listOf(place) + others).take(MOST_RECENT))
}

fun Whereabouts.forgetting(place: Place): Whereabouts = copy(recent = recent.filterNot { it.isSame(place) })

/** Where the phone was when somebody tapped "use my location", rounded to about a kilometre. The rest of [pin] is dropped. */
fun wherePhoneWas(pin: Pin, name: String) = Place(name, PlaceKind.Unknown, pin.cell)

private val Place.isWhereThePhoneWas get() = kind == PlaceKind.Unknown

private fun Place.isSame(other: Place) = name == other.name && cell == other.cell

private const val MOST_RECENT = 6
