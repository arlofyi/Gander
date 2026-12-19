package fyi.arlo.gander.ui.update

import android.content.Intent
import androidx.activity.ComponentActivity
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.util.Consumer
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import androidx.navigation.NavController
import androidx.navigation.NavGraphBuilder
import androidx.navigation.compose.composable
import fyi.arlo.gander.AppGraph
import fyi.arlo.gander.BuildConfig
import fyi.arlo.gander.R
import fyi.arlo.gander.core.data.update.ApkInstaller
import fyi.arlo.gander.core.data.update.CheckFailure
import fyi.arlo.gander.core.data.update.UpdateOffer
import fyi.arlo.gander.core.data.update.UpdateState
import fyi.arlo.gander.ui.browser.formatFileSize
import fyi.arlo.gander.ui.common.relativeTimeText
import fyi.arlo.gander.ui.components.Banner
import fyi.arlo.gander.ui.components.BannerTone
import fyi.arlo.gander.ui.components.ButtonKind
import fyi.arlo.gander.ui.components.GanderButton
import fyi.arlo.gander.ui.components.GanderTopBar
import fyi.arlo.gander.ui.settings.RowChevron
import fyi.arlo.gander.ui.settings.SettingsGroup
import fyi.arlo.gander.ui.settings.SettingsRow
import fyi.arlo.gander.ui.theme.GanderIcons
import fyi.arlo.gander.ui.theme.GanderSpacing
import fyi.arlo.gander.ui.theme.GanderTheme
import kotlinx.coroutines.launch
import java.io.File

object UpdateRoutes {
    const val ABOUT_UPDATES = "settings/updates"
    const val LICENCES = "settings/licences"
}

object UpdateTags {
    const val SCREEN = "updates-screen"
    const val SWITCH = "updates-switch"
    const val CHECK = "updates-check"
    const val INSTALL = "updates-install"
    const val LATER = "updates-later"
    const val SETTINGS_ROW = "settings-updates"
    const val CARD = "updates-consent-card"
    const val LICENCES = "updates-licences"
}

/** Registers Settings > About & updates. */
fun NavGraphBuilder.updatesGraph(graph: AppGraph, navController: NavController) {
    composable(UpdateRoutes.ABOUT_UPDATES) {
        val viewModel: AboutUpdatesViewModel = viewModel(
            factory = viewModelFactory {
                initializer {
                    AboutUpdatesViewModel(
                        store = graph.updateState,
                        check = { graph.updateChecker.check() },
                        steps = object : UpdateInstallSteps {
                            override suspend fun download(offer: UpdateOffer, onProgress: (Long) -> Unit): File =
                                graph.updateDownloader.download(offer, onProgress)

                            override suspend fun install(apk: File, offer: UpdateOffer): InstallStart =
                                when (graph.apkInstaller.install(apk, offer)) {
                                    ApkInstaller.Outcome.STARTED -> InstallStart.STARTED
                                    ApkInstaller.Outcome.NEEDS_PERMISSION -> InstallStart.NEEDS_PERMISSION
                                    ApkInstaller.Outcome.WRONG_SIGNER -> InstallStart.WRONG_SIGNER
                                }
                        },
                        version = BuildConfig.VERSION_NAME,
                        canSelfInstall = BuildConfig.SELF_INSTALL,
                    )
                }
            },
        )
        val installStatus by UpdateInstallReceiver.installStatus.collectAsStateWithLifecycle()
        LaunchedEffect(installStatus) {
            if (installStatus == UpdateInstallReceiver.InstallStatus.FAILED) {
                viewModel.installFailed()
                UpdateInstallReceiver.reset()
            }
        }
        AboutUpdatesScreen(
            viewModel,
            onBack = { navController.popBackStack() },
            onOpenLicences = { navController.navigate(UpdateRoutes.LICENCES) },
        )
    }
}

@Composable
fun AboutUpdatesScreen(viewModel: AboutUpdatesViewModel, onBack: () -> Unit, onOpenLicences: () -> Unit = {}) {
    val ui by viewModel.uiState.collectAsStateWithLifecycle()
    AboutUpdatesContent(
        ui = ui,
        onBack = onBack,
        onConsent = viewModel::setConsent,
        onCheck = viewModel::checkNow,
        onInstall = viewModel::install,
        onLater = viewModel::later,
        onOpenLicences = onOpenLicences,
    )
}

