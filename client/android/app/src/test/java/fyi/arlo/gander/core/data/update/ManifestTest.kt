package fyi.arlo.gander.core.data.update

import fyi.arlo.gander.core.data.update.UpdateVectors.bytes
import fyi.arlo.gander.core.data.update.UpdateVectors.text
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class ManifestVerifierTest {
    @Test
    fun validSignatureVerifies() {
        assertTrue(UpdateVectors.testVerifier.verify(bytes("manifest.json"), bytes("manifest.json.sig")))
    }

    @Test
    fun wrongKeyIsRefused() {
        assertFalse(UpdateVectors.otherVerifier.verify(bytes("manifest.json"), bytes("manifest.json.sig")))
    }

    @Test
    fun tamperedManifestIsRefused() {
        val data = bytes("manifest.json")
        val text = data.decodeToString().replace("\"version\": \"0.3.0\"", "\"version\": \"9.3.0\"")
        assertFalse(UpdateVectors.testVerifier.verify(text.encodeToByteArray(), bytes("manifest.json.sig")))
        // One flipped byte anywhere, including whitespace, breaks it too.
        val flipped = data.copyOf().also { it[it.size - 2] = (it[it.size - 2].toInt() xor 1).toByte() }
        assertFalse(UpdateVectors.testVerifier.verify(flipped, bytes("manifest.json.sig")))
    }

    @Test
    fun tamperedOrEmptySignatureIsRefused() {
        val sig = bytes("manifest.json.sig").also { it[10] = (it[10].toInt() xor 0x40).toByte() }
        assertFalse(UpdateVectors.testVerifier.verify(bytes("manifest.json"), sig))
        assertFalse(UpdateVectors.testVerifier.verify(bytes("manifest.json"), ByteArray(0)))
        assertFalse(UpdateVectors.testVerifier.verify(bytes("manifest.json"), ByteArray(4096)))
    }

    @Test
    fun anyCompiledInKeyMaySign() {
        val both = ManifestVerifier.fromBase64List(
            listOf("other-key.pub.pem", "test-key.pub.pem").joinToString(",") { name ->
                text(name).lines().filter { it.isNotBlank() && !it.startsWith("-----") }.joinToString("")
            },
        )
        assertTrue(both.verify(bytes("manifest.json"), bytes("manifest.json.sig")))
    }

    @Test
    fun theRealReleaseKeyParses() {
        // The key compiled into BuildConfig.UPDATE_KEYS, read here from the same tracked file.
        val pem = File(requireNotNull(System.getProperty("gander.updateKeyPem"))).readText()
        val verifier = ManifestVerifier.fromPem(pem)
        assertFalse(verifier.verify(bytes("manifest.json"), bytes("manifest.json.sig")))
    }
}

class ManifestParserTest {
    @Test
    fun parsesAndIgnoresUnknownFieldsAndComponents() {
        val manifest = ManifestParser.parse(bytes("manifest.json"))
        assertEquals(SemVer(0, 3, 0), manifest.version)
        assertEquals("v0.3.0", manifest.tag)
        val android = assertNotNullAndGet(manifest.android)
        assertEquals(300, android.versionCode)
        assertEquals("gander-android-0.3.0.apk", android.asset)
        assertEquals(21_000_000L, android.size)
        assertEquals("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef", android.sha256)
    }

    @Test
    fun missingAndroidComponentMeansNoUpdate() {
        assertNull(ManifestParser.parse(bytes("manifest-no-android.json")).android)
    }

    @Test
    fun otherSchemaIsRefused() {
        assertThrows(ManifestException::class.java) { ManifestParser.parse(bytes("manifest-schema2.json")) }
    }

    @Test
    fun malformedAndroidComponentIsRefused() {
        val base = """{"version":"0.3.0","version_code":300,"asset":"gander-android-0.3.0.apk","size":5,""" +
            """"sha256":"${"a".repeat(64)}","signer_sha256":"${"b".repeat(64)}"}"""
        fun manifest(android: String) =
            """{"schema":1,"version":"0.3.0","components":{"android":$android}}""".encodeToByteArray()
        assertNotNull(ManifestParser.parse(manifest(base)).android)
        val bad = listOf(
            base.replace(""""size":5,""", ""), // missing field
            base.replace("\"version_code\":300", "\"version_code\":301"),
            base.replace("\"a".plus("a".repeat(63)), "\"z" + "a".repeat(63)),
            base.replace("gander-android-0.3.0.apk", "../evil.apk"),
            base.replace("gander-android-0.3.0.apk", "gander.exe"),
            base.replace("\"size\":5", "\"size\":0"),
        )
        for (android in bad) {
            assertThrows(android, ManifestException::class.java) { ManifestParser.parse(manifest(android)) }
        }
        assertThrows(ManifestException::class.java) { ManifestParser.parse("not json".encodeToByteArray()) }
    }

    @Test
    fun notesAreCapped() {
        val notes = "x".repeat(5000)
        val m = ManifestParser.parse("""{"schema":1,"version":"1.0.0","notes":"$notes"}""".encodeToByteArray())
        assertEquals(ManifestParser.MAX_NOTES, m.notes.length)
    }

    private fun <T> assertNotNullAndGet(value: T?): T {
        assertNotNull(value)
        return value!!
    }
}

