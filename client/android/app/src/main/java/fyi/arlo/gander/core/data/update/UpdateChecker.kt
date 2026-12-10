package fyi.arlo.gander.core.data.update

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException

/** What a check found. */
sealed interface CheckResult {
    /** This app is the newest (or the release has no Android build). */
    data object UpToDate : CheckResult

    /** The signed manifest is older than one already seen: ignored (spec, "no rollback"). */
    data object Rollback : CheckResult

    data class Available(val offer: UpdateOffer) : CheckResult

    data class Failed(val reason: CheckFailure) : CheckResult
}

enum class CheckFailure {
    /** No connection, timeout, an HTTP error, a redirect to a place not allowed. */
    NETWORK,

    /** The latest release has no manifest or signature asset. */
    NO_MANIFEST,

    /** The signature does not verify with any compiled-in key. */
    BAD_SIGNATURE,

    /** Signed, but not a manifest this app can use. */
    BAD_MANIFEST,
}

/** The pure part of a check: given a verified manifest, what to offer (spec, "Only newer"). */
object UpdatePolicy {
    sealed interface Decision {
        data object None : Decision
        data object Rollback : Decision
        data class Offer(val component: AndroidComponent, val version: SemVer) : Decision
    }

    fun decide(manifest: UpdateManifest, running: SemVer, highestSeen: SemVer?): Decision {
        if (highestSeen != null && manifest.version < highestSeen) return Decision.Rollback
        if (manifest.version.isPreRelease) return Decision.None
        val android = manifest.android ?: return Decision.None
        val version = SemVer.parse(android.version) ?: return Decision.None
        if (version.isPreRelease || version <= running) return Decision.None
        return Decision.Offer(android, version)
    }
}

/**
 * One update check against GitHub (self-update spec, "Manifest"): the latest release, its
 * `gander-manifest.json` and `.sig`, the signature verified over the raw bytes **before** the JSON
 * is parsed, then [UpdatePolicy]. A verified manifest raises the stored highest version; the
 * result replaces the stored offer. Nothing about the phone is sent.
 *
 * [assetPolicy] limits the links taken from the release JSON (tests serve from localhost).
 */
class UpdateChecker(
    private val client: OkHttpClient,
    private val verifier: ManifestVerifier,
    private val running: SemVer,
    private val store: UpdateStateStore,
    private val latestUrl: HttpUrl = UpdateSources.latestReleaseUrl,
    private val assetPolicy: (HttpUrl) -> Boolean = UpdateSources::isReleaseAsset,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    suspend fun check(): CheckResult = withContext(Dispatchers.IO) {
        val release = try {
            json.decodeFromString(Release.serializer(), get(latestUrl, MAX_RELEASE_JSON).decodeToString())
        } catch (e: IOException) {
            return@withContext CheckResult.Failed(CheckFailure.NETWORK)
        } catch (e: Exception) {
            return@withContext CheckResult.Failed(CheckFailure.NO_MANIFEST)
        }
        if (release.draft || release.prerelease) return@withContext done(CheckResult.UpToDate)
        val manifestUrl = release.assetUrl(UpdateSources.MANIFEST_ASSET)
        val signatureUrl = release.assetUrl(UpdateSources.SIGNATURE_ASSET)
        if (manifestUrl == null || signatureUrl == null) return@withContext CheckResult.Failed(CheckFailure.NO_MANIFEST)

        val (manifestBytes, signature) = try {
            get(manifestUrl, MAX_MANIFEST) to get(signatureUrl, MAX_SIGNATURE)
        } catch (e: IOException) {
            return@withContext CheckResult.Failed(CheckFailure.NETWORK)
        }
        if (!verifier.verify(manifestBytes, signature)) return@withContext CheckResult.Failed(CheckFailure.BAD_SIGNATURE)
        val manifest = try {
            ManifestParser.parse(manifestBytes)
        } catch (e: ManifestException) {
            return@withContext CheckResult.Failed(CheckFailure.BAD_MANIFEST)
        }

        val state = store.current()
        when (val decision = UpdatePolicy.decide(manifest, running, state.highestSeen?.let(SemVer::parse))) {
            UpdatePolicy.Decision.Rollback -> done(CheckResult.Rollback)
            UpdatePolicy.Decision.None -> {
                store.recordSeen(manifest.version)
                store.setOffer(null)
                done(CheckResult.UpToDate)
            }
            is UpdatePolicy.Decision.Offer -> {
                store.recordSeen(manifest.version)
                val apkUrl = release.assetUrl(decision.component.asset)
                    ?: return@withContext CheckResult.Failed(CheckFailure.BAD_MANIFEST)
                val offer = UpdateOffer(
                    version = decision.version.toString(),
                    versionCode = decision.component.versionCode,
                    notes = manifest.notes,
                    apkUrl = apkUrl.toString(),
                    size = decision.component.size,
                    sha256 = decision.component.sha256,
                    signerSha256 = decision.component.signerSha256,
                )
                store.setOffer(offer)
                done(CheckResult.Available(offer))
            }
        }
    }

    private suspend fun done(result: CheckResult): CheckResult {
        store.setLastCheck(clock())
        return result
    }

    private fun Release.assetUrl(name: String): HttpUrl? =
        assets.firstOrNull { it.name == name }?.url?.toHttpUrlOrNull()?.takeIf(assetPolicy)

    /** GET with a size cap; anything but 200 is a network failure. */
    private fun get(url: HttpUrl, limit: Long): ByteArray {
        val request = Request.Builder().url(url).header("Accept", ACCEPT).build()
        client.newCall(request).execute().use { response ->
            if (response.code != 200) throw IOException("HTTP ${response.code}")
            val body = response.body
            if (body.contentLength() > limit) throw IOException("too large")
            val bytes = body.source().use { source ->
                source.request(limit + 1)
                source.buffer.let { buf -> if (buf.size > limit) throw IOException("too large") }
                source.readByteArray()
            }
            return bytes
        }
    }

    @Serializable
    private data class Release(
        val draft: Boolean = false,
        val prerelease: Boolean = false,
        val assets: List<Asset> = emptyList(),
    )

    @Serializable
    private data class Asset(val name: String = "", @SerialName("browser_download_url") val url: String = "")

    private companion object {
        const val ACCEPT = "application/vnd.github+json, application/octet-stream;q=0.9, */*;q=0.1"
        const val MAX_RELEASE_JSON = 1L shl 20
        const val MAX_MANIFEST = 256L shl 10
        const val MAX_SIGNATURE = 1024L
        val json = Json { ignoreUnknownKeys = true }
    }
}
