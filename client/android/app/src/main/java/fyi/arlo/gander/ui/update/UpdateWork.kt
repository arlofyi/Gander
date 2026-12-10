package fyi.arlo.gander.ui.update

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.IntentCompat
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import fyi.arlo.gander.MainActivity
import fyi.arlo.gander.R
import fyi.arlo.gander.appGraph
import fyi.arlo.gander.core.DebugLog
import fyi.arlo.gander.core.data.update.CheckResult
import fyi.arlo.gander.core.data.update.UpdateOffer
import fyi.arlo.gander.ui.fetch.FetchNotifications
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.util.concurrent.TimeUnit

/** The daily background check (spec: WorkManager, 24 h, network connected), only while consent is on. */
object UpdateSchedule {
    private const val WORK = "gander-update-check"

    fun apply(context: Context, on: Boolean) {
        val work = WorkManager.getInstance(context)
        if (!on) {
            work.cancelUniqueWork(WORK)
            return
        }
        val request = PeriodicWorkRequestBuilder<UpdateCheckWorker>(24, TimeUnit.HOURS)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            // Spec: the first check a little after start, not during it.
            .setInitialDelay(2, TimeUnit.MINUTES)
            .build()
        work.enqueueUniquePeriodicWork(WORK, ExistingPeriodicWorkPolicy.KEEP, request)
    }
}

/** Runs one check; a found update is announced once per version. Failures stay silent (spec). */
class UpdateCheckWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val graph = applicationContext.appGraph
        if (!graph.updateState.current().checksOn) return Result.success()
        val result = runCatching { graph.updateChecker.check() }
            .onFailure { DebugLog.failure("update check", it) }
            .getOrNull()
        if (result is CheckResult.Available) {
            val state = graph.updateState.current()
            val offer = result.offer
            if (offer.version != state.laterVersion && offer.version != state.notifiedVersion) {
                UpdateNotifications.available(applicationContext, offer)
                graph.updateState.setNotified(offer.version)
            }
        }
        return Result.success()
    }
}

/** The `updates` notification channel and its two notifications. */
object UpdateNotifications {
    const val CHANNEL = "updates"
    private const val AVAILABLE_ID = 3101
    private const val FAILED_ID = 3102

    /** Intent extra that makes the app open About & updates. */
    const val EXTRA_SHOW_UPDATES = "fyi.arlo.gander.extra.SHOW_UPDATES"

    fun ensureChannel(context: Context) {
        NotificationManagerCompat.from(context).createNotificationChannel(
            NotificationChannelCompat.Builder(CHANNEL, NotificationManagerCompat.IMPORTANCE_DEFAULT)
                .setName(context.getString(R.string.update_channel))
                .build(),
        )
    }

    private fun openUpdates(context: Context): PendingIntent = PendingIntent.getActivity(
        context,
        AVAILABLE_ID,
        Intent(context, MainActivity::class.java)
            .putExtra(EXTRA_SHOW_UPDATES, true)
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    fun available(context: Context, offer: UpdateOffer) {
        ensureChannel(context)
        post(
            context,
            AVAILABLE_ID,
            NotificationCompat.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat_gander)
                .setContentTitle(context.getString(R.string.update_notification_title, offer.version))
                .setContentText(context.getString(R.string.update_notification_text))
                .setAutoCancel(true)
                .setContentIntent(openUpdates(context))
                .build(),
        )
    }

    fun failed(context: Context) {
        ensureChannel(context)
        post(
            context,
            FAILED_ID,
            NotificationCompat.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat_gander)
                .setContentTitle(context.getString(R.string.update_install_failed))
                .setAutoCancel(true)
                .setContentIntent(openUpdates(context))
                .build(),
        )
    }

    @SuppressLint("MissingPermission") // FetchNotifications.canPost checks it
    private fun post(context: Context, id: Int, notification: android.app.Notification) {
        if (FetchNotifications.canPost(context)) NotificationManagerCompat.from(context).notify(id, notification)
    }
}

/**
 * The `PackageInstaller` session's status (not exported; only the system's PendingIntent reaches
 * it). Pending user action opens the system's confirmation; a failure is reported.
 */
class UpdateInstallReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirm = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java) ?: return
                confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                runCatching { context.startActivity(confirm) }.onFailure { DebugLog.failure("install confirm", it) }
            }
            PackageInstaller.STATUS_SUCCESS -> status.value = InstallStatus.DONE
            else -> {
                // The user cancelled, or the system refused (storage, a downgrade, another signer).
                status.value = InstallStatus.FAILED
                UpdateNotifications.failed(context)
            }
        }
    }

    enum class InstallStatus { IDLE, DONE, FAILED }

    companion object {
        private val status = MutableStateFlow(InstallStatus.IDLE)

        /** The last session's outcome in this process, for the About & updates screen. */
        val installStatus: StateFlow<InstallStatus> = status.asStateFlow()

        fun reset() {
            status.value = InstallStatus.IDLE
        }
    }
}
