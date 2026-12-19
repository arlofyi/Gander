package fyi.arlo.gander.ui.settings

import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import fyi.arlo.gander.R
import fyi.arlo.gander.ui.components.GanderTopBar
import fyi.arlo.gander.ui.components.ReadingWidth
import fyi.arlo.gander.ui.shell.screenGutter
import fyi.arlo.gander.ui.theme.GanderIcons
import fyi.arlo.gander.ui.theme.GanderTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Test tags of the licences screen. */
object LicenceTags {
    const val SCREEN = "licences-screen"

    fun entry(id: String) = "licence-$id"

    fun text(id: String) = "licence-text-$id"
}

/** A bundled work and where its licence text ships (`assets/licenses/`). */
private class Licence(val id: String, @StringRes val name: Int, @StringRes val role: Int, val asset: String)

private val Licences = listOf(
    Licence("inter", R.string.licence_inter, R.string.licence_inter_role, "licenses/inter-OFL.txt"),
    Licence("jetbrains-mono", R.string.licence_jetbrains_mono, R.string.licence_jetbrains_mono_role, "licenses/jetbrains-mono-OFL.txt"),
)

/**
 * Settings > About & updates > Font licences: the typefaces Gander bundles, each as a row with its role
 * that opens to the full licence text (read from the app's assets, in mono). It does not list every
 * library the app uses; a generated list of those is a follow-up. [initiallyOpen] is the id of an entry
 * to show open (screenshots).
 */
@Composable
fun LicencesScreen(onBack: () -> Unit, modifier: Modifier = Modifier, initiallyOpen: String? = null) {
    // A reading column: about 600 dp wide and centred on a tablet, the whole width on a phone.
    ReadingWidth(modifier = modifier) {
        Scaffold(
            modifier = Modifier.fillMaxSize().testTag(LicenceTags.SCREEN),
            containerColor = GanderTheme.colors.bg,
            topBar = {
                GanderTopBar(
                    title = stringResource(R.string.licences_title),
                    navigationIcon = GanderIcons.Back,
                    navigationDescription = stringResource(R.string.action_back),
                    onNavigate = onBack,
                    modifier = Modifier.statusBarsPadding(),
                )
            },
        ) { padding ->
            LazyColumn(Modifier.fillMaxSize().padding(padding), contentPadding = PaddingValues(bottom = 24.dp)) {
                item {
                    Text(
                        stringResource(R.string.licences_intro),
                        style = MaterialTheme.typography.bodyMedium,
                        color = GanderTheme.colors.text2,
                        modifier = Modifier.padding(horizontal = screenGutter() + RowInset, vertical = 8.dp),
                    )
                }
                items(Licences, key = { it.id }) { licence -> LicenceEntry(licence, initiallyOpen == licence.id) }
            }
        }
    }
}

@Composable
private fun LicenceEntry(licence: Licence, startOpen: Boolean) {
    val context = LocalContext.current
    var expanded by rememberSaveable(licence.id) { mutableStateOf(startOpen) }
    val text by produceState<String?>(initialValue = null, licence.asset) {
        value = withContext(Dispatchers.IO) {
            runCatching { context.assets.open(licence.asset).bufferedReader().use { it.readText() } }.getOrNull()
        }
    }
    SettingsGroup {
        SettingsRow(
            title = stringResource(licence.name),
            supporting = stringResource(licence.role),
            trailing = {
                Icon(
                    GanderIcons.Chevron,
                    contentDescription = null,
                    tint = GanderTheme.colors.text3,
                    modifier = Modifier.rotate(if (expanded) 90f else 0f),
                )
            },
            onClick = { expanded = !expanded },
            modifier = Modifier.testTag(LicenceTags.entry(licence.id)),
        )
        AnimatedVisibility(
            visible = expanded,
            enter = expandVertically(GanderTheme.motion.defaultSpatialSpec()) + fadeIn(GanderTheme.motion.defaultEffectsSpec()),
            exit = shrinkVertically(GanderTheme.motion.defaultSpatialSpec()) + fadeOut(GanderTheme.motion.defaultEffectsSpec()),
        ) {
            Column {
                GroupDivider()
                Text(
                    text = text?.let(::unwrapLicence) ?: stringResource(R.string.licences_unreadable),
                    style = GanderTheme.type.mono,
                    color = GanderTheme.colors.text2,
                    modifier = Modifier.padding(horizontal = RowInset, vertical = 14.dp).testTag(LicenceTags.text(licence.id)),
                )
            }
        }
    }
}

/**
 * The licence text as a reader wants it: the files are hard-wrapped at about 70 columns, which in a
 * narrower mono column breaks every line twice. Lines within a paragraph are joined with a space; blank
 * lines still separate paragraphs, a line in capitals ("PREAMBLE") keeps its own line, and the rows of
 * dashes the text file uses as rules are dropped. Only whitespace and those rules change, never a word.
 */
internal fun unwrapLicence(raw: String): String {
    val paragraphs = mutableListOf<String>()
    val current = StringBuilder()
    fun flush() {
        if (current.isNotEmpty()) paragraphs += current.toString()
        current.clear()
    }
    for (line in raw.replace("\r\n", "\n").lines()) {
        val text = line.trim()
        when {
            text.isEmpty() -> flush()
            text.all { it == '-' || it == '=' } -> flush()
            HEADING.matches(text) -> {
                flush()
                paragraphs += text
            }
            else -> {
                if (current.isNotEmpty()) current.append(' ')
                current.append(text)
            }
        }
    }
    flush()
    return paragraphs.joinToString("\n\n")
}

/** A heading of the licence: capitals, spaces and an ampersand, such as "DEFINITIONS" or "PERMISSION & CONDITIONS". */
private val HEADING = Regex("[A-Z][A-Z &]+")
