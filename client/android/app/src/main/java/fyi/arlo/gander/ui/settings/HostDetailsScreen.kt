package fyi.arlo.gander.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import fyi.arlo.gander.R
import fyi.arlo.gander.core.data.hosts.PairedHost
import fyi.arlo.gander.core.net.protocol.HostOs
import fyi.arlo.gander.ui.common.relativeTimeText
import fyi.arlo.gander.ui.common.text
import fyi.arlo.gander.ui.components.Banner
import fyi.arlo.gander.ui.components.BannerTone
import fyi.arlo.gander.ui.components.ButtonKind
import fyi.arlo.gander.ui.components.GanderButton
import fyi.arlo.gander.ui.components.GanderTopBar
import fyi.arlo.gander.ui.components.ReadingWidth
import fyi.arlo.gander.ui.components.TypeTile
import fyi.arlo.gander.ui.shell.screenGutter
import fyi.arlo.gander.ui.theme.GanderIcons
import fyi.arlo.gander.ui.theme.GanderTheme

/** Test tags for the host details screen (instrumented tests). */
object HostDetailsTags {
    const val SCREEN = "host-details-screen"
    const val ROTATE = "host-details-rotate"
    const val ROTATE_CONFIRM = "host-details-rotate-confirm"
    const val ROTATE_STATUS = "host-details-rotate-status"
    const val FORGET = "host-details-forget"
    const val FORGET_CONFIRM = "host-details-forget-confirm"
    const val FINGERPRINT = "host-details-fingerprint"
    const val ADDRESSES = "host-details-addresses"
}

/**
 * Host details: the identity this device trusts for the computer (name, certificate fingerprint,
 * addresses), "paired as", token rotation and forgetting. Closes itself ([onClosed]) once the
 * computer is gone from this phone.
 */
@Composable
fun HostDetailsScreen(
    viewModel: HostDetailsViewModel,
    onBack: () -> Unit,
    onClosed: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    LaunchedEffect(state.forgotten, state.loaded) { if (state.loaded && state.forgotten) onClosed() }
    HostDetailsContent(
        state = state,
        onBack = onBack,
        onRotate = viewModel::rotateToken,
        onDismissRotateMessage = viewModel::dismissRotateMessage,
        onForget = viewModel::forget,
        modifier = modifier,
    )
}

/**
 * The fingerprint in groups of four, sixteen characters to a line, so two people (or a person and the
 * computer's own screen) can compare it by eye. Only separators are added: dropping every space and
 * line break gives the original text back.
 */
internal fun groupFingerprint(id: String): String =
    id.chunked(4).chunked(4).joinToString("\n") { it.joinToString(" ") }

/**
 * Stateless host details; the instrumented tests render it with fixed state. Grouped cards on the
 * Settings kit: who this is, who it knows this device as, where it is (addresses in mono), what this
 * device trusts (the fingerprint in groups), the token, and a quiet way into forgetting it.
 */
@Composable
fun HostDetailsContent(
    state: HostDetailsUiState,
    modifier: Modifier = Modifier,
    onBack: () -> Unit = {},
    onRotate: () -> Unit = {},
    onDismissRotateMessage: () -> Unit = {},
    onForget: () -> Unit = {},
) {
    var confirmRotate by remember { mutableStateOf(false) }
    var confirmForget by remember { mutableStateOf(false) }
    val c = GanderTheme.colors

    ReadingWidth(modifier = modifier.testTag(HostDetailsTags.SCREEN)) {
        Scaffold(
            modifier = Modifier.fillMaxSize(),
            containerColor = c.bg,
            topBar = {
                GanderTopBar(
                    title = stringResource(R.string.host_details_title),
                    navigationIcon = GanderIcons.Back,
                    navigationDescription = stringResource(R.string.action_back),
                    onNavigate = onBack,
                    modifier = Modifier.statusBarsPadding(),
                )
            },
        ) { innerPadding ->
            val host = state.host ?: return@Scaffold
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(innerPadding)
                    .verticalScroll(rememberScrollState())
                    .padding(bottom = 32.dp),
            ) {
                HostHeader(host)
                SettingsGroup {
                    host.pairedAs?.let {
                        ValueRow(stringResource(R.string.host_details_paired_as), it)
                        GroupDivider()
                    }
                    ValueRow(
                        stringResource(R.string.host_details_last_seen),
                        host.lastSeenAtMillis?.let { relativeTimeText(it) } ?: stringResource(R.string.host_never_seen),
                    )
                }
                SettingsGroup(title = stringResource(R.string.host_details_addresses)) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = RowInset, vertical = 14.dp)
                            .testTag(HostDetailsTags.ADDRESSES),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        SelectionContainer {
                            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                host.addresses.forEach { Text(it, style = GanderTheme.type.mono, color = c.text) }
                            }
                        }
                        Text(stringResource(R.string.host_details_port, host.port), style = GanderTheme.type.mono, color = c.text3)
                    }
                }
                SettingsGroup(
                    title = stringResource(R.string.host_details_fingerprint),
                    footer = stringResource(R.string.host_details_fingerprint_hint),
                ) {
                    SelectionContainer {
                        Text(
                            text = groupFingerprint(host.pin.hostId),
                            style = GanderTheme.type.mono,
                            color = c.text,
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = RowInset, vertical = 14.dp)
                                .testTag(HostDetailsTags.FINGERPRINT),
                        )
                    }
                }
                SettingsGroup(title = stringResource(R.string.host_details_access)) {
                    Access(
                        state = state,
                        onRotate = { confirmRotate = true },
                        onDismissRotateMessage = onDismissRotateMessage,
                    )
                }
                SettingsGroup {
                    Column(
                        modifier = Modifier.fillMaxWidth().padding(RowInset),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Text(
                            stringResource(R.string.host_details_forget_summary),
                            style = MaterialTheme.typography.bodyMedium,
                            color = c.text2,
                        )
                        GanderButton(
                            text = stringResource(R.string.host_details_forget),
                            onClick = { confirmForget = true },
                            kind = ButtonKind.DANGER_OUTLINED,
                            modifier = Modifier.fillMaxWidth().testTag(HostDetailsTags.FORGET),
                        )
                    }
                }
            }

            if (confirmRotate) {
                AlertDialog(
                    onDismissRequest = { confirmRotate = false },
                    title = { Text(stringResource(R.string.host_rotate_confirm_title)) },
                    text = { Text(stringResource(R.string.host_rotate_confirm_body, host.name)) },
                    confirmButton = {
                        TextButton(
                            onClick = {
                                confirmRotate = false
                                onRotate()
                            },
                            modifier = Modifier.testTag(HostDetailsTags.ROTATE_CONFIRM),
                        ) { Text(stringResource(R.string.host_rotate_confirm)) }
                    },
                    dismissButton = { TextButton(onClick = { confirmRotate = false }) { Text(stringResource(R.string.action_cancel)) } },
                )
            }
            if (confirmForget) {
                AlertDialog(
                    onDismissRequest = { confirmForget = false },
                    title = { Text(stringResource(R.string.host_forget_title, host.name)) },
                    text = { Text(stringResource(R.string.host_forget_body)) },
                    confirmButton = {
                        // The one place red is the primary action: this is the confirmation, and it names the computer above.
                        TextButton(
                            onClick = {
                                confirmForget = false
                                onForget()
                            },
                            colors = ButtonDefaults.textButtonColors(contentColor = c.danger),
                            modifier = Modifier.testTag(HostDetailsTags.FORGET_CONFIRM),
                        ) { Text(stringResource(R.string.host_forget_confirm), fontWeight = FontWeight.SemiBold) }
                    },
                    dismissButton = { TextButton(onClick = { confirmForget = false }) { Text(stringResource(R.string.action_cancel)) } },
                )
            }
        }
    }
}

