package app.sillylight.core.api

import java.io.IOException
import java.util.Locale
import kotlin.coroutines.resume
import kotlin.time.Clock
import kotlin.time.Duration.Companion.seconds
import kotlin.time.Instant
import kotlin.time.toJavaDuration
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.serialization.KSerializer
import okhttp3.CacheControl
import okhttp3.Call
import okhttp3.Callback
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response

/** The app makes one of these and shares it. It has no HTTP cache: `Loader` keeps copies, with their age. */
fun httpClient(): OkHttpClient = OkHttpClient.Builder()
    .connectTimeout(10.seconds.toJavaDuration())
    // Covers the whole exchange. A place nobody has asked about before is fetched while we wait.
    .callTimeout(40.seconds.toJavaDuration())
    // The server never redirects, and following one could carry a pin or a token to somebody else.
    .followRedirects(false)
    .followSslRedirects(false)
    .build()

/**
 * The only thing that talks to the server.
 *
 * Exact positions, patches, postcodes and tokens travel in bodies and one header, never in an address. Nothing here
 * writes to a log, and errors carry no text from a request or a reply.
 */
class ApiClient(baseUrl: String, private val http: OkHttpClient, private val clock: Clock) {
    private val base = baseUrl.toHttpUrl()
    private val recent = ArrayDeque<RequestNote>()

    // Questions anyone can ask about a rounded place.
    fun forecast(cell: CellPoint) = question("forecast", cell, Forecast.serializer())
    fun outlook(cell: CellPoint) = question("outlook", cell, Outlook.serializer())
    fun answers(cell: CellPoint) = question("answers", cell, Answers.serializer())
    fun sky(cell: CellPoint) = question("sky", cell, Sky.serializer())
    fun receipts(cell: CellPoint) = question("receipts", cell, Receipts.serializer())
    fun suggestions(cell: CellPoint) = question("moments/suggestions", cell, Suggestions.serializer())
    fun regions() = question("regions", null, Regions.serializer())

    // Questions with something private in the body.
    suspend fun search(asked: PlaceSearch) = post("places/search", PlaceSearch.serializer(), asked, PlacesFound.serializer())
    suspend fun preview(asked: PreviewRequest) = post("patches/preview", PreviewRequest.serializer(), asked, PreviewReply.serializer())
    suspend fun patch(asked: PatchRequest) = post("patches", PatchRequest.serializer(), asked, PatchReply.serializer())
    suspend fun sun(asked: SunRequest) = post("patches/sun", SunRequest.serializer(), asked, GardenDay.serializer())
    suspend fun answers(asked: AnswersRequest) = post("answers", AnswersRequest.serializer(), asked, Answers.serializer())

    // Things that belong to one install. `Install` looks after the token and calls these.
    suspend fun newInstall(): Reply<NewInstall> =
        send(request("installs").secret().post(NOTHING), "POST /v1/installs", reading(NewInstall.serializer()))

    suspend fun forgetInstall(token: String): Reply<Unit> =
        send(request("installs/me").secret(token).delete(), "DELETE /v1/installs/me") {}

    suspend fun moments(token: String): Reply<Moments> =
        send(request("moments").secret(token), "GET /v1/moments", reading(Moments.serializer()))

    suspend fun moment(token: String, id: String): Reply<Moment> =
        send(request("moments", id).secret(token), "GET /v1/moments/{id}", reading(Moment.serializer()))

    suspend fun watch(token: String, moment: NewMoment): Reply<Moment> =
        send(request("moments").secret(token).post(json(NewMoment.serializer(), moment)), "POST /v1/moments", reading(Moment.serializer()))

    suspend fun stopWatching(token: String, id: String): Reply<Unit> =
        send(request("moments", id).secret(token).delete(), "DELETE /v1/moments/{id}") {}

    suspend fun report(token: String, report: NewReport): Reply<Unit> =
        send(request("reports").secret(token).post(json(NewReport.serializer(), report)), "POST /v1/reports") {}

