package fyi.arlo.gander.core.data.update

import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response
import java.io.IOException
import java.util.concurrent.TimeUnit

/**
 * Where updates come from, and the only places the updater may talk to (self-update spec): the
 * GitHub API's latest release of the public repository, and the asset downloads it names
 * (`github.com`, redirecting to `*.githubusercontent.com`). HTTPS on the default port only. The
 * repository is a build constant, not a setting.
 */
object UpdateSources {
    const val REPOSITORY = "arlofyi/Gander"
    const val LATEST_RELEASE = "https://api.github.com/repos/$REPOSITORY/releases/latest"
    const val MANIFEST_ASSET = "gander-manifest.json"
    const val SIGNATURE_ASSET = "gander-manifest.json.sig"

    /** Every request and every redirect hop must pass this. */
    fun isAllowed(url: HttpUrl): Boolean {
        if (!url.isHttps || url.port != 443) return false
        val host = url.host.lowercase()
        return host == "api.github.com" ||
            host == "github.com" ||
            (host.endsWith(".githubusercontent.com") && host.length > ".githubusercontent.com".length)
    }

    /** Asset links taken from the release JSON: only this repository's release downloads. */
    fun isReleaseAsset(url: HttpUrl): Boolean =
        isAllowed(url) && url.host == "github.com" &&
            url.encodedPath.startsWith("/$REPOSITORY/releases/download/")

    val latestReleaseUrl: HttpUrl = LATEST_RELEASE.toHttpUrl()

    /**
     * The updater's own plain client (not a host-pinned one): system trust store, no cookies, no
     * cache, `User-Agent: Gander-Updater/<version>` and nothing else of ours, HTTPS redirects only
     * and each hop checked against [policy].
     */
    fun client(appVersion: String, policy: (HttpUrl) -> Boolean = ::isAllowed): OkHttpClient =
        OkHttpClient.Builder()
            .followSslRedirects(false)
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            // Before connecting (first URL), and again on every hop the redirects take.
            .addInterceptor { chain ->
                if (!policy(chain.request().url)) throw IOException("update source not allowed: ${chain.request().url.host}")
                chain.proceed(chain.request())
            }
            .addNetworkInterceptor(PolicyInterceptor(appVersion, policy))
            .build()

    private class PolicyInterceptor(appVersion: String, private val policy: (HttpUrl) -> Boolean) : Interceptor {
        private val userAgent = "Gander-Updater/$appVersion"

        override fun intercept(chain: Interceptor.Chain): Response {
            val request = chain.request()
            if (!policy(request.url)) throw IOException("update source not allowed: ${request.url.host}")
            return chain.proceed(request.newBuilder().header("User-Agent", userAgent).build())
        }
    }
}