/** Stateless About & updates (spec Part 3, item 6): version, consent switch, Check now, the offer. */
@Composable
fun AboutUpdatesContent(
    ui: AboutUpdatesUiState,
    onBack: () -> Unit = {},
    onConsent: (Boolean) -> Unit = {},
    onCheck: () -> Unit = {},
    onInstall: () -> Unit = {},
    onLater: () -> Unit = {},
    onOpenLicences: () -> Unit = {},
) {
    val state = ui.state
    Scaffold(
        modifier = Modifier.testTag(UpdateTags.SCREEN),
        containerColor = GanderTheme.colors.bg,
        topBar = {
            GanderTopBar(
                title = stringResource(R.string.update_title),
                navigationIcon = GanderIcons.Back,
                navigationDescription = stringResource(R.string.action_back),
                onNavigate = onBack,
                modifier = Modifier.statusBarsPadding(),
            )
        },
    ) { padding ->
        Column(
            Modifier
                .fillMaxSize()
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(bottom = 24.dp),
        ) {
            SettingsGroup {
                SettingsRow(
                    title = stringResource(R.string.update_version, ui.version),
                    supporting = state.lastCheckMillis?.let { stringResource(R.string.update_last_check, relativeTimeText(it)) },
                    leadingIcon = GanderIcons.Info,
                )
            }
            Column(
                Modifier.padding(horizontal = GanderSpacing.Gutter, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                state.visibleOffer?.let { offer -> OfferPanel(offer, ui, onInstall, onLater) }
                activityMessage(ui.activity)?.let { (tone, text) -> Banner(tone = tone, text = text) }
                GanderButton(
                    text = stringResource(if (ui.activity == UpdateActivity.Checking) R.string.update_checking else R.string.update_check_now),
                    onClick = onCheck,
                    kind = ButtonKind.OUTLINED,
                    enabled = ui.activity != UpdateActivity.Checking,
                    modifier = Modifier.fillMaxWidth().testTag(UpdateTags.CHECK),
                )
            }
            SettingsGroup {
                SettingsRow(
                    title = stringResource(R.string.update_switch_title),
                    supporting = stringResource(R.string.update_switch_summary),
                    checked = state.checksOn,
                    onToggle = onConsent,
                    modifier = Modifier.testTag(UpdateTags.SWITCH),
                )
            }
            SettingsGroup {
                SettingsRow(
                    title = stringResource(R.string.licences_row),
                    supporting = stringResource(R.string.licences_row_summary),
                    trailing = { RowChevron() },
                    onClick = onOpenLicences,
                    modifier = Modifier.testTag(UpdateTags.LICENCES),
                )
            }
        }
    }
}

@Composable
private fun OfferPanel(offer: UpdateOffer, ui: AboutUpdatesUiState, onInstall: () -> Unit, onLater: () -> Unit) {
    val busy = ui.activity is UpdateActivity.Downloading || ui.activity == UpdateActivity.Installing
    Banner(
        tone = BannerTone.INFO,
        title = stringResource(R.string.update_available_title, offer.version),
        containerColor = GanderTheme.colors.accentContainer,
    ) {
        if (offer.notes.isNotBlank()) Text(offer.notes, style = MaterialTheme.typography.bodyMedium)
        if (!ui.canSelfInstall) {
            Text(stringResource(R.string.update_debug_build), style = MaterialTheme.typography.bodySmall)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 8.dp)) {
            if (ui.canSelfInstall) {
                GanderButton(
                    text = stringResource(R.string.update_install),
                    onClick = onInstall,
                    enabled = !busy,
                    small = true,
                    modifier = Modifier.testTag(UpdateTags.INSTALL),
                )
            }
            GanderButton(
                text = stringResource(R.string.update_later),
                onClick = onLater,
                kind = ButtonKind.TEXT,
                enabled = !busy,
                small = true,
                modifier = Modifier.testTag(UpdateTags.LATER),
            )
        }
    }
}

