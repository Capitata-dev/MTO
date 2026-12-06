package dev.capitata.mto

import android.app.Activity
import android.app.PendingIntent
import android.content.Intent
import android.os.Bundle
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** Hands the answer of Android's consent dialog back to the waiting [SyncService]. */
object Consent {
    class Wait {
        private val latch = CountDownLatch(1)
        @Volatile var granted = false
        fun done(ok: Boolean) {
            granted = ok
            latch.countDown()
        }
        fun await(ms: Long): Boolean = latch.await(ms, TimeUnit.MILLISECONDS) && granted
    }

    @Volatile var current: Wait? = null
        private set

    fun begin(): Wait = Wait().also { current = it }
}

/** No window of its own: shows Android's dialog for a MediaStore request and reports the answer. */
class ConsentActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (savedInstanceState != null) return // the dialog is already up
        @Suppress("DEPRECATION")
        val request: PendingIntent? = intent.getParcelableExtra(EXTRA_REQUEST)
        if (request == null) {
            finish()
            return
        }
        startIntentSenderForResult(request.intentSender, REQUEST, null, 0, 0, 0)
    }

    @Deprecated("Activity result API of the platform")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQUEST) Consent.current?.done(resultCode == RESULT_OK)
        finish()
    }

    companion object {
        const val EXTRA_REQUEST = "request"
        private const val REQUEST = 1
    }
}
