package dev.capitata.mto

import dev.capitata.aoalink.AccessoryLink
import dev.capitata.aoalink.Event
import org.json.JSONArray
import org.json.JSONObject

/**
 * Serves the MTO file protocol, version 4 (docs/aoa-route.md), on an introduced link.
 *
 * One request per stream: the first DATA frame on a new stream is the request header
 * (JSON), more DATA frames are the body (`write` only), END closes the request. The
 * answer goes back on the same stream: a header frame, a body (`read` only), END.
 *
 * Paths are lists of names from the top: `["Music", …]` goes to MediaStore, `[".mto", …]`
 * to the app's own storage, and `[]` lists both.
 */
class FileServer(
    private val link: AccessoryLink,
    private val music: Store,
    private val private: PrivateStore,
    private val info: () -> JSONObject,
    private val askConsent: (List<android.net.Uri>) -> Boolean,
    private val onActivity: (String) -> Unit,
    /** `hello`: the PC's name, and `now` (the user pressed sync on the PC); starts the countdown. */
    private val hello: (String, Boolean) -> JSONObject = { _, _ -> JSONObject().put("delay_secs", 0) },
    /** `poll`: where the countdown is (`waiting` / `skipped` / `go` / `idle`). */
    private val poll: () -> JSONObject = { JSONObject().put("state", "go") },
    /** `decide`: the PC's "今すぐ同期" (true) or "今回は同期しない" (false). */
    private val decide: (Boolean) -> Unit = {},
    /** `status`: the progress in, whether the user pressed "中止" out. */
    private val status: (JSONObject) -> Boolean = { false },
    /** `consent` is about to ask: songs to replace and to delete. */
    private val onConsent: (Int, Int) -> Unit = { _, _ -> },
) {
    /** Writes and removes refused for consent since the last `consent`. */
    private var replaceAsked = 0
    private var deleteAsked = 0

    private class Request(val stream: UInt, val header: JSONObject) {
        var writer: Writer? = null
        var error: FileOpException? = null
    }

    private var current: Request? = null

    /** Checked with the key of a paired PC (or just paired). Until then only these ops answer. */
    private var trusted = false
    private var authPc: String? = null
    private var authNonce: String? = null
    private val open = setOf("info", "auth_begin", "auth", "pair_begin", "pair_poll", "pair_cancel")

    /** Runs until the PC says BYE. Throws when the link breaks. */
    fun serve() {
        try {
            while (true) {
                when (val e = link.receive()) {
                    is Event.Data -> data(e.stream, e.payload)
                    is Event.End -> end(e.stream)
                    is Event.Bye -> return
                }
            }
        } finally {
            // A write cut off by BYE, a pulled cable or a broken link: throw the unfinished
            // file away, so no pending MediaStore entry or `.mtopart` file is left behind.
            current?.writer?.abort()
            current = null
        }
    }

    private fun data(stream: UInt, payload: ByteArray) {
        val cur = current
        if (cur == null || cur.stream != stream) {
            // A new request. An unfinished one is given up.
            cur?.writer?.abort()
            val header = try {
                JSONObject(String(payload, Charsets.UTF_8))
            } catch (e: Exception) {
                current = Request(stream, JSONObject()).apply {
                    error = FileOpException(ErrorKind.BadRequest, "header is not JSON")
                }
                return
            }
            val req = Request(stream, header)
            current = req
            if (header.optString("op") == "write") {
                // Check pairing before touching storage: beginWrite replaces a file of the
                // same name, and the body would be written, before handle() sees the request.
                if (!trusted) {
                    req.error = FileOpException(ErrorKind.Denied, "not paired")
                    return
                }
                try {
                    val path = path(header)
                    onActivity(path.joinToString("/"))
                    req.writer = store(path).beginWrite(path, header.getLong("size"), header.getString("sha256"))
                } catch (e: FileOpException) {
                    if (e.kind == ErrorKind.NeedsConsent) replaceAsked++
                    req.error = e
                } catch (e: Exception) {
                    req.error = FileOpException(ErrorKind.BadRequest, e.message ?: "bad write request")
                }
            }
            return
        }
        // Body of a write.
        val w = cur.writer ?: return // already failed; the rest is dropped
        try {
            w.write(payload)
        } catch (e: FileOpException) {
            w.abort()
            cur.writer = null
            cur.error = e
        }
    }

    private fun end(stream: UInt) {
        val req = current?.takeIf { it.stream == stream }
        current = null
        if (req == null) {
            // END without a header: an empty request.
            link.send(stream, error(FileOpException(ErrorKind.BadRequest, "empty request")).toString().toByteArray())
            link.end(stream)
            return
        }
        // Work out the answer first; only sending it may fail because of the link.
        val (header, body) = try {
            req.error?.let { throw it }
            handle(req)
        } catch (e: FileOpException) {
            error(e) to null
        } catch (e: SecurityException) {
            error(FileOpException(ErrorKind.Denied, e.message ?: "denied")) to null
        } catch (e: java.io.IOException) {
            error(FileOpException(ErrorKind.Io, e.message ?: "I/O error")) to null
        } catch (e: RuntimeException) {
            // Anything else from Android (e.g. IllegalArgumentException from MediaStore):
            // answer it, so the PC does not wait for nothing.
            error(FileOpException(ErrorKind.Io, "${e.javaClass.simpleName}: ${e.message}")) to null
        }
        // A write that was refused or failed (for example not paired) leaves nothing behind.
        if (!header.optBoolean("ok")) req.writer?.abort()
        try {
            link.send(stream, header.toString().toByteArray())
            if (body != null) sendBody(stream, body)
            link.end(stream)
        } finally {
            body?.close()
        }
    }

    /**
     * Sends a file's bytes in pieces. If reading fails part way, the stream simply ends: the
     * header already went out, and the PC sees that fewer bytes than `size` arrived.
     */
    private fun sendBody(stream: UInt, body: Opened) {
        val buf = ByteArray(BODY_CHUNK)
        while (true) {
            val n = try {
                body.stream.read(buf)
            } catch (e: Exception) {
                return
            }
            if (n < 0) return
            if (n > 0) link.send(stream, if (n == buf.size) buf else buf.copyOf(n))
        }
    }

    /** Returns the answer header (with `ok`) and, for `read`, the opened file to send. */
    private fun handle(req: Request): Pair<JSONObject, Opened?> {
        val h = req.header
        if (!trusted && h.optString("op") !in open) throw FileOpException(ErrorKind.Denied, "not paired")
        return when (h.optString("op")) {
            "auth_begin" -> {
                val pcId = h.optString("pc_id")
                if (Pairing.key(pcId) == null) {
                    ok(JSONObject().put("paired", false)) to null
                } else {
                    authPc = pcId
                    val n = Pairing.nonce()
                    authNonce = n
                    ok(JSONObject().put("paired", true).put("nonce", n)) to null
                }
            }
            "auth" -> {
                val key = authPc?.let { Pairing.key(it) }
                val n = authNonce
                authNonce = null
                if (key == null || n == null || !Pairing.same(Pairing.mac(key, "mto-auth-pc:$n"), h.optString("mac"))) {
                    throw FileOpException(ErrorKind.Denied, "wrong key")
                }
                trusted = true
                ok(JSONObject().put("mac", Pairing.mac(key, "mto-auth-phone:$n"))) to null
            }
            "pair_begin" -> {
                Pairing.begin(h.getString("pc_id"), h.optString("pc").ifBlank { "PC" }, h.getString("key"), h.getString("check"))
                ok(JSONObject()) to null
            }
            "pair_poll" -> {
                val (a, paired) = Pairing.poll()
                if (paired) trusted = true
                ok(a) to null
            }
            "pair_cancel" -> {
                Pairing.drop()
                ok(JSONObject()) to null
            }
            "info" -> ok(info()) to null
            "list" -> {
                val path = path(h)
                val entries = if (path.isEmpty()) {
                    buildList {
                        add(Entry(MusicStore.MUSIC, true, 0, false))
                        if (private.exists()) add(Entry(MARKER_DIR, true, 0, true))
                    }
                } else {
                    store(path).list(path)
                }
                val arr = JSONArray()
                for (e in entries) {
                    arr.put(JSONObject().put("name", e.name).put("dir", e.isDir).put("size", e.size).put("own", e.own))
                }
                ok(JSONObject().put("entries", arr)) to null
            }
            "mkdir" -> {
                val path = path(h)
                if (path.isNotEmpty()) store(path).mkdir(path)
                ok(JSONObject()) to null
            }
            "write" -> {
                val w = req.writer ?: throw FileOpException(ErrorKind.BadRequest, "no writer")
                w.finish()
                ok(JSONObject()) to null
            }
            "read" -> {
                val path = path(h)
                val opened = store(path).read(path)
                ok(JSONObject().put("size", opened.size)) to opened
            }
            "remove" -> {
                val path = path(h)
                if (path.isEmpty()) throw FileOpException(ErrorKind.Denied, "cannot remove the top")
                onActivity(path.joinToString("/"))
                try {
                    store(path).remove(path)
                } catch (e: FileOpException) {
                    if (e.kind == ErrorKind.NeedsConsent) deleteAsked++
                    throw e
                }
                ok(JSONObject()) to null
            }
            "consent" -> {
                val pending = (music as? MusicStore)?.needsConsent
                val uris = pending?.toList().orEmpty()
                if (uris.isNotEmpty()) onConsent(replaceAsked, deleteAsked)
                replaceAsked = 0
                deleteAsked = 0
                val granted = uris.isNotEmpty() && askConsent(uris)
                if (granted) pending?.clear()
                ok(JSONObject().put("asked", uris.size).put("granted", granted)) to null
            }
            "hello" -> ok(hello(h.optString("pc"), h.optBoolean("now"))) to null
            "poll" -> ok(poll()) to null
            "decide" -> {
                decide(h.optBoolean("go"))
                ok(JSONObject()) to null
            }
            "status" -> ok(JSONObject().put("cancel", status(h))) to null
            else -> throw FileOpException(ErrorKind.BadRequest, "unknown op: ${h.optString("op")}")
        }
    }

    private fun path(h: JSONObject): List<String> {
        val a = h.optJSONArray("path") ?: throw FileOpException(ErrorKind.BadRequest, "no path")
        val p = List(a.length()) { a.getString(it) }
        checkPath(p)
        return p
    }

    private fun store(path: List<String>): Store = when (path.firstOrNull()) {
        MusicStore.MUSIC -> music
        MARKER_DIR -> PrivateView(private)
        else -> throw FileOpException(ErrorKind.Denied, "only Music/ and .mto/ are used")
    }

    private fun ok(o: JSONObject) = o.put("ok", true)

    private fun error(e: FileOpException): JSONObject =
        JSONObject().put("ok", false).put("kind", e.kind.wire).put("message", e.message ?: "")

    /** [PrivateStore] takes paths below `.mto/`; this strips the leading `.mto`. */
    private class PrivateView(private val s: PrivateStore) : Store {
        override fun list(dir: List<String>) = s.list(dir.drop(1))
        override fun mkdir(dir: List<String>) = s.mkdir(dir.drop(1))
        override fun beginWrite(path: List<String>, size: Long, sha256: String) = s.beginWrite(path.drop(1), size, sha256)
        override fun read(path: List<String>) = s.read(path.drop(1))
        override fun remove(path: List<String>) {
            if (path.size == 1) {
                // `.mto` itself: everything inside.
                s.list(emptyList()).forEach { s.remove(listOf(it.name)) }
            } else {
                s.remove(path.drop(1))
            }
        }
    }

    companion object {
        const val MARKER_DIR = ".mto"
        /** 4: pairing (`auth_*`, `pair_*`); nothing else answers before it. */
        const val PROTOCOL = 4
        /** Piece size when sending a file's bytes; aoa-link splits larger sends anyway. */
        private const val BODY_CHUNK = 64 * 1024
    }
}
