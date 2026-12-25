package app.sillylight.ui.place

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import app.sillylight.R
import app.sillylight.core.api.Place
import app.sillylight.core.place.wherePhoneWas
import app.sillylight.ui.common.Located
import app.sillylight.ui.common.rememberLocate

/** What a "use my location" button shows. [problem] says why the last try gave nothing, and what else to do. */
@Immutable
class MyLocation(val looking: Boolean, val problem: String?, val find: () -> Unit)

/** Asks for permission on the first tap and never before, and only for a rough position. */
@Composable
fun rememberMyLocation(onPlace: (Place) -> Unit): MyLocation {
    var looking by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<Located?>(null) }
    val name = stringResource(R.string.place_last_location)
    val locate = rememberLocate(exactly = false) { located ->
        looking = false
        result = located
        if (located is Located.At) onPlace(wherePhoneWas(located.pin, name))
    }
    val problem = when (result) {
        Located.NotAllowed -> R.string.place_not_allowed
        Located.SwitchedOff -> R.string.place_switched_off
        Located.NotFound -> R.string.place_not_found
        is Located.At, null -> null
    }
    return MyLocation(looking, problem?.let { stringResource(it) }) {
        looking = true
        result = null
        locate()
    }
}
