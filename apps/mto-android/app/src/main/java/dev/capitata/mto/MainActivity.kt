package dev.capitata.mto

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.widget.TextView

/**
 * Placeholder screen: only the app name, until the screens are designed together
 * (docs/aoa-route.md). It asks for the permissions and starts [SyncService] when Android
 * opens it for the PC (USB_ACCESSORY_ATTACHED).
 */
class MainActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(TextView(this).apply {
            text = getString(R.string.app_name)
            gravity = Gravity.CENTER
            textSize = 20f
        })
        askPermissions()
        attached(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        attached(intent)
    }

    private fun attached(intent: Intent) {
        if (intent.action != UsbManager.ACTION_USB_ACCESSORY_ATTACHED) return
        @Suppress("DEPRECATION")
        val accessory: UsbAccessory = intent.getParcelableExtra(UsbManager.EXTRA_ACCESSORY) ?: return
        SyncService.start(this, accessory)
    }

    /** Reading songs other routes wrote, and the sync notification. */
    private fun askPermissions() {
        val wanted = buildList {
            if (Build.VERSION.SDK_INT >= 33) {
                add(Manifest.permission.READ_MEDIA_AUDIO)
                add(Manifest.permission.POST_NOTIFICATIONS)
            } else {
                add(Manifest.permission.READ_EXTERNAL_STORAGE)
            }
        }.filter { checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        if (wanted.isNotEmpty()) requestPermissions(wanted.toTypedArray(), 1)
    }
}