    /** The last few requests, newest first, for someone writing a bug report. They do not say which place. */
    fun recentRequests(): List<RequestNote> = synchronized(recent) { recent.toList() }

    private fun <T : Any> question(path: String, cell: CellPoint?, reply: KSerializer<T>): Question<T> {
        val here = cell?.let { listOf("lat" to it.lat, "lon" to it.lon) }.orEmpty().map { (name, degrees) -> name to "%.2f".format(Locale.ROOT, degrees) }
        return Question((listOf(path) + here.map { it.second }).joinToString(" "), reply) {
            send(request(path, query = here), "GET /v1/$path", reading(reply))
        }
    }

    private suspend fun <Q, T : Any> post(path: String, asks: KSerializer<Q>, asked: Q, reply: KSerializer<T>): Reply<T> =
        send(request(path).secret().post(json(asks, asked)), "POST /v1/$path", reading(reply))

    private fun request(path: String, id: String? = null, query: List<Pair<String, String>> = emptyList()): Request.Builder {
        val url = base.newBuilder().addPathSegments("v1/$path")
        id?.let(url::addPathSegment)
        for ((name, value) in query) url.addQueryParameter(name, value)
        return Request.Builder().url(url.build())
    }

    /** Keeps the reply out of any HTTP cache that somebody adds later. */
    private fun Request.Builder.secret(token: String? = null): Request.Builder {
        cacheControl(CacheControl.Builder().noStore().build())
        return if (token == null) this else header("Authorization", "Bearer $token")
    }

    private fun <Q> json(serializer: KSerializer<Q>, body: Q): RequestBody =
        ApiJson.encodeToString(serializer, body).toRequestBody("application/json".toMediaType())

    private fun <T : Any> reading(serializer: KSerializer<T>): (String) -> T? = { decodeOrNull(serializer, it) }

    /** [route] is the address with nothing filled in. [decode] gives null for a body that makes no sense. */
    private suspend fun <T : Any> send(request: Request.Builder, route: String, decode: (String) -> T?): Reply<T> =
        suspendCancellableCoroutine { waiting ->
            val call = http.newCall(request.build())
            waiting.invokeOnCancellation { call.cancel() }
            call.enqueue(object : Callback {
                override fun onFailure(call: Call, e: IOException) = waiting.resume(Reply.Failed(ApiError.Offline))

                override fun onResponse(call: Call, response: Response) = waiting.resume(
                    try {
                        response.use { read(it, route, decode) }
                    } catch (_: IOException) {
                        Reply.Failed(ApiError.Offline) // Cut off half way.
                    },
                )
            })
        }

    private fun <T : Any> read(response: Response, route: String, decode: (String) -> T?): Reply<T> {
        val id = response.header("x-request-id")
        note(RequestNote(clock.now(), route, response.code, id))
        val unreadable = Reply.Failed(ApiError.Unreadable(id))
        val source = response.body.source()
        if (response.isRedirect || source.request(LONGEST_REPLY + 1)) return unreadable
        val text = source.readUtf8()
        if (response.isSuccessful) return decode(text)?.let { Reply.Ok(it, text) } ?: unreadable
        // Something in between, such as a hotel's wifi, may answer without a problem body.
        val problem = decodeOrNull(Problem.serializer(), text)
        val wait = response.header("Retry-After")?.toLongOrNull()?.takeIf { it >= 0 }?.seconds
        return Reply.Failed(ApiError.Refused(problem?.code ?: ProblemCode.Unknown, problem?.detail, wait, id))
    }

    private fun note(note: RequestNote) = synchronized(recent) {
        recent.addFirst(note)
        if (recent.size > NOTES_KEPT) recent.removeLast()
    }

    private companion object {
        val NOTHING = ByteArray(0).toRequestBody()
        const val NOTES_KEPT = 10

        /** Several times the largest real reply, which is the relief around a pin. */
        const val LONGEST_REPLY = 8L * 1024 * 1024
    }
}

/** Enough to find one request in the server's log. */
data class RequestNote(val at: Instant, val route: String, val status: Int, val id: String?)
