package app.sillylight.core.api

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.TestClock
import app.sillylight.core.fixture
import java.io.ByteArrayOutputStream
import java.io.PrintStream
import java.util.concurrent.TimeUnit
import java.util.logging.Handler
import java.util.logging.Level
import java.util.logging.LogRecord
import java.util.logging.Logger
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.jsonObject
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import mockwebserver3.SocketEffect
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class ApiClientTest {
    private val server = MockWebServer()
    private val http = httpClient()
    private lateinit var api: ApiClient
    private val greenwich = CellPoint(51.48, 0.0)

    @Before fun start() {
        server.start()
        api = ApiClient(server.url("/").toString(), http, TestClock())
    }

    @After fun stop() {
        server.close()
        http.dispatcher.executorService.shutdown()
    }

    private fun answer(body: String, status: Int = 200, vararg headers: Pair<String, String>) {
        val reply = MockResponse.Builder().code(status).body(body).addHeader("x-request-id", "request-$status")
        for ((name, value) in headers) reply.addHeader(name, value)
        server.enqueue(reply.build())
    }

    private fun cutOff() {
        // OkHttp quietly tries again when a connection it had kept open turns out to be dead.
        http.connectionPool.evictAll()
        server.enqueue(MockResponse.Builder().onResponseStart(SocketEffect.CloseSocket()).build())
    }

    private fun taken(): RecordedRequest = checkNotNull(server.takeRequest(5, TimeUnit.SECONDS)) { "nothing was sent" }

    private fun error(reply: Reply<*>) = (reply as Reply.Failed).error

    @Test fun `a question names the rounded place and nothing else`() = runBlocking<Unit> {
        answer(fixture("forecast"))
        val question = api.forecast(CellPoint(51.48, -0.1))
        val reply = question.ask() as Reply.Ok
        assertEquals(fixture("forecast"), reply.text)
        assertEquals("Greenwich Park", reply.value.site.name)
        assertEquals("forecast 51.48 -0.10", question.key)
        val sent = taken()
        assertEquals("GET /v1/forecast?lat=51.48&lon=-0.10", "${sent.method} ${sent.target}")
        assertNull(sent.headers["Authorization"])
    }

    @Test fun `every call goes to an address in the contract`() = runBlocking<Unit> {
        val patch = (decodeOrNull(PatchReply.serializer(), fixture("patch")) as PatchReply.Ready).patch
        val moment = decodeOrNull(Moment.serializer(), fixture("moment"))!!
        val pin = Pin(51.4779, -0.0015)
        val calls = listOf<suspend () -> Reply<*>>(
            { api.forecast(greenwich).ask() }, { api.outlook(greenwich).ask() }, { api.answers(greenwich).ask() },
            { api.sky(greenwich).ask() }, { api.receipts(greenwich).ask() }, { api.suggestions(greenwich).ask() },
            { api.regions().ask() }, { api.search(PlaceSearch("gb", "SE10 8XJ")) }, { api.preview(PreviewRequest(pin)) },
            { api.patch(PatchRequest(pin, StandingOn.Ground)) }, { api.sun(SunRequest(greenwich, patch)) },
            { api.answers(AnswersRequest(greenwich, patch)) }, { api.newInstall() }, { api.forgetInstall("t") },
            { api.moments("t") }, { api.moment("t", "example-1") }, { api.watch("t", NewMoment(greenwich, moment.window, moment.kind)) },
            { api.stopWatching("t", "example-1") }, { api.report("t", NewReport(greenwich, FIXTURE_NOW, ReportKind.FrostHere)) },
        )
        val sent = calls.map { call ->
            answer("{}", 500)
            assertEquals("request-500", (error(call()) as ApiError.Refused).requestId)
            val request = taken()
            val operation = "${request.method} ${request.url.encodedPath.replace("example-1", "{id}")}"
            assertEquals("the route in the notes", operation, api.recentRequests().first().route)
            val schema = OpenApi.contract.requestSchema(operation)
            val body = request.body?.utf8().orEmpty()
            if (schema == null) assertEquals(operation, "", body)
            else assertEquals(emptyList<String>(), OpenApi.contract.faults(schema, ApiJson.parseToJsonElement(body).jsonObject, operation))
            operation
        }
        assertEquals("only the health check is unused", setOf("GET /healthz"), OpenApi.contract.operations - sent.toSet())
    }

    /** Every request, every log line and every note, for one known pin, postcode, patch and secret. */
    @Test fun `private things stay out of addresses, logs and notes`() = runBlocking<Unit> {
        val lines = mutableListOf<String>()
        val listener = object : Handler() {
            override fun publish(record: LogRecord) { lines += "${record.message} ${record.thrown?.stackTraceToString()}" }
            override fun flush() = Unit
            override fun close() = Unit
        }
        val root = Logger.getLogger("")
        // MockWebServer logs each address it is asked for, which is the server's side and not ours.
        listener.setFilter { !it.loggerName.orEmpty().startsWith("mockwebserver") }
        val okhttp = Logger.getLogger("okhttp3").apply { level = Level.ALL }
        root.addHandler(listener)
        okhttp.addHandler(listener)
        val printed = ByteArrayOutputStream()
        val (out, err) = System.out to System.err
        System.setOut(PrintStream(printed, true))
        System.setErr(PrintStream(printed, true))
        val outside = mutableListOf<String>()
        try {
            val pin = Pin(51.4779, -0.0015)
            val patch = (decodeOrNull(PatchReply.serializer(), fixture("patch")) as PatchReply.Ready).patch
            // Once with a good reply, once with nonsense that quotes the question, once with the connection cut.
            for (reply in listOf<() -> Unit>(
                { answer(fixture("patch")) },
                { answer("""{"echo": "51.4779 SE10 8XJ made-up"""") },
                { cutOff() },
            )) for (call in listOf<suspend () -> Reply<*>>(
                { api.patch(PatchRequest(pin)) },
                { api.preview(PreviewRequest(pin)) },
                { api.search(PlaceSearch("gb", "SE10 8XJ")) },
                { api.sun(SunRequest(pin.cell, patch)) },
                { api.moments("made-up") },
            )) {
                reply()
                outside += call().toString()
                val sent = taken()
                outside += sent.requestLine
                outside += sent.headers.newBuilder().removeAll("Authorization").build().toString()
                assertEquals("no-store", sent.headers["Cache-Control"])
            }
        } finally {
            System.setOut(out)
            System.setErr(err)
            root.removeHandler(listener)
            okhttp.removeHandler(listener)
        }
        outside += api.recentRequests().toString()
        val everything = (outside + lines + printed.toString()).joinToString("\n")
        val skyline = (decodeOrNull(PatchReply.serializer(), fixture("patch")) as PatchReply.Ready).patch.points[0].skyline.take(16)
        for (secret in listOf("51.4779", "0.0015", "SE10", "8XJ", "made-up", skyline)) {
            assertTrue("$secret got out:\n$everything", secret !in everything)
        }
    }

    @Test fun `a refusal says why, for how long, and which request`() = runBlocking<Unit> {
        val problem = """{"type": "about:blank", "title": "Busy", "status": 503, "code": "over_budget", "detail": "Tomorrow."}"""
        answer(problem, 503, "Retry-After" to "120", "Content-Type" to "application/problem+json")
        assertEquals(ApiError.Refused(ProblemCode.OverBudget, "Tomorrow.", 120.seconds, "request-503"), error(api.regions().ask()))
        answer(problem.replace("over_budget", "on_fire"), 503)
        assertEquals(ApiError.Refused(ProblemCode.Unknown, "Tomorrow.", null, "request-503"), error(api.regions().ask()))
        answer("<html>Sign in to our wifi</html>", 403, "Retry-After" to "Fri, 25 Dec 2026 10:00:00 GMT")
        assertEquals(ApiError.Refused(ProblemCode.Unknown, null, null, "request-403"), error(api.regions().ask()))
    }

    @Test fun `an answer that makes no sense is an error with a reference`() = runBlocking<Unit> {
        for (body in listOf("", "<html>Sign in to our wifi</html>", "[]", """{"regions": 4}""", """{"regions": [""")) {
            answer(body)
            assertEquals(body, ApiError.Unreadable("request-200"), error(api.regions().ask()))
        }
    }

    @Test fun `an endless answer is given up on`() = runBlocking<Unit> {
        answer(" ".repeat(9 * 1024 * 1024) + fixture("regions"))
        assertEquals(ApiError.Unreadable("request-200"), error(api.regions().ask()))
    }

    @Test fun `no answer is offline`() = runBlocking<Unit> {
        cutOff()
        assertEquals(ApiError.Offline, error(api.regions().ask()))
        server.enqueue(MockResponse.Builder().body(fixture("forecast")).onResponseBody(SocketEffect.CloseSocket()).build())
        assertEquals("cut off half way", ApiError.Offline, error(api.forecast(greenwich).ask()))
        server.close()
        assertEquals("no server at all", ApiError.Offline, error(api.regions().ask()))
    }

    /** Following one could carry a pin or a secret to somebody else. */
    @Test fun `a redirect is not followed`() = runBlocking<Unit> {
        val elsewhere = MockWebServer().apply { start() }
        for (status in listOf(301, 307, 308)) {
            answer("", status, "Location" to elsewhere.url("/").toString())
            assertEquals(ApiError.Unreadable("request-$status"), error(api.patch(PatchRequest(Pin(51.4779, -0.0015)))))
        }
        assertEquals(0, elsewhere.requestCount)
        elsewhere.close()
    }

    @Test fun `there is no http cache and there are time limits`() {
        assertNull(http.cache)
        assertTrue(http.callTimeoutMillis in 1..60_000)
        assertTrue(http.connectTimeoutMillis in 1..60_000)
    }

    @Test fun `leaving a screen stops its request`() = runBlocking<Unit> {
        server.enqueue(MockResponse.Builder().headersDelay(20, TimeUnit.SECONDS).body(fixture("regions")).build())
        val asking = async { api.regions().ask() }
        while (http.dispatcher.runningCallsCount() == 0) delay(5)
        asking.cancel()
        asking.join()
        while (http.dispatcher.runningCallsCount() > 0) delay(5)
    }

    @Test fun `only the last few requests are remembered`() = runBlocking<Unit> {
        repeat(12) {
            answer(fixture("regions"))
            assertTrue(api.regions().ask() is Reply.Ok)
        }
        assertEquals(List(10) { RequestNote(FIXTURE_NOW, "GET /v1/regions", 200, "request-200") }, api.recentRequests())
    }
}
