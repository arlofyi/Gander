package fyi.arlo.gander.core.data.browse

import fyi.arlo.gander.core.data.hosts.PairedHost
import fyi.arlo.gander.core.net.protocol.Entry
import fyi.arlo.gander.core.net.protocol.EntryKind
import java.time.Instant
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.temporal.ChronoUnit
import java.util.Locale

/**
 * The extension groups of the search `type` filter (spec 2026-12-10, Part 2 "Query"). The host
 * keeps the same table in `gander-core::filetypes` and publishes it as
 * `protocol/test-vectors/filetypes.json`; `FileTypeGroupTest` compares the two when that file is
 * there. The client uses it to filter by itself when a host does not take the new parameters.
 */
enum class FileTypeGroup(val wire: String, val extensions: Set<String>) {
    // Generated from protocol/test-vectors/filetypes.json (host gander-core::filetypes); FileTypeVectorsTest keeps them equal.
    IMAGE(
        "image",
        setOf(
            "jpg", "jpeg", "jpe", "jfif", "png", "gif", "bmp", "webp", "tif", "tiff", "heic", "heif",
            "avif", "jxl", "svg", "ico", "psd", "xcf", "raw", "dng", "cr2", "cr3", "nef", "arw", "orf",
            "rw2", "raf",
        ),
    ),
    VIDEO(
        "video",
        setOf(
            "mp4", "m4v", "mov", "mkv", "avi", "webm", "wmv", "flv", "mpg", "mpeg", "3gp", "mts",
            "m2ts", "vob", "ogv",
        ),
    ),
    AUDIO(
        "audio",
        setOf(
            "mp3", "wav", "flac", "aac", "m4a", "ogg", "oga", "opus", "wma", "aif", "aiff", "mid",
            "midi", "amr",
        ),
    ),
    DOCUMENT(
        "document",
        setOf(
            "doc", "docx", "docm", "dot", "dotx", "odt", "ott", "rtf", "pages", "wpd", "wps", "epub",
            "mobi",
        ),
    ),
    PDF(
        "pdf",
        setOf(
            "pdf",
        ),
    ),
    SPREADSHEET(
        "spreadsheet",
        setOf(
            "xls", "xlsx", "xlsm", "xlsb", "xlt", "xltx", "ods", "ots", "numbers", "csv", "tsv",
        ),
    ),
    PRESENTATION(
        "presentation",
        setOf(
            "ppt", "pptx", "pptm", "pps", "ppsx", "pot", "potx", "odp", "otp", "key",
        ),
    ),
    TEXT(
        "text",
        setOf(
            "txt", "text", "md", "markdown", "rst", "log", "nfo", "tex", "org", "adoc", "srt", "vtt",
        ),
    ),
    CODE(
        "code",
        setOf(
            "rs", "py", "js", "mjs", "cjs", "ts", "tsx", "jsx", "java", "kt", "kts", "c", "h", "cpp",
            "cc", "cxx", "hpp", "hh", "cs", "go", "rb", "php", "swift", "m", "mm", "scala", "sh",
            "bash", "zsh", "fish", "ps1", "psm1", "bat", "cmd", "sql", "html", "htm", "css", "scss",
            "sass", "less", "json", "yaml", "yml", "toml", "xml", "ini", "cfg", "conf", "gradle", "lua",
            "pl", "r", "dart", "vue", "svelte", "ipynb",
        ),
    ),
    ARCHIVE(
        "archive",
        setOf(
            "zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz", "lzma",
            "cab", "iso", "dmg",
        ),
    ),
    ;

    companion object {
        fun fromWire(wire: String): FileTypeGroup? = entries.firstOrNull { it.wire == wire }

        /** The group of [extension] (any case, with or without the dot); null when no group has it. */
        fun of(extension: String): FileTypeGroup? {
            val ext = extension.lowercase(Locale.ROOT).removePrefix(".")
            return entries.firstOrNull { ext in it.extensions }
        }
    }
}

/** The Modified chip: a window that ends now. */
enum class ModifiedWithin { ANY, TODAY, DAYS_7, DAYS_30, THIS_YEAR }

/** `sort` of the search endpoint; [RELEVANCE] is the host's default and is not sent. */
enum class SearchSort(val wire: String) {
    RELEVANCE("relevance"),
    MODIFIED("modified"),
    NAME("name"),
    SIZE("size"),
}

/** The search query parameters added in protocol 2026-12-10; null leaves a parameter out. */
data class SearchParams(
    val type: String? = null,
    val modifiedAfter: String? = null,
    val modifiedBefore: String? = null,
    val kind: String? = null,
    val sort: String? = null,
) {
    val isEmpty: Boolean get() = type == null && modifiedAfter == null && modifiedBefore == null && kind == null && sort == null
}

/**
 * The search filter chips: Type, Modified, Folders only / Files only, and Sort. [params] turns them
 * into query parameters; [apply] does the same filtering and ordering on the phone, for a host
 * that does not take the parameters (an older host ignores them or answers 400).
 */
