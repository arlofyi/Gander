package fyi.arlo.gander.core.data.update

/**
 * A release version, `MAJOR.MINOR.PATCH[-PRE][+BUILD]` (semver 2.0.0), as the release manifest
 * writes it (self-update spec). Build metadata is ignored when comparing; a pre-release sorts
 * below its release and is never offered as an update.
 */
data class SemVer(
    val major: Int,
    val minor: Int,
    val patch: Int,
    val preRelease: String? = null,
) : Comparable<SemVer> {

    val isPreRelease: Boolean get() = preRelease != null

    /** Android `versionCode` for this version: `major*10000 + minor*100 + patch` (spec, "Release assets"). */
    val versionCode: Int get() = major * 10_000 + minor * 100 + patch

    override fun compareTo(other: SemVer): Int {
        compareValues(major, other.major).let { if (it != 0) return it }
        compareValues(minor, other.minor).let { if (it != 0) return it }
        compareValues(patch, other.patch).let { if (it != 0) return it }
        return comparePreRelease(preRelease, other.preRelease)
    }

    override fun toString(): String = "$major.$minor.$patch" + (preRelease?.let { "-$it" } ?: "")

    companion object {
        private val PATTERN = Regex(
            "^v?(0|[1-9]\\d{0,8})\\.(0|[1-9]\\d{0,8})\\.(0|[1-9]\\d{0,8})" +
                "(?:-([0-9A-Za-z-]+(?:\\.[0-9A-Za-z-]+)*))?(?:\\+[0-9A-Za-z-]+(?:\\.[0-9A-Za-z-]+)*)?$",
        )

        /** Parses `1.2.3`, `v1.2.3`, `1.2.3-rc.1+build.5`; null for anything else. */
        fun parse(text: String): SemVer? {
            val match = PATTERN.matchEntire(text.trim()) ?: return null
            val (major, minor, patch, pre) = match.destructured
            return SemVer(major.toInt(), minor.toInt(), patch.toInt(), pre.ifEmpty { null })
        }

        /** Semver precedence of pre-release tags: none beats any; numeric parts compare as numbers. */
        private fun comparePreRelease(a: String?, b: String?): Int {
            if (a == b) return 0
            if (a == null) return 1
            if (b == null) return -1
            val left = a.split('.')
            val right = b.split('.')
            for (i in 0 until minOf(left.size, right.size)) {
                val l = left[i]
                val r = right[i]
                val ln = l.toLongOrNull()
                val rn = r.toLongOrNull()
                val c = when {
                    ln != null && rn != null -> ln.compareTo(rn)
                    ln != null -> -1
                    rn != null -> 1
                    else -> l.compareTo(r)
                }
                if (c != 0) return c
            }
            return left.size.compareTo(right.size)
        }
    }
}
