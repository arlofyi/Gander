package fyi.arlo.gander.core.data.update

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update

/** A verified Android update the user may install: everything the install step checks against. */
@Serializable
data class UpdateOffer(
    val version: String,
    val versionCode: Int,
    val notes: String,
    val apkUrl: String,
    val size: Long,
    val sha256: String,
    val signerSha256: String,
)

/** What the updater remembers (self-update spec, "Consent and cadence" and "Only newer"). */
data class UpdateState(
    /** Null until the user answered the question once; checks run only when true. */
    val consent: Boolean? = null,
    /** The highest manifest version ever verified; an older signed manifest is ignored (no rollback). */
    val highestSeen: String? = null,
    /** The newest verified offer newer than this app, if any. */
    val offer: UpdateOffer? = null,
    /** "Later" on this version: hidden until a newer one appears. */
    val laterVersion: String? = null,
    /** The version a notification was already posted for. */
    val notifiedVersion: String? = null,
    val lastCheckMillis: Long? = null,
) {
    val checksOn: Boolean get() = consent == true

    /** The offer, unless the user put this version off with Later. */
    val visibleOffer: UpdateOffer? get() = offer?.takeIf { it.version != laterVersion }
}

interface UpdateStateStore {
    val state: Flow<UpdateState>

    suspend fun current(): UpdateState = state.first()

    suspend fun setConsent(on: Boolean)

    /** Records a verified manifest's version, keeping the highest. */
    suspend fun recordSeen(version: SemVer)

    suspend fun setOffer(offer: UpdateOffer?)

    suspend fun setLater(version: String?)

    suspend fun setNotified(version: String)

    suspend fun setLastCheck(millis: Long)
}

/** [UpdateStateStore] in the app's settings DataStore, keys under `update.`. */
class DataStoreUpdateState(private val store: DataStore<Preferences>) : UpdateStateStore {
    override val state: Flow<UpdateState> = store.data.map(::decode).distinctUntilChanged()

    override suspend fun setConsent(on: Boolean) {
        store.edit { it[CONSENT] = on }
    }

    override suspend fun recordSeen(version: SemVer) {
        store.edit { prefs ->
            val old = prefs[HIGHEST]?.let(SemVer::parse)
            if (old == null || version > old) prefs[HIGHEST] = version.toString()
        }
    }

    override suspend fun setOffer(offer: UpdateOffer?) {
        store.edit { prefs ->
            if (offer == null) prefs.remove(OFFER) else prefs[OFFER] = json.encodeToString(UpdateOffer.serializer(), offer)
        }
    }

    override suspend fun setLater(version: String?) {
        store.edit { prefs -> if (version == null) prefs.remove(LATER) else prefs[LATER] = version }
    }

    override suspend fun setNotified(version: String) {
        store.edit { it[NOTIFIED] = version }
    }

    override suspend fun setLastCheck(millis: Long) {
        store.edit { it[LAST_CHECK] = millis }
    }

    private companion object {
        val CONSENT = booleanPreferencesKey("update.consent")
        val HIGHEST = stringPreferencesKey("update.highestSeen")
        val OFFER = stringPreferencesKey("update.offer")
        val LATER = stringPreferencesKey("update.later")
        val NOTIFIED = stringPreferencesKey("update.notified")
        val LAST_CHECK = longPreferencesKey("update.lastCheck")
        val json = Json { ignoreUnknownKeys = true }

        fun decode(prefs: Preferences) = UpdateState(
            consent = prefs[CONSENT],
            highestSeen = prefs[HIGHEST],
            offer = prefs[OFFER]?.let { runCatching { json.decodeFromString(UpdateOffer.serializer(), it) }.getOrNull() },
            laterVersion = prefs[LATER],
            notifiedVersion = prefs[NOTIFIED],
            lastCheckMillis = prefs[LAST_CHECK],
        )
    }
}

/** Test implementation. */
class InMemoryUpdateState(initial: UpdateState = UpdateState()) : UpdateStateStore {
    private val flow = MutableStateFlow(initial)
    override val state: Flow<UpdateState> = flow

    override suspend fun setConsent(on: Boolean) = flow.update { it.copy(consent = on) }

    override suspend fun recordSeen(version: SemVer) = flow.update { s ->
        val old = s.highestSeen?.let(SemVer::parse)
        if (old == null || version > old) s.copy(highestSeen = version.toString()) else s
    }

    override suspend fun setOffer(offer: UpdateOffer?) = flow.update { it.copy(offer = offer) }

    override suspend fun setLater(version: String?) = flow.update { it.copy(laterVersion = version) }

    override suspend fun setNotified(version: String) = flow.update { it.copy(notifiedVersion = version) }

    override suspend fun setLastCheck(millis: Long) = flow.update { it.copy(lastCheckMillis = millis) }
}