data class SearchFilters(
    val types: Set<FileTypeGroup> = emptySet(),
    val modified: ModifiedWithin = ModifiedWithin.ANY,
    val kinds: KindsFilter = KindsFilter.ALL,
    val sort: SearchSort = SearchSort.RELEVANCE,
    /** Upper bound of the date window; no chip sets it, the protocol has it. */
    val modifiedBefore: Instant? = null,
) {
    /** Something is filtered out (sort alone narrows nothing). */
    val narrows: Boolean get() = types.isNotEmpty() || modified != ModifiedWithin.ANY || kinds != KindsFilter.ALL || modifiedBefore != null

    val isDefault: Boolean get() = !narrows && sort == SearchSort.RELEVANCE

    /** The start of the Modified window at [now] (local calendar for Today and This year); null for Any. */
    fun modifiedAfter(now: ZonedDateTime): Instant? = when (modified) {
        ModifiedWithin.ANY -> null
        ModifiedWithin.TODAY -> now.truncatedTo(ChronoUnit.DAYS).toInstant()
        ModifiedWithin.DAYS_7 -> now.minusDays(7).toInstant()
        ModifiedWithin.DAYS_30 -> now.minusDays(30).toInstant()
        ModifiedWithin.THIS_YEAR -> now.withDayOfYear(1).truncatedTo(ChronoUnit.DAYS).toInstant()
    }?.truncatedTo(ChronoUnit.SECONDS)

    fun params(now: ZonedDateTime): SearchParams = SearchParams(
        type = types.takeIf { it.isNotEmpty() }?.sortedBy { it.ordinal }?.joinToString(",") { it.wire },
        modifiedAfter = modifiedAfter(now)?.toString(),
        modifiedBefore = modifiedBefore?.truncatedTo(ChronoUnit.SECONDS)?.toString(),
        kind = kinds.wire,
        sort = sort.takeIf { it != SearchSort.RELEVANCE }?.wire,
    )

    /** True when [entry] passes the filters at [now]. A type filter keeps files only (folders have no type). */
    fun matches(entry: Entry, now: ZonedDateTime): Boolean {
        val isDir = entry.kind == EntryKind.DIR
        when (kinds) {
            KindsFilter.ALL -> Unit
            KindsFilter.FILES -> if (isDir) return false
            KindsFilter.FOLDERS -> if (!isDir) return false
        }
        if (types.isNotEmpty()) {
            if (isDir) return false
            val group = FileTypeGroup.of(entry.ext ?: entry.name.substringAfterLast('.', "")) ?: return false
            if (group !in types) return false
        }
        val after = modifiedAfter(now)
        if (after != null || modifiedBefore != null) {
            val mtime = parseInstant(entry.mtime) ?: return false
            if (after != null && mtime.isBefore(after)) return false
            if (modifiedBefore != null && !mtime.isBefore(modifiedBefore)) return false
        }
        return true
    }

    /** Filters [entries] and, for a sort other than relevance, orders them the way the host would. */
    fun apply(entries: List<Entry>, now: ZonedDateTime): List<Entry> {
        val kept = entries.filter { matches(it, now) }
        val byName = Comparator<Entry> { a, b -> EntryOrdering.naturalCompare(a.name, b.name) }
        return when (sort) {
            SearchSort.RELEVANCE -> kept
            SearchSort.NAME -> kept.sortedWith(byName)
            SearchSort.MODIFIED -> kept.sortedWith(compareByDescending<Entry> { parseInstant(it.mtime) ?: Instant.EPOCH }.then(byName))
            SearchSort.SIZE -> kept.sortedWith(compareByDescending<Entry> { it.size }.then(byName))
        }
    }

    companion object {
        fun parseInstant(text: String): Instant? =
            runCatching { OffsetDateTime.parse(text).toInstant() }.getOrNull()
                ?: runCatching { Instant.parse(text) }.getOrNull()

        fun nowIn(zone: ZoneId, millis: Long): ZonedDateTime = Instant.ofEpochMilli(millis).atZone(zone)
    }
}

/**
 * A search page that is not empty only because of the filters: when the phone filters (an older
 * host), a page can lose every entry while the host still has more. Follows the cursor for up to
 * [maxPages] pages until something is left, so a list never shows "no matches" with more to come.
 */
suspend fun BrowseRepository.searchFilled(
    host: PairedHost,
    shareId: String,
    path: String,
    text: String,
    cursor: String? = null,
    inside: Boolean = false,
    filters: SearchFilters = SearchFilters(),
    maxPages: Int = 5,
): SearchPage {
    var page = search(host, shareId, path, text, cursor, inside, filters)
    var partial = page.partial
    var turns = 1
    while (page.entries.isEmpty() && page.nextCursor != null && turns < maxPages) {
        page = search(host, shareId, path, text, page.nextCursor, inside, filters)
        partial = partial || page.partial
        turns++
    }
    return page.copy(partial = partial)
}
