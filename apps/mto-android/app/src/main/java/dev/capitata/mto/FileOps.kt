package dev.capitata.mto

import java.io.OutputStream
import java.security.MessageDigest

/** Error kinds of the file protocol (docs/aoa-route.md). */
enum class ErrorKind(val wire: String) {
    NotFound("not_found"),
    NeedsConsent("needs_consent"),
    Denied("denied"),
    NoSpace("no_space"),
    Io("io"),
    BadRequest("bad_request"),
}

class FileOpException(val kind: ErrorKind, message: String) : Exception(message)

data class Entry(val name: String, val isDir: Boolean, val size: Long, val own: Boolean)

/**
 * A file opened for reading: its length when it was opened, and its bytes. The body is sent
 * in pieces from [stream], so a large song is never held in memory as a whole.
 */
class Opened(val size: Long, val stream: java.io.InputStream) : java.io.Closeable {
    override fun close() = stream.close()
}

/**
 * A file being written: the body arrives in pieces, then [finish] checks the length and
 * SHA-256 and makes the file visible, or [abort] throws it away.
 */
abstract class Writer(private val expectedSize: Long, private val expectedSha: String) {
    private val digest = MessageDigest.getInstance("SHA-256")
    private var written = 0L
    protected abstract val out: OutputStream

    fun write(data: ByteArray) {
        if (written + data.size > expectedSize) {
            throw FileOpException(ErrorKind.BadRequest, "size is larger than announced")
        }
        try {
            out.write(data)
        } catch (e: java.io.IOException) {
            throw FileOpException(if (isNoSpace(e)) ErrorKind.NoSpace else ErrorKind.Io, e.message ?: "write failed")
        }
        digest.update(data)
        written += data.size
    }

    fun finish() {
        try {
            out.close()
        } catch (e: java.io.IOException) {
            abort()
            throw FileOpException(if (isNoSpace(e)) ErrorKind.NoSpace else ErrorKind.Io, e.message ?: "close failed")
        }
        val sha = digest.digest().joinToString("") { "%02x".format(it) }
        if (written != expectedSize || !sha.equals(expectedSha, ignoreCase = true)) {
            discard()
            throw FileOpException(ErrorKind.Io, "received $written bytes, sha256 $sha; expected $expectedSize, $expectedSha")
        }
        commit()
    }

    fun abort() {
        try { out.close() } catch (_: Exception) {}
        discard()
    }

    /** Makes the finished file visible under its name. */
    protected abstract fun commit()

    /** Removes the unfinished file. */
    protected abstract fun discard()

    private fun isNoSpace(e: java.io.IOException) = e.message?.contains("ENOSPC") == true
}

/** One place files can live: `Music/` (MediaStore) or `.mto/` (inside the app). */
interface Store {
    fun list(dir: List<String>): List<Entry>
    fun mkdir(dir: List<String>)
    fun beginWrite(path: List<String>, size: Long, sha256: String): Writer
    fun read(path: List<String>): Opened
    fun remove(path: List<String>)
}

/** Rejects names that could leave the folder or confuse MediaStore. */
fun checkPath(path: List<String>) {
    for (p in path) {
        if (p.isEmpty() || p == "." || p == ".." || p.any { it == '/' || it == '\\' || it == '\u0000' }) {
            throw FileOpException(ErrorKind.BadRequest, "bad path component: $p")
        }
    }
}
