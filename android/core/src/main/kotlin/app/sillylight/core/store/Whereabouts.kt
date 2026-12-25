package app.sillylight.core.store

import app.sillylight.core.api.Patch
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Place
import app.sillylight.core.api.StandingOn
import kotlinx.serialization.Serializable

/**
 * Everything on the phone that can say where someone lives, in one file. The app keeps that file out of cloud backups
 * and phone-to-phone transfers.
 */
@Serializable
data class Whereabouts(
    /** Where the user is looking. Null until they choose. */
    val place: Place? = null,
    val garden: Garden? = null,
    /** The places looked at last, newest first. */
    val recent: List<Place> = emptyList(),
    /** Whether they have seen what we got right near them, and the way to the garden, and moved on. */
    val welcomed: Boolean = false,
)

/** The user's own patch, and the pin it was made from so that it can be made again. */
@Serializable
class Garden(
    val pin: Pin,
    val standingOn: StandingOn? = null,
    /** Null while the server is still fetching the scan. */
    val patch: Patch? = null,
) {
    override fun toString() = "Garden(hidden)"
}
