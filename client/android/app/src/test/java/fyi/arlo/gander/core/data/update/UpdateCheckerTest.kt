package fyi.arlo.gander.core.data.update

import fyi.arlo.gander.core.data.update.UpdateDownloader.Companion.toHex
import fyi.arlo.gander.core.data.update.UpdateVectors.bytes
import fyi.arlo.gander.core.net.TestHosts
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.security.MessageDigest
import java.util.concurrent.CopyOnWriteArrayList

/** The checker and downloader against a scripted "GitHub" on loopback, with the signed test vectors. */
class UpdateCheckerTest {
    @get:Rule val temp = TemporaryFolder()

    private var manifest = "manifest.json"
    private var signature = "manifest.json.sig"
    private var apk: ByteArray = ByteArray(0)
    private val requests = CopyOnWriteArrayList<RecordedRequest>()

    private val server = MockWebServer().apply {
        dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                requests += request
                val path = request.url.encodedPath
                return when {
                    path == "/latest" -> MockResponse.Builder().body(releaseJson()).build()
                    path.endsWith("/gander-manifest.json") -> MockResponse.Builder().body(Buffer().write(bytes(manifest))).build()
                    path.endsWith("/gander-manifest.json.sig") -> MockResponse.Builder().body(Buffer().write(bytes(signature))).build()
                    path.endsWith(".apk") -> MockResponse.Builder().body(Buffer().write(apk)).build()
                    else -> MockResponse.Builder().code(404).build()
                }
            }
        }
        start(TestHosts.LOOPBACK, 0)
    }

    private fun releaseJson(): String {
        fun asset(name: String) = """{"name":"$name","browser_download_url":"${server.url("/dl/$name")}","size":1}"""
        return """{"tag_name":"v0.3.0","draft":false,"prerelease":false,"assets":[""" +
            listOf("gander-manifest.json", "gander-manifest.json.sig", "gander-android-0.3.0.apk").joinToString(",") { asset(it) } +
            "]}"
    }

    private val client = UpdateSources.client("0.2.0") { true }
    private val store = InMemoryUpdateState()

    private fun checker(verifier: ManifestVerifier = UpdateVectors.testVerifier, running: String = "0.2.0") = UpdateChecker(
        client = client,
        verifier = verifier,
        running = SemVer.parse(running)!!,
        store = store,
        latestUrl = server.url("/latest"),
        assetPolicy = { true },
        clock = { 42L },
    )

    @After
    fun tearDown() {
        server.close()
    }

    @Test
    fun aNewerSignedReleaseIsOfferedAndRemembered() = runTest {
        val result = checker().check()
        assertTrue(result.toString(), result is CheckResult.Available)
        val offer = (result as CheckResult.Available).offer
        assertEquals("0.3.0", offer.version)
        assertEquals(300, offer.versionCode)
        assertTrue(offer.apkUrl.endsWith("/dl/gander-android-0.3.0.apk"))
        val state = store.state.first()
        assertEquals("0.3.0", state.highestSeen)
        assertEquals(offer, state.offer)
        assertEquals(42L, state.lastCheckMillis)
        // Nothing identifying: our User-Agent and no cookies or tokens.
        for (r in requests) {
            assertEquals("Gander-Updater/0.2.0", r.headers["User-Agent"])
            assertNull(r.headers["Cookie"])
            assertNull(r.headers["Authorization"])
        }
    }

    @Test
    fun aManifestSignedByAnotherKeyIsIgnored() = runTest {
        val result = checker(verifier = UpdateVectors.otherVerifier).check()
        assertEquals(CheckResult.Failed(CheckFailure.BAD_SIGNATURE), result)
        assertNull(store.state.first().highestSeen)
        assertNull(store.state.first().offer)
    }

    @Test
    fun aSwappedSignatureIsIgnored() = runTest {
        signature = "manifest-no-android.json.sig"
        assertEquals(CheckResult.Failed(CheckFailure.BAD_SIGNATURE), checker().check())
    }

    @Test
    fun anOlderManifestThanOneSeenIsARollback() = runTest {
        store.recordSeen(SemVer(0, 5, 0))
        assertEquals(CheckResult.Rollback, checker().check())
        assertEquals("0.5.0", store.state.first().highestSeen)
        assertNull(store.state.first().offer)
    }

    @Test
    fun theRunningVersionIsNotOfferedAgain() = runTest {
        assertEquals(CheckResult.UpToDate, checker(running = "0.3.0").check())
    }

    @Test
    fun aReleaseWithoutAndroidIsUpToDateAndClearsAnOldOffer() = runTest {
        checker().check()
        manifest = "manifest-no-android.json"
        signature = "manifest-no-android.json.sig"
        assertEquals(CheckResult.UpToDate, checker().check())
        assertNull(store.state.first().offer)
    }

    @Test
    fun otherSchemaIsBadManifest() = runTest {
        manifest = "manifest-schema2.json"
        signature = "manifest-schema2.json.sig"
        assertEquals(CheckResult.Failed(CheckFailure.BAD_MANIFEST), checker().check())
    }

    @Test
    fun aRedirectOutsideTheAllowlistIsRefused() = runTest {
        // The production policy refuses this loopback server outright.
        val strict = UpdateChecker(
            client = UpdateSources.client("0.2.0"),
            verifier = UpdateVectors.testVerifier,
            running = SemVer(0, 2, 0),
            store = store,
            latestUrl = server.url("/latest"),
        )
        assertEquals(CheckResult.Failed(CheckFailure.NETWORK), strict.check())
        assertTrue(requests.isEmpty())
    }

    @Test
    fun theDownloadIsCheckedAgainstTheManifest() = runTest {
        apk = ByteArray(10_000) { it.toByte() }
        val good = UpdateOffer(
            version = "0.3.0",
            versionCode = 300,
            notes = "",
            apkUrl = server.url("/dl/gander-android-0.3.0.apk").toString(),
            size = apk.size.toLong(),
            sha256 = MessageDigest.getInstance("SHA-256").digest(apk).toHex(),
            signerSha256 = "b".repeat(64),
        )
        val dir = temp.newFolder("updates")
        val downloader = UpdateDownloader(client, dir) { true }
        val file = downloader.download(good)
        assertTrue(file.readBytes().contentEquals(apk))

        for (bad in listOf(good.copy(sha256 = "0".repeat(64)), good.copy(size = 9_999), good.copy(size = 10_001))) {
            assertThrows(UpdateMismatchException::class.java) {
                kotlinx.coroutines.runBlocking { UpdateDownloader(client, dir) { true }.download(bad.copy(versionCode = 301)) }
            }
            assertTrue(dir.listFiles().orEmpty().isEmpty())
        }

        // A link outside the release downloads is never fetched.
        val before = requests.size
        assertThrows(java.io.IOException::class.java) {
            kotlinx.coroutines.runBlocking { UpdateDownloader(client, dir).download(good) }
        }
        assertEquals(before, requests.size)
        assertFalse(dir.listFiles().orEmpty().any { it.name.endsWith(".apk") })
    }
}
