package dev.capitata.mto

import android.content.Context
import android.media.MediaScannerConnection
import android.os.Environment
import android.provider.MediaStore
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.OutputStream

/**
 * `Music/` as plain files, for MTO Link Retro up to Android 10 (docs/aoa-route.md).
 *
 * With the storage permission the app may replace and delete any file there, so nothing
 * needs the user's consent. A file is written under a hidden name (the media scanner skips
 * names that start with a dot), checked, then renamed into place and handed to the scanner,
 * so music apps see it. Deleted files are taken out of MediaStore as well.
 *
 * Paths here include the leading `Music`, as in [MusicStore].
 */
class LegacyMusicStore(context: Context) : Store {
    private val app = context.applicationContext

    @Suppress("DEPRECATION")
    private val root: File = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MUSIC)

    private fun file(path: List<String>): File {
        checkPath(path)
        if (path.isEmpty() || path[0] != MusicStore.MUSIC) throw FileOpException(ErrorKind.Denied, "only Music/ is used")
        return path.drop(1).fold(root) { f, name -> File(f, name) }
    }

    override fun list(dir: List<String>): List<Entry> {
        val d = file(dir)
        if (!d.isDirectory) {
            if (dir.size == 1) return emptyList()
            throw FileOpException(ErrorKind.NotFound, "no folder ${dir.joinToString("/")}")
        }
        val children = d.listFiles() ?: throw FileOpException(ErrorKind.Denied, "cannot read ${dir.joinToString("/")}")
        return children
            .filter { !it.name.endsWith(TMP) }
            .map { Entry(it.name, it.isDirectory, if (it.isFile) it.length() else 0, own = true) }
    }

    override fun mkdir(dir: List<String>) {
        val d = file(dir)
        if (!d.isDirectory && !d.mkdirs()) throw FileOpException(ErrorKind.Denied, "cannot make ${dir.joinToString("/")}")
    }

    override fun beginWrite(path: List<String>, size: Long, sha256: String): Writer {
        if (path.size < 2) throw FileOpException(ErrorKind.BadRequest, "no file name")
        val target = file(path)
        val dir = target.parentFile ?: throw FileOpException(ErrorKind.BadRequest, "no folder")
        if (!dir.isDirectory && !dir.mkdirs()) throw FileOpException(ErrorKind.Denied, "cannot make ${dir.path}")
        val tmp = File(dir, ".${target.name}$TMP")
        val stream = try {
            FileOutputStream(tmp)
        } catch (e: java.io.IOException) {
            throw FileOpException(ErrorKind.Denied, "cannot write ${target.path}: ${e.message}")
        }
        return object : Writer(size, sha256) {
            override val out: OutputStream = stream
            override fun commit() {
                if (target.exists() && !target.delete()) {
                    tmp.delete()
                    throw FileOpException(ErrorKind.Denied, "cannot replace ${target.path}")
                }
                if (!tmp.renameTo(target)) {
                    tmp.delete()
                    throw FileOpException(ErrorKind.Io, "cannot rename to ${target.path}")
                }
                scan(target)
            }
            override fun discard() {
                tmp.delete()
            }
        }
    }

    override fun read(path: List<String>): Opened {
        val f = file(path)
        if (!f.isFile) throw FileOpException(ErrorKind.NotFound, "no such file")
        return Opened(f.length(), FileInputStream(f))
    }

    override fun remove(path: List<String>) {
        if (path.size < 2) throw FileOpException(ErrorKind.Denied, "cannot remove Music/")
        val f = file(path)
        if (!f.exists()) throw FileOpException(ErrorKind.NotFound, "no such file or folder")
        if (!f.deleteRecursively()) throw FileOpException(ErrorKind.Denied, "cannot remove ${f.path}")
        forget(f)
    }

    /** Lets music apps see a new or replaced file. */
    private fun scan(f: File) {
        MediaScannerConnection.scanFile(app, arrayOf(f.path), null, null)
    }

    /** Takes a deleted file, or everything under a deleted folder, out of MediaStore. */
    private fun forget(f: File) {
        val files = MediaStore.Files.getContentUri("external")
        val data = MediaStore.MediaColumns.DATA
        @Suppress("DEPRECATION")
        try {
            app.contentResolver.delete(files, "$data = ? OR $data LIKE ? ESCAPE '\\'", arrayOf(f.path, like(f.path) + "/%"))
        } catch (_: Exception) {
            // The scanner also drops rows of missing files the next time it runs.
        }
    }

    private fun like(s: String) = s.replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_")

    private companion object {
        const val TMP = ".mtotmp"
    }
}
