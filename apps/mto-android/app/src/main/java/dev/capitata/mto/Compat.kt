package dev.capitata.mto

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Environment
import android.os.StatFs

/**
 * What differs on older Android, in one place. MTO Link (standard) runs on Android 11 and
 * later; MTO Link Retro (the retro flavor) runs from Android 5.0 and takes the old ways here.
 */
object Compat {
    /** Music/ is written as plain files (LegacyMusicStore) up to Android 10. */
    val legacyMusic get() = Build.VERSION.SDK_INT <= 29

    /** Permissions for Music/: reading what other routes wrote, and, up to Android 10, writing. */
    val musicPermissions: List<String>
        get() = when {
            Build.VERSION.SDK_INT >= 33 -> listOf(Manifest.permission.READ_MEDIA_AUDIO)
            Build.VERSION.SDK_INT >= 30 -> listOf(Manifest.permission.READ_EXTERNAL_STORAGE)
            else -> listOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE)
        }

    /** Before Android 6.0 every permission is granted when the app is installed. */
    fun granted(context: Context, p: String): Boolean =
        Build.VERSION.SDK_INT < 23 || context.checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED

    fun musicGranted(context: Context) = musicPermissions.all { granted(context, it) }

    fun request(activity: Activity, wanted: List<String>) {
        if (Build.VERSION.SDK_INT >= 23 && wanted.isNotEmpty()) activity.requestPermissions(wanted.toTypedArray(), 1)
    }

    /** Free and total bytes where the songs go. */
    fun storage(context: Context): Pair<Long, Long> {
        if (Build.VERSION.SDK_INT >= 26) {
            val stats = context.getSystemService(Context.STORAGE_STATS_SERVICE) as android.app.usage.StorageStatsManager
            val id = android.os.storage.StorageManager.UUID_DEFAULT
            return stats.getFreeBytes(id) to stats.getTotalBytes(id)
        }
        val fs = StatFs(Environment.getExternalStorageDirectory().path)
        return fs.availableBytes to fs.totalBytes
    }
}
