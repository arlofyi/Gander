package fyi.arlo.gander.core.data.update

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.content.pm.Signature
import androidx.core.net.toUri
import android.os.Build
import android.provider.Settings
import fyi.arlo.gander.core.data.update.UpdateDownloader.Companion.toHex
import fyi.arlo.gander.ui.update.UpdateInstallReceiver
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.security.MessageDigest

/**
 * Hands a downloaded, digest-checked APK to the system installer (self-update spec, "Android
 * install step"): the APK's signing certificate must equal the manifest's `signer_sha256` and the
 * running app's own certificate ([SignerPolicy]), Gander must be allowed to install apps, then a
 * `PackageInstaller` session is committed and [UpdateInstallReceiver] follows its status.
 */
class ApkInstaller(private val context: Context) {

    enum class Outcome {
        /** The system's confirmation dialog takes over (status arrives in [UpdateInstallReceiver]). */
        STARTED,

        /** Gander may not install apps yet: the system page to allow it was opened. */
        NEEDS_PERMISSION,

        /** The APK is not signed by the release key this app was signed with. */
        WRONG_SIGNER,
    }

    fun canInstall(): Boolean = context.packageManager.canRequestPackageInstalls()

    /** The "Install unknown apps" page for Gander. */
    fun permissionIntent(): Intent =
        Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, "package:${context.packageName}".toUri())
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    suspend fun install(apk: File, offer: UpdateOffer): Outcome = withContext(Dispatchers.IO) {
        val pm = context.packageManager
        val apkSigners = signers(pm.archiveInfo(apk.absolutePath))
        val ownSigners = signers(pm.ownInfo(context.packageName))
        if (!SignerPolicy.accept(apkSigners, ownSigners, offer.signerSha256)) {
            apk.delete()
            return@withContext Outcome.WRONG_SIGNER
        }
        if (!canInstall()) {
            context.startActivity(permissionIntent())
            return@withContext Outcome.NEEDS_PERMISSION
        }

        val installer = pm.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(context.packageName)
            setSize(apk.length())
        }
        val sessionId = installer.createSession(params)
        try {
            installer.openSession(sessionId).use { session ->
                session.openWrite("gander.apk", 0, apk.length()).use { out ->
                    apk.inputStream().use { it.copyTo(out, 64 * 1024) }
                    session.fsync(out)
                }
                val intent = Intent(context, UpdateInstallReceiver::class.java).setPackage(context.packageName)
                // Mutable: the system adds the status extras to this intent.
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
                val pending = PendingIntent.getBroadcast(context, sessionId, intent, flags)
                session.commit(pending.intentSender)
            }
        } catch (e: Exception) {
            runCatching { installer.abandonSession(sessionId) }
            throw e
        }
        Outcome.STARTED
    }

    private fun PackageManager.archiveInfo(path: String): PackageInfo? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            getPackageArchiveInfo(path, PackageManager.PackageInfoFlags.of(signatureFlag().toLong()))
        } else {
            @Suppress("DEPRECATION")
            getPackageArchiveInfo(path, signatureFlag())
        }

    private fun PackageManager.ownInfo(name: String): PackageInfo =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            getPackageInfo(name, PackageManager.PackageInfoFlags.of(signatureFlag().toLong()))
        } else {
            getPackageInfo(name, signatureFlag())
        }

    companion object {
        @SuppressLint("PackageManagerGetSignatures") // API 26-27 only; the result is compared, not trusted alone
        @Suppress("DEPRECATION")
        private fun signatureFlag(): Int =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) PackageManager.GET_SIGNING_CERTIFICATES else PackageManager.GET_SIGNATURES

        /** SHA-256 of each current signing certificate (API 28+: `signingInfo`, older: `signatures`). */
        fun signers(info: PackageInfo?): Set<String> {
            if (info == null) return emptySet()
            val certs: Array<Signature>? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                // The current signers only, not the rotation history.
                info.signingInfo?.apkContentsSigners
            } else {
                @Suppress("DEPRECATION")
                info.signatures
            }
            return certs.orEmpty().map { MessageDigest.getInstance("SHA-256").digest(it.toByteArray()).toHex() }.toSet()
        }
    }
}
