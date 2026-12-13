package `fun`.tryliner.android.core

import android.util.Log
import `fun`.tryliner.android.BuildConfig
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import okhttp3.OkHttpClient
import okhttp3.Request

data class AppUpdateInfo(
    val version: String,
    val tagName: String,
    val downloadUrl: String,
    val releaseUrl: String,
    val notes: String,
)

sealed interface AppUpdateState {
    data object Idle : AppUpdateState
    data object Checking : AppUpdateState
    data class UpToDate(val currentVersion: String) : AppUpdateState
    data class Available(val info: AppUpdateInfo) : AppUpdateState
    data class Error(val message: String) : AppUpdateState
}

@Serializable
private data class GitHubReleaseAsset(
    val name: String = "",
    @SerialName("browser_download_url")
    val browserDownloadUrl: String = "",
)

@Serializable
private data class GitHubRelease(
    @SerialName("tag_name")
    val tagName: String = "",
    val name: String = "",
    val body: String = "",
    val draft: Boolean = false,
    val prerelease: Boolean = false,
    @SerialName("html_url")
    val htmlUrl: String = "",
    val assets: List<GitHubReleaseAsset> = emptyList(),
)

/**
 * Checks GitHub Releases (`Kotumbaa/vasyan`) for newer Android APK releases (`vX.Y.Z` or `.apk` asset).
 */
object AppUpdateChecker {
    private const val TAG = "AppUpdateChecker"
    private const val RELEASES_API_URL =
        "https://api.github.com/repos/Kotumbaa/vasyan/releases?per_page=15"
    private val ANDROID_TAG_REGEX = Regex("""^v(\d+\.\d+(?:\.\d+)?)$""", RegexOption.IGNORE_CASE)

    private val json = Json { ignoreUnknownKeys = true; isLenient = true }
    private val httpClient = OkHttpClient.Builder()
        .connectTimeout(10, TimeUnit.SECONDS)
        .readTimeout(10, TimeUnit.SECONDS)
        .build()

    suspend fun checkForUpdate(
        currentVersion: String = BuildConfig.VERSION_NAME,
    ): AppUpdateState = withContext(Dispatchers.IO) {
        try {
            val request = Request.Builder()
                .url(RELEASES_API_URL)
                .header("Accept", "application/vnd.github+json")
                .header("User-Agent", "vasyan-android/$currentVersion")
                .get()
                .build()
            val body = httpClient.newCall(request).execute().use { resp ->
                if (!resp.isSuccessful) {
                    return@withContext AppUpdateState.Error("GitHub HTTP ${resp.code}")
                }
                resp.body?.string().orEmpty()
            }
            val releases = json.decodeFromString<List<GitHubRelease>>(body)
            val best = findLatestAndroidRelease(releases)
                ?: return@withContext AppUpdateState.UpToDate(currentVersion)

            if (compareSemVer(best.version, currentVersion) > 0) {
                Log.i(TAG, "Update available: ${best.version} (current=$currentVersion)")
                AppUpdateState.Available(best)
            } else {
                AppUpdateState.UpToDate(currentVersion)
            }
        } catch (t: Throwable) {
            Log.w(TAG, "Update check failed: ${t.message}")
            AppUpdateState.Error(t.message ?: "Не удалось проверить обновления")
        }
    }

    private fun findLatestAndroidRelease(releases: List<GitHubRelease>): AppUpdateInfo? {
        var best: AppUpdateInfo? = null
        for (rel in releases) {
            if (rel.draft || rel.prerelease) continue
            val apkAsset = rel.assets.firstOrNull {
                it.name.endsWith(".apk", ignoreCase = true) && it.browserDownloadUrl.isNotBlank()
            }
            val tagMatch = ANDROID_TAG_REGEX.matchEntire(rel.tagName.trim())
            if (apkAsset == null && tagMatch == null) continue
            val version = tagMatch?.groupValues?.getOrNull(1)
                ?: rel.tagName.trim().removePrefix("android-v").removePrefix("v")
            val candidate = AppUpdateInfo(
                version = version,
                tagName = rel.tagName.trim(),
                downloadUrl = apkAsset?.browserDownloadUrl ?: rel.htmlUrl,
                releaseUrl = rel.htmlUrl,
                notes = rel.body.trim(),
            )
            if (best == null || compareSemVer(candidate.version, best.version) > 0) {
                best = candidate
            }
        }
        return best
    }

    internal fun compareSemVer(a: String, b: String): Int {
        val pa = parseSemVerParts(a)
        val pb = parseSemVerParts(b)
        val len = maxOf(pa.size, pb.size)
        for (i in 0 until len) {
            val va = pa.getOrElse(i) { 0 }
            val vb = pb.getOrElse(i) { 0 }
            if (va != vb) return va.compareTo(vb)
        }
        return 0
    }

    private fun parseSemVerParts(raw: String): List<Int> =
        raw.trim()
            .removePrefix("v")
            .substringBefore('-')
            .split('.')
            .map { it.toIntOrNull() ?: 0 }
}
