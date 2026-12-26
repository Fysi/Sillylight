package app.sillylight

import android.content.res.AssetManager
import app.sillylight.core.api.ApiJson
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Moments
import app.sillylight.core.api.NewMoment
import app.sillylight.core.api.Window
import app.sillylight.core.api.httpClient
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.time.Clock
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import okhttp3.Interceptor
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Protocol
import okhttp3.Request
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import okio.Buffer

/**
 * The invented replies in `android/fixtures`, behind the real client, so that everything but the network runs as usual.
 * For tests, photographs and working on a screen without a server.
 */
class Fixtures(private val assets: AssetManager) {
    /** Set to answer everything with this status, or with 0 to answer nothing. */
    @Volatile var brokenWith: Int? = null

    /** Answers a route, like "GET /v1/moments", with this instead of its file. */
    val instead: MutableMap<String, String> = ConcurrentHashMap()

    /** Like "GET /v1/forecast", oldest first. */
    val asked: MutableList<String> = CopyOnWriteArrayList()

    private val saved = CopyOnWriteArrayList<Moment>()

    fun reply(name: String): String = assets.open("$name.json").use { it.readBytes().decodeToString() }

    /** The clock starts at the moment the fixtures were made for and runs from there. */
    fun backend(): Backend {
        val started = Clock.System.now()
        val clock = object : Clock {
            override fun now() = NOW + (Clock.System.now() - started)
        }
        return Backend("https://fixtures.invalid", httpClient().newBuilder().addInterceptor(::answer).build(), clock)
    }

    private fun answer(chain: Interceptor.Chain): Response {
        val request = chain.request()
        val route = "${request.method} ${request.url.encodedPath}"
        asked += route
        val status = brokenWith
        if (status == 0) throw IOException("no signal")
        if (status != null) return response(request, status, """{"type": "about:blank", "title": "Broken", "status": $status, "code": "internal"}""")
        instead[route]?.let { return response(request, 200, it) }
        val name = when (route) {
            "GET /v1/forecast" -> "forecast"
            "GET /v1/outlook" -> "outlook"
            "GET /v1/answers" -> "answers"
            "POST /v1/answers" -> "answers-patch"
            "GET /v1/sky" -> "sky"
            "GET /v1/receipts" -> "receipts"
            "GET /v1/regions" -> "regions"
            "GET /v1/moments/suggestions" -> "suggestions"
            "GET /v1/moments" -> return response(request, 200, list())
            "POST /v1/moments" -> return response(request, 200, save(request))
            "POST /v1/installs" -> "install"
            "POST /v1/places/search" -> "places"
            "POST /v1/patches/preview" -> "preview"
            "POST /v1/patches" -> "patch"
            "POST /v1/patches/sun" -> "garden-day"
            else -> return response(request, 204, "")
        }
        return response(request, 200, reply(name))
    }

    /** The place and hours that somebody asked for, with the versions of the invented day. */
    private fun save(request: Request): String {
        val asked = ApiJson.decodeFromString(NewMoment.serializer(), Buffer().also { request.body!!.writeTo(it) }.readUtf8())
        val invented = ApiJson.decodeFromString(Moment.serializer(), reply("moment"))
        val from = asked.window.from
        val moment = invented.copy(
            id = "saved-${saved.size + 1}", cell = asked.cell, window = asked.window,
            versions = invented.versions?.copy(covers = Window(from, from + 12.hours)),
        )
        saved.add(0, moment)
        return ApiJson.encodeToString(Moment.serializer(), moment)
    }

    private fun list(): String {
        val invented = ApiJson.decodeFromString(Moments.serializer(), reply("moments"))
        return ApiJson.encodeToString(Moments.serializer(), Moments(saved + invented.moments))
    }

    private fun response(request: Request, status: Int, body: String) = Response.Builder()
        .request(request)
        .protocol(Protocol.HTTP_1_1)
        .code(status)
        .message("")
        .header("x-request-id", "fixture-${asked.size}")
        .body(body.toResponseBody("application/json".toMediaType()))
        .build()

    companion object {
        val NOW = Instant.parse("2026-12-25T09:12:00Z")
    }
}