@Composable
private fun activityMessage(activity: UpdateActivity): Pair<BannerTone, String>? = when (activity) {
    UpdateActivity.Idle, UpdateActivity.Checking -> null
    UpdateActivity.UpToDate -> BannerTone.OK to stringResource(R.string.update_up_to_date)
    is UpdateActivity.CheckFailed -> BannerTone.WARN to stringResource(
        when (activity.reason) {
            CheckFailure.NETWORK -> R.string.update_failed_network
            CheckFailure.NO_MANIFEST -> R.string.update_failed_manifest
            CheckFailure.BAD_SIGNATURE -> R.string.update_failed_signature
            CheckFailure.BAD_MANIFEST -> R.string.update_failed_bad
        },
    )
    is UpdateActivity.Downloading -> BannerTone.INFO to
        stringResource(R.string.update_downloading, formatFileSize(activity.done), formatFileSize(activity.total))
    UpdateActivity.Installing -> BannerTone.INFO to stringResource(R.string.update_installing)
    UpdateActivity.NeedsPermission -> BannerTone.WARN to stringResource(R.string.update_needs_permission)
    UpdateActivity.WrongSigner -> BannerTone.BAD to stringResource(R.string.update_wrong_signer)
    UpdateActivity.Mismatch -> BannerTone.BAD to stringResource(R.string.update_mismatch)
    UpdateActivity.DownloadFailed -> BannerTone.BAD to stringResource(R.string.update_download_failed)
    UpdateActivity.InstallFailed -> BannerTone.BAD to stringResource(R.string.update_install_failed)
}

/** The Settings row that opens About & updates; names a waiting update (the spec's settings banner). */
@Composable
fun UpdatesSettingsRow(graph: AppGraph, onClick: () -> Unit) {
    val state by graph.updateState.state.collectAsStateWithLifecycle(initialValue = UpdateState())
    val offer = state.visibleOffer
    SettingsRow(
        title = stringResource(R.string.update_settings_row),
        supporting = if (offer != null) {
            stringResource(R.string.update_settings_row_available, offer.version)
        } else {
            stringResource(R.string.settings_version, BuildConfig.VERSION_NAME)
        },
        leadingIcon = if (offer != null) GanderIcons.Fetch else null,
        trailing = { RowChevron() },
        onClick = onClick,
        modifier = Modifier.testTag(UpdateTags.SETTINGS_ROW),
    )
}

/** The one-time question on the shares screen (spec, "Consent and cadence"); gone once answered. */
@Composable
fun UpdateConsentCard(graph: AppGraph, modifier: Modifier = Modifier) {
    val state by graph.updateState.state.collectAsStateWithLifecycle(initialValue = UpdateState(consent = false))
    if (state.consent != null) return
    val scope = rememberCoroutineScope()
    Banner(
        tone = BannerTone.INFO,
        title = stringResource(R.string.update_card_title),
        modifier = modifier.testTag(UpdateTags.CARD),
    ) {
        Text(stringResource(R.string.update_card_body), style = MaterialTheme.typography.bodyMedium)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 8.dp)) {
            GanderButton(
                text = stringResource(R.string.update_card_on),
                onClick = { scope.launch { graph.updateState.setConsent(true) } },
                small = true,
            )
            GanderButton(
                text = stringResource(R.string.update_card_not_now),
                onClick = { scope.launch { graph.updateState.setConsent(false) } },
                kind = ButtonKind.TEXT,
                small = true,
            )
        }
    }
}

/** Opens About & updates for the update notification (launch intent and new intents). */
@Composable
fun UpdateNotificationIntents(navController: NavController) {
    val activity = LocalActivity.current as? ComponentActivity ?: return
    LaunchedEffect(activity) {
        if (activity.intent?.getBooleanExtra(UpdateNotifications.EXTRA_SHOW_UPDATES, false) == true) {
            activity.intent.removeExtra(UpdateNotifications.EXTRA_SHOW_UPDATES)
            navController.navigate(UpdateRoutes.ABOUT_UPDATES) { launchSingleTop = true }
        }
    }
    DisposableEffect(activity) {
        val listener = Consumer<Intent> { intent ->
            if (intent.getBooleanExtra(UpdateNotifications.EXTRA_SHOW_UPDATES, false)) {
                navController.navigate(UpdateRoutes.ABOUT_UPDATES) { launchSingleTop = true }
            }
        }
        activity.addOnNewIntentListener(listener)
        onDispose { activity.removeOnNewIntentListener(listener) }
    }
}
