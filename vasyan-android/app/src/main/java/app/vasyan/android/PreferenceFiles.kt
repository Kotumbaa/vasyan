package app.vasyan.android

import android.content.Context
import java.io.File

// EncryptedSharedPreferences authenticates keys with the original file name.
// Keep using the existing file on upgrades. Fresh installations use the new name.
internal fun Context.preferenceFileName(name: String): String {
    val directory = File(applicationInfo.dataDir, "shared_prefs")
    val suffix = "_" + name.removePrefix("vasyan_") + ".xml"
    val files = directory.list()?.map { it.removeSuffix(".bak") }?.distinct() ?: return name
    if ("$name.xml" in files) return name
    return files.singleOrNull { it.endsWith(suffix) }?.removeSuffix(".xml") ?: name
}
