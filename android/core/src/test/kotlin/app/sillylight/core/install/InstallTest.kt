package app.sillylight.core.install

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.TestClock
import app.sillylight.core.api.ApiClient
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Moment
import app.sillylight.core.api.MomentKind
import app.sillylight.core.api.Moments
import app.sillylight.core.api.NewMoment
import app.sillylight.core.api.NewReport
import app.sillylight.core.api.Reply
import app.sillylight.core.api.ReportKind
import app.sillylight.core.api.Window
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.api.httpClient
import app.sillylight.core.fixture
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.coroutines.CoroutineContext
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.Runnable
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class InstallTest {
    @get:Rule val folder = TemporaryFolder()
    private val file get() = File(folder.root, "install.json")
    private val http = httpClient()
    private val server = MockWebServer()
    private val sent = CopyOnWriteArrayList<String>()

    /** Secrets the server still knows. */
    private val alive = CopyOnWriteArrayList<String>()
    private var made = 0
    private var broken = false

    @Before fun start() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val call = "${request.method} ${request.url.encodedPath.removePrefix("/v1/")}"
                val secret = request.headers["Authorization"]?.removePrefix("Bearer ")
                sent += if (secret == null) call else "$call as $secret"
                fun reply(status: Int, body: String = "") = MockResponse.Builder().code(status).body(body).build()
                fun problem(status: Int, code: String) =
                    reply(status, """{"type": "about:blank", "title": "No", "status": $status, "code": "$code"}""")
                return when {
                    broken -> problem(500, "internal")
                    call == "POST installs" -> synchronized(alive) { reply(201, """{"token": "s${++made}"}""").also { alive += "s$made" } }
                    secret !in alive -> problem(401, "unauthorized")
                    call == "DELETE installs/me" -> reply(204).also { alive -= secret }
                    call == "GET moments" -> reply(200, fixture("moments"))
                    call == "POST moments" -> reply(201, fixture("moment"))
                    call == "DELETE moments/gone" -> problem(404, "not_found")
                    else -> reply(204)
                }
            }
        }
        server.start()
    }

    @After fun stop() {
        server.close()
        http.dispatcher.executorService.shutdown()
    }

    /** As after opening the app again. */
    private fun install() = Install(ApiClient(server.url("/").toString(), http, TestClock()), file)

    private val greenwich = CellPoint(51.48, 0.0)
    private val moment = NewMoment(greenwich, Window(FIXTURE_NOW + 1.days, FIXTURE_NOW + 1.days + 4.hours), MomentKind.StaysDry)
    private val report = NewReport(greenwich, FIXTURE_NOW, ReportKind.FrostHere)

    @Test fun `looking and deleting never make an install`() = runBlocking<Unit> {
        val install = install()
        val none = install.moments() as Reply.Ok
        assertEquals(0, none.value.moments.size)
        assertEquals("a copy of it can be kept", none.value, decodeOrNull(Moments.serializer(), none.text))
        assertTrue(install.stopWatching("example-1") is Reply.Ok)
        assertTrue(install.forget() is Reply.Ok)
        assertEquals(emptyList<String>(), sent)
        assertFalse(file.exists())
    }

    @Test fun `the first moment makes an install, once`() = runBlocking<Unit> {
        assertTrue(install().watch(moment) is Reply.Ok)
        assertTrue(install().report(report) is Reply.Ok)
        assertEquals(2, (install().moments() as Reply.Ok).value.moments.size)
        assertEquals(listOf("POST installs", "POST moments as s1", "POST reports as s1", "GET moments as s1"), sent)
    }

    @Test fun `two things at once share one install`() = runBlocking<Unit> {
        val install = install()
        List(8) { async(Dispatchers.IO) { install.report(report) } }.awaitAll()
        assertEquals(1, sent.count { it == "POST installs" })
        alive.clear()
        List(8) { async(Dispatchers.IO) { install.report(report) } }.awaitAll()
        assertEquals(2, sent.count { it == "POST installs" })
    }

    @Test fun `a forgotten install is made again once and the names stay`() = runBlocking<Unit> {
        val labels = MomentLabels(File(folder.root, "labels.json"))
        val install = install()
        install.watch(moment)
        labels.name(moment, MomentLabel("Barbecue", place = null))
        alive.clear()
        sent.clear()
        assertTrue(install.watch(moment) is Reply.Ok)
        assertEquals(listOf("POST moments as s1", "POST installs", "POST moments as s2"), sent)
        assertEquals("Barbecue", MomentLabels(File(folder.root, "labels.json")).all.first()[moment]?.name)
        assertTrue(install().report(report) is Reply.Ok)
        assertEquals("POST reports as s2", sent.last())
    }

    /** The server has made it by then. A phone that forgot the secret could never delete what belongs to it. */
    @Test fun `a new secret is kept even when the screen that asked is gone`() = runBlocking<Unit> {
        lateinit var screen: Job
        val closesTheScreen = object : CoroutineDispatcher() {
            override fun dispatch(context: CoroutineContext, block: Runnable) {
                if (made > 0) screen.cancel()
                Dispatchers.IO.dispatch(context, block)
            }
        }
        val install = Install(ApiClient(server.url("/").toString(), http, TestClock()), file, closesTheScreen)
        screen = launch { install.report(report) }
        screen.join()
        assertEquals(listOf("POST installs"), sent)
        assertTrue(install().forget() is Reply.Ok)
        assertEquals(emptyList<String>(), alive)
    }

    @Test fun `looking after being forgotten finds nothing and makes nothing`() = runBlocking<Unit> {
        val install = install()
        install.watch(moment)
        alive.clear()
        sent.clear()
        assertEquals(0, (install.moments() as Reply.Ok).value.moments.size)
        assertEquals(listOf("GET moments as s1"), sent)
        assertFalse(file.exists())
    }

    @Test fun `a new install that is refused too is not made a third time`() = runBlocking<Unit> {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                sent += request.url.encodedPath
                return if (request.url.encodedPath == "/v1/installs") MockResponse.Builder().code(201).body("""{"token": "s"}""").build()
                else MockResponse.Builder().code(401).body("""{"type": "", "title": "", "status": 401, "code": "unauthorized"}""").build()
            }
        }
        assertTrue(install().report(report) is Reply.Failed)
        assertEquals(listOf("/v1/installs", "/v1/reports", "/v1/installs", "/v1/reports"), sent)
    }

    @Test fun `a moment that is already gone counts as stopped`() = runBlocking<Unit> {
        val install = install()
        install.watch(moment)
        assertTrue(install.stopWatching("gone") is Reply.Ok)
    }

    @Test fun `deleting everything is only believed when the server has done it`() = runBlocking<Unit> {
        val install = install()
        install.watch(moment)
        broken = true
        assertTrue((install.forget() as Reply.Failed).error is ApiError.Refused)
        assertTrue("needed to try again", file.exists())
        broken = false
        assertTrue(install.forget() is Reply.Ok)
        assertFalse(file.exists())
        assertEquals(emptyList<String>(), alive)
    }

    @Test fun `a save that is under way while everything is deleted leaves nothing behind`() = runBlocking<Unit> {
        val install = install()
        install.watch(moment)
        // The server gets to the save only after the deletion, unless that is not coming.
        val (saving, deleted) = CountDownLatch(1) to CountDownLatch(1)
        val usual = server.dispatcher
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                if (request.method == "POST" && saving.count > 0) {
                    saving.countDown()
                    deleted.await(500, TimeUnit.MILLISECONDS)
                }
                return usual.dispatch(request).also { if (request.method == "DELETE") deleted.countDown() }
            }
        }
        val save = async(Dispatchers.IO) { install.watch(moment) }
        withContext(Dispatchers.IO) { saving.await() }
        assertTrue(install.forget() is Reply.Ok)
        save.await()
        assertEquals("$sent", emptyList<String>(), alive)
        assertFalse(file.exists())
    }

    @Test fun `when no install can be made the reason comes back`() = runBlocking<Unit> {
        broken = true
        assertTrue((install().watch(moment) as Reply.Failed).error is ApiError.Refused)
        assertEquals(listOf("POST installs"), sent)
    }

    @Test fun `names belong to a place and time, and old ones go`() = runBlocking<Unit> {
        val labels = MomentLabels(File(folder.root, "labels.json"))
        labels.name(moment, MomentLabel("Barbecue", place = null))
        labels.name(moment, MomentLabel("Indoor barbecue", place = null))
        assertEquals(mapOf(moment to MomentLabel("Indoor barbecue", place = null)), labels.all.first())
        val fromServer = decodeOrNull(Moment.serializer(), fixture("moment"))!!
        labels.name(fromServer.asked, MomentLabel("Hangover walk", place = null))
        assertEquals("Hangover walk", labels.all.first()[fromServer.asked]?.name)
        labels.tidy(before = FIXTURE_NOW + 3.days)
        assertEquals(setOf(fromServer.asked), labels.all.first().keys)
        labels.forget()
        assertEquals(emptyMap<NewMoment, MomentLabel>(), labels.all.first())
    }
}
