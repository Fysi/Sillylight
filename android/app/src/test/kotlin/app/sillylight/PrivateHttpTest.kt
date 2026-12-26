package app.sillylight

import android.net.DnsResolver
import android.net.Network
import android.os.CancellationSignal
import android.security.NetworkSecurityPolicy
import java.util.concurrent.Executor
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.Dns
import okhttp3.Request
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements

/** The hiding itself needs a real phone and a real server. Here: nobody is worse off without them. */
@RunWith(RobolectricTestRunner::class)
@Config(shadows = [NameServer::class, UsualPolicy::class])
class PrivateHttpTest {
    private val server = MockWebServer()

    @Before fun start() {
        NameServer.asked.clear()
        server.enqueue(MockResponse(body = "dry"))
        server.start()
    }

    @After fun stop() = server.close()

    private fun ask() = privateHttpClient().newCall(Request.Builder().url(server.url("/")).build()).execute().use { it.body.string() }

    @Test fun `a server without such a record still answers`() {
        NameServer.reply = { it.onAnswer(NO_RECORDS, 0) }
        assertEquals("dry", ask())
        assertEquals("HTTPS, the record that has the key", listOf(65), NameServer.asked)
    }

    @Test fun `so does one whose name server knows no such question`() {
        NameServer.reply = { it.onAnswer(REFUSED, 5) }
        assertEquals("dry", ask())
        assertEquals(listOf(65), NameServer.asked)
    }

    @Test @Config(sdk = [31, 36]) fun `nothing changes before Android 17`() {
        assertSame(Dns.SYSTEM, privateHttpClient().dns)
        assertEquals("dry", ask())
        assertTrue(NameServer.asked.isEmpty())
    }

    private companion object {
        /** DNS replies as RFC 1035 has them: a number, what kind of reply it is, and four counts that are zero. */
        val NO_RECORDS = byteArrayOf(0, 0, 0x81.toByte(), 0x80.toByte(), 0, 0, 0, 0, 0, 0, 0, 0)
        val REFUSED = byteArrayOf(0, 0, 0x81.toByte(), 0x85.toByte(), 0, 0, 0, 0, 0, 0, 0, 0)
    }
}

@Implements(DnsResolver::class)
class NameServer {
    @Implementation
    fun rawQuery(network: Network?, name: String, nsClass: Int, type: Int, flags: Int, executor: Executor, cancel: CancellationSignal?, callback: DnsResolver.Callback<ByteArray>) {
        asked += type
        executor.execute { reply(callback) }
    }

    companion object {
        val asked = mutableListOf<Int>()
        var reply: (DnsResolver.Callback<ByteArray>) -> Unit = {}
    }
}

/** Android sets this up as it starts an app that targets 37. Robolectric does not. */
@Implements(NetworkSecurityPolicy::class)
class UsualPolicy {
    @Implementation fun getDomainEncryptionMode(@Suppress("UNUSED_PARAMETER") name: String) = NetworkSecurityPolicy.DOMAIN_ENCRYPTION_MODE_ENABLED
}