/** The computer: its tile, its name and its system, on the card edge. */
@Composable
private fun HostHeader(host: PairedHost) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = screenGutter(), vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TypeTile(GanderIcons.Desktop, folder = true, size = 56.dp, iconSize = 28.dp)
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(host.name, style = MaterialTheme.typography.titleLarge, color = GanderTheme.colors.text)
            Text(osLabel(host.os), style = MaterialTheme.typography.bodyMedium, color = GanderTheme.colors.text2)
        }
    }
}

/** A label on the left and its value on the right (selectable, so it can be copied). A long value gives way before the label does. */
@Composable
private fun ValueRow(label: String, value: String) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .padding(horizontal = RowInset, vertical = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, style = MaterialTheme.typography.bodyLarge, color = GanderTheme.colors.text, modifier = Modifier.weight(1f))
        SelectionContainer(modifier = Modifier.widthIn(max = 200.dp)) {
            Text(value, style = MaterialTheme.typography.bodyLarge, color = GanderTheme.colors.text2, textAlign = TextAlign.End)
        }
    }
}

@Composable
private fun Access(state: HostDetailsUiState, onRotate: () -> Unit, onDismissRotateMessage: () -> Unit) {
    Column(
        modifier = Modifier.fillMaxWidth().padding(RowInset),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            stringResource(R.string.host_details_rotate_summary),
            style = MaterialTheme.typography.bodyMedium,
            color = GanderTheme.colors.text2,
        )
        GanderButton(
            text = stringResource(R.string.host_details_rotate),
            onClick = onRotate,
            kind = ButtonKind.OUTLINED,
            enabled = state.rotate != RotateOutcome.Working,
            modifier = Modifier.fillMaxWidth().testTag(HostDetailsTags.ROTATE),
        )
        when (val outcome = state.rotate) {
            RotateOutcome.None -> Unit
            RotateOutcome.Working -> CircularProgressIndicator(
                modifier = Modifier.testTag(HostDetailsTags.ROTATE_STATUS),
                color = GanderTheme.colors.accent,
                strokeWidth = 3.dp,
            )
            RotateOutcome.Done -> RotateMessage(stringResource(R.string.host_rotate_done), isError = false, onDismissRotateMessage)
            is RotateOutcome.Failed -> RotateMessage(
                stringResource(R.string.host_rotate_failed, outcome.error.text()),
                isError = true,
                onDismiss = onDismissRotateMessage,
            )
        }
    }
}

@Composable
private fun RotateMessage(message: String, isError: Boolean, onDismiss: () -> Unit) {
    Banner(
        tone = if (isError) BannerTone.BAD else BannerTone.OK,
        modifier = Modifier.testTag(HostDetailsTags.ROTATE_STATUS),
    ) {
        Text(message, style = MaterialTheme.typography.bodyMedium)
        TextButton(onClick = onDismiss) {
            Text(stringResource(R.string.sheet_ok), color = GanderTheme.colors.text, fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable
private fun osLabel(os: HostOs): String = stringResource(
    when (os) {
        HostOs.WINDOWS -> R.string.host_os_windows
        HostOs.MACOS -> R.string.host_os_macos
        HostOs.LINUX -> R.string.host_os_linux
        HostOs.UNKNOWN -> R.string.host_os_unknown
    },
)
