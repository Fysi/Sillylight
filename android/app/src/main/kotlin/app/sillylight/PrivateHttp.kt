package app.sillylight

import android.os.Build
import app.sillylight.core.api.httpClient
import okhttp3.OkHttpClient
import okhttp3.android.AndroidDns

/**
 * From Android 17 the connection hides the name of our server from the network, if the server's DNS record says how.
 * Without such a record it connects as it always did. docs/running.md says what the server needs.
 */
internal fun privateHttpClient(): OkHttpClient {
    val http = httpClient()
    return if (Build.VERSION.SDK_INT < Build.VERSION_CODES.CINNAMON_BUN) http else http.newBuilder().dns(AndroidDns()).build()
}
