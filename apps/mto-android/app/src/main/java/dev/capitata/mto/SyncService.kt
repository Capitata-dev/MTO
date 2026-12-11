package dev.capitata.mto

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.net.Uri
import android.os.Build
import android.os.IBinder
import android.provider.MediaStore
import android.util.Log
import dev.capitata.aoalink.AccessoryLink
import dev.capitata.aoalink.DetachWatcher
import dev.capitata.aoalink.sameAccessory
import org.json.JSONObject
import java.net.SocketTimeoutException

/**
 * Holds the AOA link while the PC syncs, as a foreground service (type connectedDevice),
 * so the sync goes on with the screen off or another app in front.
 *
 * The notification follows [Status] (design/ui-text.md, "通知").
 */
class SyncService : Service() {
    @Volatile private var worker: Thread? = null
    private lateinit var prefs: Prefs
    private val ticker = android.os.Handler(android.os.Looper.getMainLooper())
    private val onState: (State) -> Unit = { s ->
        ticker.removeCallbacksAndMessages(null)
        update(s)
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        Pairing.init(this)
        prefs = Prefs(this)
    }

    override fun onDestroy() {
        Status.unlisten(onState)
        ticker.removeCallbacksAndMessages(null)
        super.onDestroy()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // Buttons in the notification.
        when (intent?.action) {
            ACTION_SKIP -> { Status.skip(); return START_NOT_STICKY }
            ACTION_GO -> { Status.syncNow(); return START_NOT_STICKY }
            ACTION_CANCEL -> { Status.cancel(); return START_NOT_STICKY }
        }
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(NOTIFY_LINK, build(Status.state), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
            } else {
                startForeground(NOTIFY_LINK, build(Status.state))
            }
            Status.unlisten(onState)
            Status.listen(onState)
        } catch (e: Exception) {
            Log.e(TAG, "cannot start foreground service", e)
            stopSelf()
            return START_NOT_STICKY
        }
        @Suppress("DEPRECATION")
        val accessory: UsbAccessory? = intent?.getParcelableExtra(UsbManager.EXTRA_ACCESSORY)
        if (accessory != null) open(accessory) else if (worker?.isAlive != true) finish()
        return START_NOT_STICKY
    }

    /**
     * Serves PC sessions one after another while the accessory stays attached. After a BYE
     * the phone may stay in accessory mode, and Android does not announce it again, so the
     * app opens the accessory again and waits for the next HELLO. (Android ends accessory
     * mode when the PC configures USB again more than 10 s after the switch; then the
     * accessory is detached and the service ends.)
     */
    private fun open(accessory: UsbAccessory) {
        if (worker?.isAlive == true) return
        val usb = getSystemService(USB_SERVICE) as UsbManager
        val music: Store = if (Compat.legacyMusic) LegacyMusicStore(this) else MusicStore(contentResolver, packageName)
        val private = PrivateStore(filesDir)
        // The link being served now. Closed when the cable is pulled: a read on it may not
        // return by itself, and while it stays open Android does not enter accessory mode
        // again, so the next sync could not start.
        var current: AccessoryLink? = null
        val lock = Any()
        val watcher = DetachWatcher(this, accessory) {
            Log.i(TAG, "accessory detached")
            synchronized(lock) { current?.close() }
        }
        worker = Thread {
            var failures = 0
            while (failures < MAX_FAILURES && !watcher.detached) {
                // Gone from the list = unplugged (or back to another USB mode).
                val acc = usb.accessoryList?.firstOrNull { sameAccessory(it, accessory) } ?: break
                val fd = try {
                    usb.openAccessory(acc)
                } catch (e: SecurityException) {
                    Log.e(TAG, "no permission for the accessory", e)
                    break
                }
                if (fd == null) {
                    failures++
                    Thread.sleep(RETRY_MS)
                    continue
                }
                val opened = AccessoryLink(fd, APP_ID)
                synchronized(lock) {
                    if (watcher.detached) opened.close()
                    current = opened
                }
                try {
                    opened.use { link ->
                        val hello = link.accept()
                        Log.i(TAG, "handshake done (${hello.app} v${hello.protocol})")
                        var pc = prefs.pc ?: "PC"
                        var last: State = State.Idle
                        FileServer(
                            link, music, private, ::info, { uris ->
                                val ok = askConsent(uris)
                                Status.set(last)
                                ok
                            },
                            // The PC also reads (the manifest, the free space) while it only shows the phone,
                            // so activity alone does not mean a sync; `hello` starts one.
                            onActivity = { Log.d(TAG, it) },
                            hello = { name, now ->
                                pc = name.ifBlank { "PC" }
                                prefs.pc = pc
                                val delay = if (now) 0 else prefs.delaySecs
                                Status.hello(pc, delay, now)
                                JSONObject().put("delay_secs", delay)
                            },
                            poll = { Status.poll() },
                            decide = { Status.decide(it) },
                            status = { h ->
                                val albums = Album.list(h.optJSONArray("albums"))
                                val s = when (h.optString("state")) {
                                    "done" -> State.Done(pc, System.currentTimeMillis(), h.optInt("added"), h.optInt("removed"), h.optLong("bytes"), albums)
                                        .also { prefs.lastDone = it }
                                    "canceled" -> State.Canceled(pc, h.optInt("done"), h.optInt("total"))
                                    else -> State.Syncing(pc, h.optInt("done"), h.optInt("total"), if (h.isNull("left_secs")) null else h.optLong("left_secs"), albums)
                                }
                                last = s
                                Status.set(s)
                                val c = Status.cancelAsked
                                Status.cancelAsked = false
                                c
                            },
                            onConsent = { r, d -> Status.set(State.Consent(pc, r, d)) },
                        ).serve()
                        Pairing.drop()
                        // The PC said BYE. A finished sync stays on the screen until the cable is pulled.
                        if (Status.state !is State.Done && Status.state !is State.Canceled) Status.set(State.Idle)
                    }
                    failures = 0
                } catch (e: SocketTimeoutException) {
                    // No HELLO within a minute: the PC is not syncing now. The link is
                    // closed; open the accessory again and keep waiting while it is attached.
                    Log.i(TAG, "no HELLO yet; waiting again")
                } catch (e: Exception) {
                    // The PC reset the USB connection, or the cable was pulled.
                    Log.i(TAG, "link ended: ${e.message}")
                    failures++
                    Thread.sleep(RETRY_MS)
                } finally {
                    Pairing.drop()
                    synchronized(lock) { current = null }
                }
            }
            watcher.close()
            finish()
        }.apply { start() }
    }

    private fun finish() {
        Status.set(State.Idle)
        if (Build.VERSION.SDK_INT >= 24) {
            stopForeground(STOP_FOREGROUND_REMOVE)
        } else {
            @Suppress("DEPRECATION")
            stopForeground(true)
        }
        stopSelf()
    }

    private fun info(): JSONObject {
        val (free, total) = Compat.storage(this)
        return JSONObject()
            .put("protocol", FileServer.PROTOCOL)
            .put("model", Build.MODEL)
            .put("manufacturer", Build.MANUFACTURER)
            .put("android", Build.VERSION.RELEASE)
            .put("app", packageManager.getPackageInfo(packageName, 0).versionName)
            .put("free", free)
            .put("total", total)
            .put("read_media", Compat.musicGranted(this))
    }

    /**
     * Asks the user once to allow deleting files other routes wrote. Android shows its own
     * dialog. Starting it from the background may be refused, so a notification opens it too.
     */
    private fun askConsent(uris: List<Uri>): Boolean {
        // Only MusicStore (Android 11 and later) collects files that need consent.
        if (Build.VERSION.SDK_INT < 30) return false
        val request = MediaStore.createDeleteRequest(contentResolver, uris)
        val wait = Consent.begin()
        val open = Intent(this, ConsentActivity::class.java)
            .putExtra(ConsentActivity.EXTRA_REQUEST, request)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        consentIntent = open
        try {
            startActivity(open)
        } catch (e: Exception) {
            Log.i(TAG, "could not open the consent dialog directly: ${e.message}")
        }
        val tap = PendingIntent.getActivity(this, 1, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val nm = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
        val st = Status.state as? State.Consent
        nm.notify(
            NOTIFY_CONSENT,
            notification(
                getString(R.string.n_consent_title),
                getString(R.string.n_consent_text, st?.let { it.replace + it.delete } ?: uris.size),
                CHANNEL_CONSENT, tap,
                actions = listOf(actionOf(getString(R.string.consent_button), tap)),
            ),
        )
        val granted = wait.await(CONSENT_TIMEOUT_MS)
        consentIntent = null
        nm.cancel(NOTIFY_CONSENT)
        return granted
    }

    /** Shows [s] in the ongoing notification. The countdown is redrawn every second. */
    private fun update(s: State) {
        (getSystemService(NOTIFICATION_SERVICE) as NotificationManager).notify(NOTIFY_LINK, build(s))
        if (s is State.Waiting && System.currentTimeMillis() < s.startsAt) {
            ticker.postDelayed({ update(s) }, 1000)
        }
    }

    private fun build(s: State): Notification {
        fun action(label: Int, what: String) = actionOf(
            getString(label),
            PendingIntent.getService(this, what.hashCode(), Intent(this, SyncService::class.java).setAction(what), PendingIntent.FLAG_IMMUTABLE),
        )
        val pc = (s as? State.Waiting)?.pc ?: (s as? State.Syncing)?.pc ?: prefs.pc ?: "PC"
        return when (s) {
            is State.Waiting -> {
                val secs = ((s.startsAt - System.currentTimeMillis() + 999) / 1000).toInt().coerceAtLeast(0)
                notification(getString(R.string.n_waiting_title, pc), getString(R.string.n_waiting_text, secs), actions = listOf(action(R.string.skip, ACTION_SKIP)))
            }
            is State.Skipped -> notification(getString(R.string.n_skipped_title), getString(R.string.n_skipped_text), actions = listOf(action(R.string.sync_now, ACTION_GO)))
            is State.Syncing -> {
                val pct = if (s.total > 0) s.done * 100 / s.total else 0
                val text = when {
                    s.total == 0 -> null
                    s.leftSecs != null -> getString(R.string.n_syncing_left, s.done, s.total, Fmt.left(this, s.leftSecs))
                    else -> getString(R.string.progress, s.done, s.total)
                }
                notification(getString(R.string.n_syncing_title, pc), text, actions = listOf(action(R.string.cancel, ACTION_CANCEL)), progress = if (s.total > 0) pct else -1)
            }
            is State.Consent -> notification(getString(R.string.n_consent_title), getString(R.string.n_consent_text, s.replace + s.delete))
            is State.Done -> notification(getString(R.string.n_done_title), doneDetail(s))
            is State.Canceled -> notification(getString(R.string.n_canceled_title), getString(R.string.n_canceled_text, s.done, s.total))
            is State.Pairing -> notification(getString(R.string.n_pair_title, s.pc), getString(R.string.pair_hint))
            State.Idle -> notification(getString(R.string.n_connected, pc), null)
        }
    }

    private fun doneDetail(s: State.Done): String {
        if (s.added == 0 && s.removed == 0) return getString(R.string.n_done_none)
        val head = getString(R.string.n_done_added, s.added, Fmt.size(s.bytes))
        return if (s.removed > 0) getString(R.string.done_detail, head, s.removed) else head
    }

    private fun notification(
        title: String,
        text: String?,
        channel: String = CHANNEL_LINK,
        tap: PendingIntent? = null,
        actions: List<Notification.Action> = emptyList(),
        progress: Int = -1,
    ): Notification {
        val builder = if (Build.VERSION.SDK_INT >= 26) {
            val nm = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
            nm.createNotificationChannel(NotificationChannel(CHANNEL_LINK, getString(R.string.channel_link), NotificationManager.IMPORTANCE_LOW))
            nm.createNotificationChannel(NotificationChannel(CHANNEL_CONSENT, getString(R.string.channel_consent), NotificationManager.IMPORTANCE_HIGH))
            Notification.Builder(this, channel)
        } else {
            // No channels yet: the priority stands for the channel's importance.
            @Suppress("DEPRECATION")
            Notification.Builder(this).setPriority(if (channel == CHANNEL_CONSENT) Notification.PRIORITY_HIGH else Notification.PRIORITY_LOW)
        }
        val open = tap ?: PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return builder
            .setSmallIcon(R.drawable.ic_sync)
            .setContentTitle(title)
            .setContentText(text)
            .setContentIntent(open)
            .setOngoing(channel == CHANNEL_LINK)
            .setOnlyAlertOnce(true)
            .apply {
                actions.forEach { addAction(it) }
                if (progress >= 0) setProgress(100, progress, false)
            }
            .build()
    }

    /** A notification button without an icon (Android 5.0 and 6.0 have only the builder that takes an icon id). */
    private fun actionOf(label: String, tap: PendingIntent): Notification.Action =
        if (Build.VERSION.SDK_INT >= 23) {
            Notification.Action.Builder(null, label, tap).build()
        } else {
            @Suppress("DEPRECATION")
            Notification.Action.Builder(0, label, tap).build()
        }

    companion object {
        const val APP_ID = "dev.capitata.mto"
        private const val ACTION_SKIP = "dev.capitata.mto.SKIP"
        private const val ACTION_GO = "dev.capitata.mto.GO"
        private const val ACTION_CANCEL = "dev.capitata.mto.CANCEL"
        private const val TAG = "MtoSync"
        private const val CHANNEL_LINK = "link"
        private const val CHANNEL_CONSENT = "consent"
        private const val NOTIFY_LINK = 1
        private const val NOTIFY_CONSENT = 2
        private const val CONSENT_TIMEOUT_MS = 5 * 60 * 1000L
        /** Failed opens in a row before the service gives up. */
        private const val MAX_FAILURES = 5
        private const val RETRY_MS = 1000L

        /** Opens Android's consent dialog while one is waiting (the screen's "確認…"). */
        @Volatile var consentIntent: Intent? = null

        fun start(context: Context, accessory: UsbAccessory) {
            val i = Intent(context, SyncService::class.java).putExtra(UsbManager.EXTRA_ACCESSORY, accessory)
            if (Build.VERSION.SDK_INT >= 26) context.startForegroundService(i) else context.startService(i)
        }
    }
}
