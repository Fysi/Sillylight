package app.sillylight

import android.content.Context
import app.sillylight.core.api.httpClient
import kotlin.time.Clock

@Suppress("UNUSED_PARAMETER") // The debug one needs it.
internal fun backend(context: Context) = Backend(BuildConfig.API_URL, httpClient(), Clock.System)