class SemVerTest {
    @Test
    fun parses() {
        assertEquals(SemVer(1, 2, 3), SemVer.parse("1.2.3"))
        assertEquals(SemVer(1, 2, 3), SemVer.parse("v1.2.3"))
        assertEquals(SemVer(1, 2, 3, "rc.1"), SemVer.parse("1.2.3-rc.1+build.7"))
        for (bad in listOf("", "1.2", "1.2.3.4", "01.2.3", "1.2.x", "-1.2.3", "1.2.3-")) assertNull(bad, SemVer.parse(bad))
    }

    @Test
    fun compares() {
        val ordered = listOf("0.1.0", "0.1.1", "0.2.0-alpha", "0.2.0-alpha.1", "0.2.0-beta", "0.2.0-rc.1", "0.2.0", "0.10.0", "1.0.0")
            .map { requireNotNull(SemVer.parse(it)) }
        assertEquals(ordered, ordered.shuffled(java.util.Random(7)).sorted())
        assertTrue(SemVer.parse("0.2.0+a")!!.compareTo(SemVer.parse("0.2.0+b")!!) == 0)
    }

    @Test
    fun versionCodeScheme() {
        assertEquals(200, SemVer(0, 2, 0).versionCode)
        assertEquals(10203, SemVer(1, 2, 3).versionCode)
    }
}

class UpdatePolicyTest {
    private val running = SemVer(0, 2, 0)
    private fun manifest(version: String, android: String? = version) = UpdateManifest(
        version = SemVer.parse(version)!!,
        tag = "v$version",
        notes = "",
        android = android?.let {
            AndroidComponent(it, SemVer.parse(it)!!.versionCode, "a.apk", 1, "a".repeat(64), "b".repeat(64))
        },
    )

    @Test
    fun onlyNewerIsOffered() {
        assertTrue(UpdatePolicy.decide(manifest("0.3.0"), running, null) is UpdatePolicy.Decision.Offer)
        assertEquals(UpdatePolicy.Decision.None, UpdatePolicy.decide(manifest("0.2.0"), running, null))
        assertEquals(UpdatePolicy.Decision.None, UpdatePolicy.decide(manifest("0.1.9"), running, null))
    }

    @Test
    fun preReleasesAreNeverOffered() {
        assertEquals(UpdatePolicy.Decision.None, UpdatePolicy.decide(manifest("0.3.0-rc.1"), running, null))
        assertEquals(UpdatePolicy.Decision.None, UpdatePolicy.decide(manifest("0.3.0", "0.3.0-rc.1"), running, null))
    }

    @Test
    fun missingComponentIsNoUpdate() {
        assertEquals(UpdatePolicy.Decision.None, UpdatePolicy.decide(manifest("0.3.0", null), running, null))
    }

    @Test
    fun olderThanHighestSeenIsRollback() {
        assertEquals(UpdatePolicy.Decision.Rollback, UpdatePolicy.decide(manifest("0.3.0"), running, SemVer(0, 4, 0)))
        assertTrue(UpdatePolicy.decide(manifest("0.4.0"), running, SemVer(0, 4, 0)) is UpdatePolicy.Decision.Offer)
    }
}

class UpdateSourcesTest {
    @Test
    fun hostAllowlist() {
        val allowed = listOf(
            "https://api.github.com/repos/arlofyi/Gander/releases/latest",
            "https://github.com/arlofyi/Gander/releases/download/v0.2.0/gander-manifest.json",
            "https://objects.githubusercontent.com/github-production-release-asset/1",
            "https://release-assets.githubusercontent.com/x",
        )
        val refused = listOf(
            "http://api.github.com/repos/arlofyi/Gander/releases/latest",
            "https://api.github.com:8443/x",
            "https://evil.com/x",
            "https://github.com.evil.com/x",
            "https://githubusercontent.com/x",
            "https://githubusercontent.com.evil.org/x",
            "https://evilgithubusercontent.com/x",
            "https://gist.github.com/x",
        )
        for (u in allowed) assertTrue(u, UpdateSources.isAllowed(u.toHttpUrl()))
        for (u in refused) assertFalse(u, UpdateSources.isAllowed(u.toHttpUrl()))
    }

    @Test
    fun releaseAssetsComeFromThisRepository() {
        assertTrue(UpdateSources.isReleaseAsset("https://github.com/arlofyi/Gander/releases/download/v0.2.0/a.apk".toHttpUrl()))
        assertFalse(UpdateSources.isReleaseAsset("https://github.com/someone/Gander/releases/download/v0.2.0/a.apk".toHttpUrl()))
        assertFalse(UpdateSources.isReleaseAsset("https://objects.githubusercontent.com/a.apk".toHttpUrl()))
    }
}

class SignerPolicyTest {
    private val a = "a".repeat(64)
    private val b = "b".repeat(64)

    @Test
    fun signerMustMatchManifestAndOwnApp() {
        assertTrue(SignerPolicy.accept(setOf(a), setOf(a), a))
        assertTrue(SignerPolicy.accept(setOf(a), setOf(a), a.uppercase()))
        assertFalse(SignerPolicy.accept(setOf(a), setOf(b), a)) // not this app's key
        assertFalse(SignerPolicy.accept(setOf(a), setOf(a), b)) // not the manifest's
        assertFalse(SignerPolicy.accept(emptySet(), setOf(a), a))
        assertFalse(SignerPolicy.accept(setOf(a, b), setOf(a, b), a)) // several signers
    }
}
