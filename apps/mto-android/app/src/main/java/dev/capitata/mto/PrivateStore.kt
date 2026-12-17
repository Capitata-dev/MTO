package dev.capitata.mto

import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.OutputStream

/**
 * `.mto/` kept inside the app's own storage: the device marker and the sync record.
 * MediaStore cannot hold them (`Music/` takes audio only), and no other app needs them.
 * They go away when the app is uninstalled.
 */
class PrivateStore(filesDir: File) : Store {
    /** The folder that stands for `.mto/`. */
    private val root = File(filesDir, "dotmto")

    private fun file(path: List<String>): File {
        checkPath(path)
        return path.fold(root) { f, name -> File(f, name) }
    }

    override fun list(dir: List<String>): List<Entry> {
        val d = file(dir)
        if (!d.isDirectory) {
            if (dir.isEmpty()) return emptyList()
            throw FileOpException(ErrorKind.NotFound, "no folder .mto/${dir.joinToString("/")}")
        }
        return d.listFiles().orEmpty()
            .filter { !it.name.endsWith(TMP) }
            .map { Entry(it.name, it.isDirectory, if (it.isFile) it.length() else 0, own = true) }
    }

    fun exists(): Boolean = root.isDirectory

    /** "登録を解除": forgets the device marker and the sync record. The songs stay. */
    fun clear() {
        root.deleteRecursively()
    }

    /** Songs MTO put on the phone, from the sync record: (count, bytes). */
    fun recorded(): Pair<Int, Long> {
        val f = File(root, "manifest.json")
        if (!f.isFile) return 0 to 0L
        return try {
            val files = org.json.JSONObject(f.readText()).optJSONObject("files") ?: return 0 to 0L
            var bytes = 0L
            for (k in files.keys()) bytes += files.getJSONObject(k).optLong("size")
            files.length() to bytes
        } catch (e: Exception) {
            0 to 0L
        }
    }

    override fun mkdir(dir: List<String>) {
        val d = file(dir)
        if (d.isFile) throw FileOpException(ErrorKind.Denied, "a file has this name")
        d.mkdirs()
    }

    override fun beginWrite(path: List<String>, size: Long, sha256: String): Writer {
        if (path.isEmpty()) throw FileOpException(ErrorKind.BadRequest, "no file name")
        val target = file(path)
        if (!target.parentFile!!.isDirectory) throw FileOpException(ErrorKind.NotFound, "no such folder")
        val tmp = File(target.parentFile, target.name + TMP)
        val stream = FileOutputStream(tmp)
        return object : Writer(size, sha256) {
            override val out: OutputStream = stream
            override fun commit() {
                if (!tmp.renameTo(target)) {
                    tmp.delete()
                    throw FileOpException(ErrorKind.Io, "could not rename")
                }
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
        val f = file(path)
        if (!f.exists()) throw FileOpException(ErrorKind.NotFound, "no such file")
        if (!f.deleteRecursively()) throw FileOpException(ErrorKind.Io, "could not delete")
    }

    private companion object {
        const val TMP = ".mtopart"
    }
}
