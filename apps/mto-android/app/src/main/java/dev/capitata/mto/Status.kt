package dev.capitata.mto

import android.content.Context
import android.os.Handler
import android.os.Looper
import org.json.JSONArray
import org.json.JSONObject

/** One album on the screen: how many songs go over, and how many have. */
data class Album(val title: String, val artist: String, val songs: Int, val sent: Int) {
    fun toJson(): JSONObject =
        JSONObject().put("title", title).put("artist", artist).put("songs", songs).put("sent", sent)

    companion object {
        fun list(a: JSONArray?): List<Album> = if (a == null) emptyList() else List(a.length()) {
            val o = a.getJSONObject(it)
            Album(o.optString("title"), o.optString("artist"), o.optInt("songs"), o.optInt("sent"))
        }
    }
}

/** What the phone is doing with the PC. The screen and the notification show this. */
sealed class State {
    /** Not connected (or connected and not syncing). */
    data object Idle : State()
    /** The PC asked to sync; it starts at [startsAt] unless the user skips. */
    data class Waiting(val pc: String, val startsAt: Long) : State()
    /** "今回は同期しない": no sync until the cable is pulled, or "今すぐ同期". */
    data class Skipped(val pc: String) : State()
    data class Syncing(val pc: String, val done: Int, val total: Int, val leftSecs: Long?, val albums: List<Album>) : State()
    /** Android's dialog for songs other routes wrote is up or about to be. */
    data class Consent(val pc: String, val replace: Int, val delete: Int) : State()
    data class Done(val pc: String, val at: Long, val added: Int, val removed: Int, val bytes: Long, val albums: List<Album>) : State()
    data class Canceled(val pc: String, val done: Int, val total: Int) : State()
    /** A new PC: the user types the six digits it shows. [wrong] after a wrong number. */
    data class Pairing(val pc: String, val wrong: Boolean) : State()
}

/**
 * The state shared by [SyncService] (which talks to the PC) and the screens.
 * Listeners are called on the main thread.
 */
object Status {
    private val main = Handler(Looper.getMainLooper())
    private val listeners = mutableListOf<(State) -> Unit>()

    @Volatile var state: State = State.Idle
        private set

    /** The user pressed "中止"; told to the PC with the next `status` answer. */
    @Volatile var cancelAsked = false

    /** The user pressed "今すぐ同期" while [State.Waiting] or [State.Skipped]. */
    @Volatile private var goNow = false
    /** The PC already got "go" while idle (the user pressed "今すぐ同期" after skipping); its hello starts at once. */
    @Volatile private var goPending = false

    fun set(s: State) {
        state = s
        main.post { listeners.toList().forEach { it(s) } }
    }

    fun listen(l: (State) -> Unit) {
        listeners += l
        l(state)
    }

    fun unlisten(l: (State) -> Unit) {
        listeners -= l
    }

    /** "今回は同期しない" (on the phone or from the PC): holds until "今すぐ同期" or the cable is pulled. */
    @Synchronized
    fun skip() {
        val s = state
        if (s is State.Waiting) set(State.Skipped(s.pc))
    }

    fun syncNow() {
        goNow = true
    }

    fun cancel() {
        cancelAsked = true
    }

    /**
     * The PC's `hello`: starts the countdown of [delaySecs] (shown on the screen). A phone that
     * is already in "今回は同期しない" stays there. The PC then asks [poll] until it says "go".
     * [now]: the user pressed sync on the PC, so it starts at once, without the countdown.
     */
    @Synchronized
    fun hello(pc: String, delaySecs: Int, now: Boolean = false) {
        cancelAsked = false
        goNow = false
        if (state is State.Syncing) {
            goPending = true
            return
        }
        goPending = false
        if (now) {
            set(State.Syncing(pc, 0, 0, null, emptyList()))
            goPending = true
            return
        }
        if (state is State.Skipped) {
            set(State.Skipped(pc))
            return
        }
        set(State.Waiting(pc, System.currentTimeMillis() + delaySecs * 1000L))
    }

    /**
     * The PC's `poll`: where the countdown is. `go` when it ran out or the user pressed
     * "今すぐ同期" (the screen turns to syncing), `skipped` while "今回は同期しない" holds,
     * `waiting` with the milliseconds left, or `idle` when no sync is asked.
     */
    @Synchronized
    fun poll(): JSONObject {
        val s = state
        if (goPending && s is State.Syncing) {
            goPending = false
            return JSONObject().put("state", "go")
        }
        val pc = when (s) {
            is State.Waiting -> s.pc
            is State.Skipped -> s.pc
            else -> null
        }
        if (pc != null && (goNow || (s is State.Waiting && System.currentTimeMillis() >= s.startsAt))) {
            goNow = false
            set(State.Syncing(pc, 0, 0, null, emptyList()))
            return JSONObject().put("state", "go")
        }
        return when (s) {
            is State.Waiting -> JSONObject().put("state", "waiting").put("left_ms", (s.startsAt - System.currentTimeMillis()).coerceAtLeast(0))
            is State.Skipped -> JSONObject().put("state", "skipped")
            else -> JSONObject().put("state", "idle")
        }
    }

    /** The PC's `decide`: its own "今すぐ同期" (true) or "今回は同期しない" (false). */
    fun decide(go: Boolean) {
        if (go) syncNow() else skip()
    }
}

/** Settings and what the idle screen shows, kept between runs. */
class Prefs(context: Context) {
    private val p = context.getSharedPreferences("mto", Context.MODE_PRIVATE)

    /** Seconds from the PC's `hello` to the start. 0 = at once. */
    var delaySecs: Int
        get() = p.getInt("delay", DEFAULT_DELAY)
        set(v) = p.edit().putInt("delay", v).apply()

    /** The PC this phone last synced with. */
    var pc: String?
        get() = p.getString("pc", null)
        set(v) = p.edit().putString("pc", v).apply()

    /** The last finished sync, for the idle screen. */
    var lastDone: State.Done?
        get() {
            val s = p.getString("last", null) ?: return null
            return try {
                val o = JSONObject(s)
                State.Done(o.getString("pc"), o.getLong("at"), o.getInt("added"), o.getInt("removed"), o.getLong("bytes"), Album.list(o.optJSONArray("albums")))
            } catch (e: Exception) {
                null
            }
        }
        set(v) {
            if (v == null) {
                p.edit().remove("last").apply()
                return
            }
            val albums = JSONArray().apply { v.albums.forEach { put(it.toJson()) } }
            val o = JSONObject().put("pc", v.pc).put("at", v.at).put("added", v.added).put("removed", v.removed).put("bytes", v.bytes).put("albums", albums)
            p.edit().putString("last", o.toString()).apply()
        }

    fun forget() {
        p.edit().remove("pc").remove("last").apply()
    }

    companion object {
        const val DEFAULT_DELAY = 5
        val DELAYS = intArrayOf(0, 5, 10, 30)
    }
}
