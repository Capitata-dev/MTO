package dev.capitata.mto

import android.app.Activity
import android.content.Intent
import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.os.Bundle

/**
 * Receives USB_ACCESSORY_ATTACHED, which Android delivers only to activities.
 *
 * A new instance is made for every attach, so [onCreate] always runs and starts [SyncService].
 * If [MainActivity] got the intent itself while its screen was already open, Android would
 * only queue it until that screen comes back to the front (onNewIntent comes before
 * onResume), which never happens while the phone is locked: the sync would not start.
 *
 * It then opens [MainActivity], so the app screen still shows on connect (2026-12-07 decision).
 */
class AttachActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        @Suppress("DEPRECATION")
        val accessory: UsbAccessory? = intent.getParcelableExtra(UsbManager.EXTRA_ACCESSORY)
        if (accessory != null) SyncService.start(this, accessory)
        startActivity(Intent(this, MainActivity::class.java))
        finish()
        @Suppress("DEPRECATION")
        overridePendingTransition(0, 0)
    }
}
