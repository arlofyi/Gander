package fyi.arlo.gander.core.data.update

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.IOException
import java.security.MessageDigest

/** The downloaded APK did not match the signed manifest; the file is already deleted. */
class UpdateMismatchException(message: String) : IOException(message)

/**
 * Downloads an [UpdateOffer]'s APK into [dir] (`cacheDir/updates/`, private to the app) and
 * checks size and SHA-256 against the signed manifest before anything else may look at it
 * (spec, "Download, then check"). A file already there with the right digest is reused.
 */
class UpdateDownloader(
    private val client: OkHttpClient,
    private val dir: File,
    private val assetPolicy: (HttpUrl) -> Boolean = UpdateSources::isReleaseAsset,
) {
    suspend fun download(offer: UpdateOffer, onProgress: (Long) -> Unit = {}): File = withContext(Dispatchers.IO) {
        val url = offer.apkUrl.toHttpUrlOrNull()?.takeIf(assetPolicy) ?: throw IOException("asset link not allowed")
        dir.mkdirs()
        val target = File(dir, "gander-${offer.versionCode}.apk")
        if (target.isFile && target.length() == offer.size && sha256(target) == offer.sha256) return@withContext target
        // Older downloads go: only one update is ever kept.
        dir.listFiles()?.forEach { it.delete() }

        val part = File(dir, "${target.name}.part")
        try {
            client.newCall(Request.Builder().url(url).build()).execute().use { response ->
                if (response.code != 200) throw IOException("HTTP ${response.code}")
                val digest = MessageDigest.getInstance("SHA-256")
                var total = 0L
                response.body.byteStream().use { input ->
                    part.outputStream().use { output ->
                        val buffer = ByteArray(64 * 1024)
                        while (true) {
                            ensureActive()
                            val n = input.read(buffer)
                            if (n < 0) break
                            total += n
                            if (total > offer.size) throw UpdateMismatchException("larger than the manifest says")
                            digest.update(buffer, 0, n)
                            output.write(buffer, 0, n)
                            onProgress(total)
                        }
                        output.fd.sync()
                    }
                }
                if (total != offer.size) throw UpdateMismatchException("size differs from the manifest")
                if (digest.digest().toHex() != offer.sha256) throw UpdateMismatchException("SHA-256 differs from the manifest")
            }
            if (!part.renameTo(target)) throw IOException("rename failed")
            target
        } catch (e: Throwable) {
            part.delete()
            target.delete()
            throw e
        }
    }

    /** Deletes every downloaded update (after an install, or when the offer goes away). */
    fun clear() {
        dir.listFiles()?.forEach { it.delete() }
    }

    companion object {
        fun sha256(file: File): String {
            val digest = MessageDigest.getInstance("SHA-256")
            file.inputStream().use { input ->
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    val n = input.read(buffer)
                    if (n < 0) break
                    digest.update(buffer, 0, n)
                }
            }
            return digest.digest().toHex()
        }

        private const val HEX = "0123456789abcdef"

        fun ByteArray.toHex(): String = buildString(size * 2) {
            for (b in this@toHex) {
                val v = b.toInt() and 0xff
                append(HEX[v ushr 4])
                append(HEX[v and 0x0f])
            }
        }
    }
}

/**
 * The signing-certificate rule (spec, "Android install step"): the APK has exactly one signer,
 * it is the one the manifest names, and it is the running app's own.
 */
object SignerPolicy {
    fun accept(apkSigners: Set<String>, ownSigners: Set<String>, manifestSigner: String): Boolean {
        val signer = apkSigners.singleOrNull()?.lowercase() ?: return false
        return signer == manifestSigner.lowercase() && ownSigners.map { it.lowercase() }.contains(signer)
    }
}
