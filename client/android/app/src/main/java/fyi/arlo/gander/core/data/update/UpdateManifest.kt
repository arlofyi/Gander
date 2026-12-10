package fyi.arlo.gander.core.data.update

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject

/** A manifest that was signed correctly but cannot be used (wrong schema, malformed fields). */
class ManifestException(message: String) : Exception(message)

/** The release's Android build, as the signed manifest describes it. */
@Serializable
data class AndroidComponent(
    val version: String,
    @SerialName("version_code") val versionCode: Int,
    val asset: String,
    val size: Long,
    val sha256: String,
    @SerialName("signer_sha256") val signerSha256: String,
)

/** The parts of `gander-manifest.json` the phone uses (self-update spec, "Manifest"). */
data class UpdateManifest(
    val version: SemVer,
    val tag: String,
    val notes: String,
    /** Null: the release has no Android build ("no update for me"). */
    val android: AndroidComponent?,
)

/**
 * Parses manifest bytes **that were already verified** ([ManifestVerifier]). Schema must be 1,
 * unknown fields and components are ignored, a missing `android` component is allowed, and a
 * present one must be complete and consistent (hex digests, a plain `.apk` asset name, the
 * version code derived from the version).
 */
object ManifestParser {
    const val SCHEMA = 1
    const val MAX_NOTES = 2000
    const val ANDROID = "android"

    private val json = Json { ignoreUnknownKeys = true }
    private val HEX64 = Regex("^[0-9a-fA-F]{64}$")
    private val ASSET = Regex("^[A-Za-z0-9._-]{1,128}\\.apk$")

    @Serializable
    private data class Raw(
        val schema: Int,
        val version: String,
        val tag: String = "",
        val notes: String = "",
        val components: Map<String, JsonObject> = emptyMap(),
    )

    fun parse(bytes: ByteArray): UpdateManifest {
        val raw = try {
            json.decodeFromString(Raw.serializer(), bytes.decodeToString(throwOnInvalidSequence = true))
        } catch (e: Exception) {
            throw ManifestException("manifest is not valid JSON: ${e.javaClass.simpleName}")
        }
        if (raw.schema != SCHEMA) throw ManifestException("unsupported schema ${raw.schema}")
        val version = SemVer.parse(raw.version) ?: throw ManifestException("bad version")
        val android = raw.components[ANDROID]?.let { obj ->
            val component = try {
                json.decodeFromJsonElement(AndroidComponent.serializer(), obj)
            } catch (e: Exception) {
                throw ManifestException("android component incomplete: ${e.javaClass.simpleName}")
            }
            validate(component)
        }
        return UpdateManifest(version = version, tag = raw.tag, notes = raw.notes.take(MAX_NOTES), android = android)
    }

    private fun validate(c: AndroidComponent): AndroidComponent {
        val version = SemVer.parse(c.version) ?: throw ManifestException("android: bad version")
        if (c.versionCode != version.versionCode) throw ManifestException("android: version_code does not match version")
        if (c.size <= 0) throw ManifestException("android: bad size")
        if (!HEX64.matches(c.sha256)) throw ManifestException("android: bad sha256")
        if (!HEX64.matches(c.signerSha256)) throw ManifestException("android: bad signer_sha256")
        if (!ASSET.matches(c.asset)) throw ManifestException("android: bad asset name")
        return c.copy(sha256 = c.sha256.lowercase(), signerSha256 = c.signerSha256.lowercase())
    }
}
