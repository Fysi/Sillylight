package app.sillylight.core.api

import kotlinx.serialization.Serializable

/** [text] is often a home postcode, so it never prints itself. */
@Serializable
class PlaceSearch(val region: String, val text: String) {
    override fun toString() = "PlaceSearch(hidden)"
}

/** Best match first. */
@Serializable
data class PlacesFound(val places: List<Place>, val sources: List<Source>)

@Serializable
class Place(
    val name: String,
    val kind: PlaceKind,
    val cell: CellPoint,
    /** The middle of a postcode, to open the garden scan on the right street. Keep it on the phone. */
    val centre: Pin? = null,
) {
    override fun toString() = "Place(hidden)"
}

@Serializable(with = PlaceKind.Wire::class)
enum class PlaceKind {
    Postcode, Settlement, Landmark, Unknown;

    internal object Wire : OpenEnum<PlaceKind>("PlaceKind", entries, Unknown)
}

@Serializable
data class Regions(val regions: List<Region>)

@Serializable
data class Region(
    val id: String,
    val name: String,
    val timeZone: String,
    val defaultLocale: String,
    val bounds: Bounds,
    /** The official page, for when there is no forecast to lead to it. */
    val warningsUrl: String,
    /** Whether patches can be made anywhere in this region. */
    val patches: Boolean,
)

@Serializable
data class Bounds(val south: Double, val west: Double, val north: Double, val east: Double)
