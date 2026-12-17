package fyi.arlo.gander.core.net

import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.tls.HeldCertificate
import org.junit.After
import org.junit.Before
import org.junit.Test
import java.util.concurrent.TimeUnit

/** TEMPORARY diagnosis (not committed): the real CODE listing through the app's own API code. */
class TmpCodeListingTest {
    private lateinit var host: HeldCertificate
    private lateinit var server: MockWebServer
    private val body = javaClass.classLoader!!.getResource("code-listing-tmp.json")!!.readText()

    @Before
    fun setUp() {
        host = TestHosts.selfSigned()
        server = TestHosts.httpsServer(host)
    }

    @After
    fun tearDown() = server.close()

    private fun run(label: String, response: MockResponse) = runBlocking {
        server.enqueue(response)
        val api = GanderApi(TestHosts.clients(server, TestHosts.pinOf(host), BearerToken("tok")))
        val t0 = System.nanoTime()
        try {
            val r = api.list("shr_t", "WORK/CODE Backup/CODE", limit = 100, sort = "name", order = "asc")
            println("DIAG $label OK in ${(System.nanoTime() - t0) / 1_000_000} ms: $r".take(300))
        } catch (e: Throwable) {
            println("DIAG $label FAILED in ${(System.nanoTime() - t0) / 1_000_000} ms: $e cause=${e.cause}")
            e.printStackTrace(System.out)
        }
    }

    @Test
    fun fast() = run(
        "fast",
        MockResponse.Builder().code(200).setHeader("Content-Type", "application/json").body(body).build(),
    )

    @Test
    fun slowLink() = run(
        "slow",
        MockResponse.Builder().code(200).setHeader("Content-Type", "application/json").body(body)
            .throttleBody(1228, 300, TimeUnit.MILLISECONDS).build(),
    )
}
