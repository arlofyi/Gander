package fyi.arlo.gander.ui.update

import android.content.Intent
import androidx.activity.ComponentActivity
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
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
import fyi.arlo.gander.ui.theme.GanderIcons
import fyi.arlo.gander.ui.theme.GanderTheme
import kotlinx.coroutines.launch
import java.io.File

object UpdateRoutes {
    const val ABOUT_UPDATES = "settings/updates"
}

object UpdateTags {
    const val SCREEN = "updates-screen"
    const val SWITCH = "updates-switch"
    const val CHECK = "updates-check"
    const val INSTALL = "updates-install"
    const val LATER = "updates-later"
    const val SETTINGS_ROW = "settings-updates"
    const val CARD = "updates-consent-card"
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
        AboutUpdatesScreen(viewModel, onBack = { navController.popBackStack() })
    }
}

@Composable
fun AboutUpdatesScreen(viewModel: AboutUpdatesViewModel, onBack: () -> Unit) {
    val ui by viewModel.uiState.collectAsStateWithLifecycle()
    AboutUpdatesContent(
        ui = ui,
        onBack = onBack,
        onConsent = viewModel::setConsent,
        onCheck = viewModel::checkNow,
        onInstall = viewModel::install,
        onLater = viewModel::later,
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
                .verticalScroll(rememberScrollState()),
        ) {
            ListItem(
                headlineContent = { Text(stringResource(R.string.update_version, ui.version)) },
                supportingContent = state.lastCheckMillis?.let { { Text(stringResource(R.string.update_last_check, relativeTimeText(it))) } },
                colors = ListItemDefaults.colors(containerColor = GanderTheme.colors.bg),
            )
            ListItem(
                headlineContent = { Text(stringResource(R.string.update_switch_title)) },
                supportingContent = { Text(stringResource(R.string.update_switch_summary), color = GanderTheme.colors.text3) },
                trailingContent = { Switch(checked = state.checksOn, onCheckedChange = null) },
                colors = ListItemDefaults.colors(containerColor = GanderTheme.colors.bg),
                modifier = Modifier
                    .toggleable(value = state.checksOn, role = Role.Switch, onValueChange = onConsent)
                    .testTag(UpdateTags.SWITCH),
            )
            Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                GanderButton(
                    text = stringResource(if (ui.activity == UpdateActivity.Checking) R.string.update_checking else R.string.update_check_now),
                    onClick = onCheck,
                    kind = ButtonKind.OUTLINED,
                    enabled = ui.activity != UpdateActivity.Checking,
                    modifier = Modifier.testTag(UpdateTags.CHECK),
                )
                activityMessage(ui.activity)?.let { (tone, text) -> Banner(tone = tone, text = text) }
                state.visibleOffer?.let { offer -> OfferPanel(offer, ui, onInstall, onLater) }
            }
        }
    }
}

@Composable
private fun OfferPanel(offer: UpdateOffer, ui: AboutUpdatesUiState, onInstall: () -> Unit, onLater: () -> Unit) {
    val busy = ui.activity is UpdateActivity.Downloading || ui.activity == UpdateActivity.Installing
    Banner(tone = BannerTone.INFO, title = stringResource(R.string.update_available_title, offer.version)) {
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
    ListItem(
        headlineContent = { Text(stringResource(R.string.update_settings_row)) },
        supportingContent = {
            Text(
                if (offer != null) {
                    stringResource(R.string.update_settings_row_available, offer.version)
                } else {
                    stringResource(R.string.settings_version, BuildConfig.VERSION_NAME)
                },
                color = if (offer != null) GanderTheme.colors.accent else GanderTheme.colors.text3,
            )
        },
        trailingContent = { Icon(GanderIcons.Chevron, contentDescription = null, tint = GanderTheme.colors.text3) },
        colors = ListItemDefaults.colors(containerColor = GanderTheme.colors.bg),
        modifier = Modifier
            .clickable(onClick = onClick)
            .testTag(UpdateTags.SETTINGS_ROW),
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
