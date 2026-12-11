package dev.capitata.mto

import android.content.Context
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/**
 * Pairing with a PC (docs/aoa-route.md, protocol 4). The PC shows six digits; the user types
 * them here. When they match, both keep a random key, and every later link is checked with it
 * (HMAC challenge and answer) before any file is read or written.
 */
object Pairing {
    /** How many wrong numbers before the PC has to show a new one. */
    const val MAX_TRIES = 5

    private class Pending(val pcId: String, val pc: String, val key: String, val check: String) {
        var tries = 0
        /** `waiting` / `wrong` / `expired` / `paired` / `canceled`. */
        var state = "waiting"
    }

    @Volatile private var pending: Pending? = null
    private lateinit var appContext: Context
    private val prefs get() = appContext.getSharedPreferences("pairs", Context.MODE_PRIVATE)

    fun init(context: Context) {
        if (!::appContext.isInitialized) appContext = context.applicationContext
    }

    fun key(pcId: String): ByteArray? = prefs.getString(pcId, null)?.let(::unhex)

    /** The phone's "登録を解除": forgets every PC. */
    fun clear() {
        prefs.edit().clear().apply()
    }

    fun nonce(): String = hex(ByteArray(16).also { SecureRandom().nextBytes(it) })

    fun mac(key: ByteArray, msg: String): String {
        val m = Mac.getInstance("HmacSHA256")
        m.init(SecretKeySpec(key, "HmacSHA256"))
        return hex(m.doFinal(msg.toByteArray()))
    }

    /** Same length, compared without leaking where they differ. */
    fun same(a: String, b: String) = MessageDigest.isEqual(a.toByteArray(), b.toByteArray())

    /** The PC's `pair_begin`: it shows the number now; the screen asks for it. */
    @Synchronized
    fun begin(pcId: String, pc: String, key: String, check: String) {
        pending = Pending(pcId, pc, key, check)
        Status.set(State.Pairing(pc, false))
    }

    /** The six digits typed on the phone. */
    @Synchronized
    fun submit(code: String) {
        val p = pending ?: return
        if (p.state != "waiting" && p.state != "wrong") return
        val got = hex(MessageDigest.getInstance("SHA-256").digest("mto-pair:$code:${p.key}".toByteArray()))
        if (same(got, p.check)) {
            prefs.edit().putString(p.pcId, p.key).apply()
            p.state = "paired"
            Status.set(State.Idle)
            return
        }
        p.tries++
        p.state = if (p.tries >= MAX_TRIES) "expired" else "wrong"
        Status.set(State.Pairing(p.pc, true))
    }

    /** "キャンセル" on the phone. */
    @Synchronized
    fun cancelHere() {
        val p = pending ?: return
        p.state = "canceled"
        Status.set(State.Idle)
    }

    /** The PC's `pair_cancel`, or the link ended. */
    @Synchronized
    fun drop() {
        if (pending != null && Status.state is State.Pairing) Status.set(State.Idle)
        pending = null
    }

    /** The PC's `pair_poll`. Returns the answer, and whether this link is now trusted. */
    @Synchronized
    fun poll(): Pair<org.json.JSONObject, Boolean> {
        val p = pending ?: return org.json.JSONObject().put("state", "canceled") to false
        val o = org.json.JSONObject().put("state", p.state).put("tries", p.tries)
        if (p.state == "paired" || p.state == "canceled" || p.state == "expired") pending = null
        return o to (p.state == "paired")
    }

    private fun hex(b: ByteArray) = b.joinToString("") { "%02x".format(it) }
    private fun unhex(s: String): ByteArray? = runCatching {
        ByteArray(s.length / 2) { s.substring(it * 2, it * 2 + 2).toInt(16).toByte() }
    }.getOrNull()
}
