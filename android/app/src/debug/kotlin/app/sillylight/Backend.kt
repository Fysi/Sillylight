package app.sillylight

import android.content.Context
import app.sillylight.core.api.httpClient
import kotlin.time.Clock

/** The real server, or the invented replies when built with `-PsillylightApi=fixtures`. */
internal fun backend(context: Context): Backend =
    if (BuildConfig.API_URL == "fixtures") Fixtures(context.assets).backend()
    else Backend(BuildConfig.API_URL, httpClient(), Clock.System)
