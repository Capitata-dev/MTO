package dev.capitata.mto

import android.content.ContentResolver
import android.content.ContentUris
import android.content.ContentValues
import android.net.Uri
import android.os.Bundle
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import java.io.OutputStream

/**
 * `Music/` through MediaStore (docs/aoa-route.md).
 *
 * - Files the app wrote can be replaced and deleted freely.
 * - Files written by other routes (MTP, Phone Link) can be read with the audio permission,
 *   but replacing or deleting them needs the user's consent. Those are collected in
 *   [needsConsent] and asked for together by `consent`.
 * - A file being written is pending (IS_PENDING): other apps do not see it until it is
 *   complete and checked.
 *
 * Paths here start below `Music/`; [dir] and [path] arguments include the leading `Music`.
 *
 * Android 11 and later. Up to Android 10, MTO Link Retro uses [LegacyMusicStore].
 */
@android.annotation.TargetApi(30)
class MusicStore(private val resolver: ContentResolver, private val ownPackage: String) : Store {
    private val files: Uri = MediaStore.Files.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
    private val audio: Uri = MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)

    /** Files of other apps that a replace or delete was refused for, until `consent`. */
    val needsConsent = LinkedHashSet<Uri>()

    private class Row(val uri: Uri, val relativePath: String, val name: String, val size: Long, val own: Boolean)

    /** `["Music", "A"]` → `Music/A/` (MediaStore's RELATIVE_PATH form). */
    private fun relative(dir: List<String>): String {
        checkPath(dir)
        if (dir.isEmpty() || dir[0] != MUSIC) throw FileOpException(ErrorKind.Denied, "only Music/ is used")
        return dir.joinToString("/") + "/"
    }

    /** Escapes `%`, `_` and `\` for LIKE … ESCAPE '\'. LIKE is also case-insensitive (ASCII). */
    private fun like(s: String) = s.replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_")

    private fun query(selection: String, args: Array<String>, includePending: Boolean): List<Row> {
        val q = Bundle().apply {
            putString(ContentResolver.QUERY_ARG_SQL_SELECTION, selection)
            putStringArray(ContentResolver.QUERY_ARG_SQL_SELECTION_ARGS, args)
            if (includePending) putInt(MediaStore.QUERY_ARG_MATCH_PENDING, MediaStore.MATCH_INCLUDE)
        }
        val projection = arrayOf(
            MediaStore.MediaColumns._ID,
            MediaStore.MediaColumns.RELATIVE_PATH,
            MediaStore.MediaColumns.DISPLAY_NAME,
            MediaStore.MediaColumns.SIZE,
            MediaStore.MediaColumns.OWNER_PACKAGE_NAME,
            MediaStore.Files.FileColumns.MEDIA_TYPE,
        )
        val out = ArrayList<Row>()
        resolver.query(files, projection, q, null)?.use { c ->
            while (c.moveToNext()) {
                out += Row(
                    // createDeleteRequest wants the item in its media collection (Audio for songs).
                    uri = ContentUris.withAppendedId(
                        if (c.getInt(5) == MediaStore.Files.FileColumns.MEDIA_TYPE_AUDIO) audio else files,
                        c.getLong(0),
                    ),
                    relativePath = c.getString(1) ?: "",
                    name = c.getString(2) ?: "",
                    size = c.getLong(3),
                    own = c.getString(4) == ownPackage,
                )
            }
        }
        return out
    }

    private fun findFile(path: List<String>, includePending: Boolean = false): Row? {
        val rel = relative(path.dropLast(1))
        return query(
            "${MediaStore.MediaColumns.RELATIVE_PATH} LIKE ? ESCAPE '\\' AND ${MediaStore.MediaColumns.DISPLAY_NAME} LIKE ? ESCAPE '\\'",
            arrayOf(like(rel), like(path.last())),
            includePending,
        ).firstOrNull()
    }

    private fun under(dir: List<String>): List<Row> {
        val rel = relative(dir)
        return query("${MediaStore.MediaColumns.RELATIVE_PATH} LIKE ? ESCAPE '\\'", arrayOf(like(rel) + "%"), false)
    }

    override fun list(dir: List<String>): List<Entry> {
        val rel = relative(dir)
        val rows = under(dir)
        if (rows.isEmpty() && dir.size > 1) throw FileOpException(ErrorKind.NotFound, "no folder $rel")
        val out = ArrayList<Entry>()
        val dirs = LinkedHashMap<String, String>() // lower-case name → name as stored
        for (r in rows) {
            if (r.relativePath.equals(rel, ignoreCase = true)) {
                out += Entry(r.name, false, r.size, r.own)
            } else {
                val sub = r.relativePath.substring(rel.length).substringBefore('/')
                if (sub.isNotEmpty() && sub.lowercase() !in dirs) dirs[sub.lowercase()] = sub
            }
        }
        dirs.values.forEach { out += Entry(it, true, 0, false) }
        return out
    }

    /** MediaStore has no folders of its own; RELATIVE_PATH makes them when a file is written. */
    override fun mkdir(dir: List<String>) {
        relative(dir)
    }

    /**
     * Deletes a file this app can see. For a file of another app, Android either throws or
     * deletes nothing (0 rows, no error); both mean the user has to consent.
     */
    private fun delete(row: Row) {
        val deleted = try {
            resolver.delete(row.uri, null, null)
        } catch (e: SecurityException) {
            0
        }
        if (deleted == 0) {
            needsConsent += row.uri
            throw FileOpException(ErrorKind.NeedsConsent, "needs the user's consent: ${row.relativePath}${row.name}")
        }
    }

    override fun beginWrite(path: List<String>, size: Long, sha256: String): Writer {
        if (path.size < 2) throw FileOpException(ErrorKind.BadRequest, "no file name")
        val rel = relative(path.dropLast(1))
        val name = path.last()
        // Replace = delete, then write anew. A file of another app needs consent first.
        // A finished file first, then an unfinished one of our own (left by a broken link).
        (findFile(path) ?: findFile(path, includePending = true))?.let { delete(it) }

        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.RELATIVE_PATH, rel)
            put(MediaStore.MediaColumns.IS_PENDING, 1)
            mimeOf(name)?.let { put(MediaStore.MediaColumns.MIME_TYPE, it) }
        }
        val uri = try {
            resolver.insert(audio, values)
        } catch (e: IllegalArgumentException) {
            throw FileOpException(ErrorKind.Denied, "MediaStore refused $rel$name: ${e.message}")
        } ?: throw FileOpException(ErrorKind.Io, "MediaStore did not create $rel$name")

        val stream = resolver.openOutputStream(uri, "w")
            ?: run {
                resolver.delete(uri, null, null)
                throw FileOpException(ErrorKind.Io, "could not open $rel$name")
            }
        return object : Writer(size, sha256) {
            override val out: OutputStream = stream
            override fun commit() {
                val done = ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }
                resolver.update(uri, done, null, null)
                // MediaStore picks the final name only now: if the name is taken by a file this
                // app could not see, it becomes "x (1).wav". Never leave such a copy behind.
                val given = resolver.query(uri, arrayOf(MediaStore.MediaColumns.DISPLAY_NAME), null, null)
                    ?.use { if (it.moveToFirst()) it.getString(0) else null }
                if (given != name) {
                    resolver.delete(uri, null, null)
                    throw FileOpException(ErrorKind.Denied, "another file already has the name $rel$name")
                }
            }
            override fun discard() {
                try { resolver.delete(uri, null, null) } catch (_: Exception) {}
            }
        }
    }

    override fun read(path: List<String>): Opened {
        val row = findFile(path) ?: throw FileOpException(ErrorKind.NotFound, "no such file")
        val fd = resolver.openFileDescriptor(row.uri, "r") ?: throw FileOpException(ErrorKind.Io, "could not open")
        // The file's own length; MediaStore's SIZE column can lag behind the file.
        val size = fd.statSize.takeIf { it >= 0 } ?: row.size
        return Opened(size, android.os.ParcelFileDescriptor.AutoCloseInputStream(fd))
    }

    override fun remove(path: List<String>) {
        if (path.size >= 2) {
            findFile(path)?.let {
                delete(it)
                return
            }
        }
        // A folder: delete everything under it. Files of other apps are collected for consent.
        val rows = under(path)
        if (rows.isEmpty()) throw FileOpException(ErrorKind.NotFound, "no such file or folder")
        var refused = 0
        for (r in rows) {
            try {
                delete(r)
            } catch (e: FileOpException) {
                refused++
            }
        }
        if (refused > 0) throw FileOpException(ErrorKind.NeedsConsent, "$refused files need the user's consent")
    }

    private fun mimeOf(name: String): String? {
        val ext = name.substringAfterLast('.', "").lowercase()
        return MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext)?.takeIf { it.startsWith("audio/") }
    }

    companion object {
        const val MUSIC = "Music"
    }
}
