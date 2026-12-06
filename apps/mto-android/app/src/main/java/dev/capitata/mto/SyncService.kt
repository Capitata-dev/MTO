package dev.capitata.mto

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.app.usage.StorageStatsManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.net.Uri
import android.os.Build
import android.os.IBinder
import android.os.storage.StorageManager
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
 * The notification texts are placeholders until the phone app's screens are designed.
 */
class SyncService : Service() {
    @Volatile private var worker: Thread? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        try {
            startForeground(NOTIFY_LINK, notification(getString(R.string.notify_connected)), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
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
        val usb = getSystemService(UsbManager::class.java)
        val music = MusicStore(contentResolver, packageName)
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
                        FileServer(link, music, private, ::info, ::askConsent) { Log.d(TAG, it) }.serve()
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
                    synchronized(lock) { current = null }
                }
            }
            watcher.close()
            finish()
        }.apply { start() }
    }

    private fun finish() {
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    private fun info(): JSONObject {
        val stats = getSystemService(StorageStatsManager::class.java)
        val readMedia = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_AUDIO else Manifest.permission.READ_EXTERNAL_STORAGE
        return JSONObject()
            .put("protocol", FileServer.PROTOCOL)
            .put("model", Build.MODEL)
            .put("manufacturer", Build.MANUFACTURER)
            .put("android", Build.VERSION.RELEASE)
            .put("app", packageManager.getPackageInfo(packageName, 0).versionName)
            .put("free", stats.getFreeBytes(StorageManager.UUID_DEFAULT))
            .put("total", stats.getTotalBytes(StorageManager.UUID_DEFAULT))
            .put("read_media", checkSelfPermission(readMedia) == PackageManager.PERMISSION_GRANTED)
    }

    /**
     * Asks the user once to allow deleting files other routes wrote. Android shows its own
     * dialog. Starting it from the background may be refused, so a notification opens it too.
     */
    private fun askConsent(uris: List<Uri>): Boolean {
        val request = MediaStore.createDeleteRequest(contentResolver, uris)
        val wait = Consent.begin()
        val open = Intent(this, ConsentActivity::class.java)
            .putExtra(ConsentActivity.EXTRA_REQUEST, request)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        try {
            startActivity(open)
        } catch (e: Exception) {
            Log.i(TAG, "could not open the consent dialog directly: ${e.message}")
        }
        val tap = PendingIntent.getActivity(this, 1, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val nm = getSystemService(NotificationManager::class.java)
        nm.notify(NOTIFY_CONSENT, notification(getString(R.string.notify_consent), CHANNEL_CONSENT, tap))
        val granted = wait.await(CONSENT_TIMEOUT_MS)
        nm.cancel(NOTIFY_CONSENT)
        return granted
    }

    private fun notification(text: String, channel: String = CHANNEL_LINK, tap: PendingIntent? = null): Notification {
        val nm = getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(NotificationChannel(CHANNEL_LINK, getString(R.string.channel_link), NotificationManager.IMPORTANCE_LOW))
        nm.createNotificationChannel(NotificationChannel(CHANNEL_CONSENT, getString(R.string.channel_consent), NotificationManager.IMPORTANCE_HIGH))
        val open = tap ?: PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, channel)
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setContentTitle(getString(R.string.app_name))
            .setContentText(text)
            .setContentIntent(open)
            .setOngoing(channel == CHANNEL_LINK)
            .setOnlyAlertOnce(true)
            .build()
    }

    companion object {
        const val APP_ID = "dev.capitata.mto"
        private const val TAG = "MtoSync"
        private const val CHANNEL_LINK = "link"
        private const val CHANNEL_CONSENT = "consent"
        private const val NOTIFY_LINK = 1
        private const val NOTIFY_CONSENT = 2
        private const val CONSENT_TIMEOUT_MS = 5 * 60 * 1000L
        /** Failed opens in a row before the service gives up. */
        private const val MAX_FAILURES = 5
        private const val RETRY_MS = 1000L

        fun start(context: Context, accessory: UsbAccessory) {
            val i = Intent(context, SyncService::class.java).putExtra(UsbManager.EXTRA_ACCESSORY, accessory)
            context.startForegroundService(i)
        }
    }
}
