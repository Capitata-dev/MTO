package dev.capitata.mto

import android.Manifest
import android.os.Build
import android.provider.MediaStore
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import java.security.MessageDigest

/** Writes, lists, reads and removes a file in Music/ the way the PC does, up to Android 10. */
class LegacyMusicStoreTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val store by lazy { LegacyMusicStore(context) }
    private val dir = listOf("Music", "mto-test")

    @Before
    fun setUp() {
        assumeTrue(Compat.legacyMusic)
        if (Build.VERSION.SDK_INT >= 23) {
            val ui = InstrumentationRegistry.getInstrumentation().uiAutomation
            for (p in listOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE)) {
                ui.executeShellCommand("pm grant ${context.packageName} $p").close()
            }
            Thread.sleep(500)
        }
    }

    @After
    fun tearDown() {
        if (Compat.legacyMusic) runCatching { store.remove(dir) }
    }

    private fun sha(b: ByteArray) = MessageDigest.getInstance("SHA-256").digest(b).joinToString("") { "%02x".format(it) }

    private fun put(name: String, body: ByteArray) {
        store.mkdir(dir)
        val w = store.beginWrite(dir + name, body.size.toLong(), sha(body))
        w.write(body)
        w.finish()
    }

    @Test
    fun writeListReadReplaceRemove() {
        val one = "one".toByteArray()
        put("a.m3u8", one)
        assertEquals(listOf("a.m3u8"), store.list(dir).map { it.name })
        assertEquals("one", store.read(dir + "a.m3u8").use { String(it.stream.readBytes()) })

        val two = "second".toByteArray()
        put("a.m3u8", two)
        assertEquals(listOf("a.m3u8"), store.list(dir).map { it.name })
        assertEquals(two.size.toLong(), store.list(dir).single().size)

        store.remove(dir + "a.m3u8")
        assertTrue(store.list(dir).isEmpty())
    }

    @Test
    fun badBodyLeavesNothing() {
        store.mkdir(dir)
        val w = store.beginWrite(dir + "b.flac", 3, sha("abc".toByteArray()))
        w.write("abd".toByteArray())
        val failed = runCatching { w.finish() }.isFailure
        assertTrue(failed)
        assertFalse(store.list(dir).any { it.name.startsWith("b.flac") || it.name.contains("mtotmp") })
    }

    @Test
    fun scannedFileReachesMediaStoreAndLeavesWithRemove() {
        // A tiny but valid WAV, so the scanner takes it as audio.
        val wav = wav()
        put("c.wav", wav)
        val path = "mto-test/c.wav"
        assertTrue("not scanned", waitFor { rows(path) == 1 })
        store.remove(dir)
        assertEquals(0, rows(path))
    }

    private fun rows(suffix: String): Int {
        val files = MediaStore.Files.getContentUri("external")
        @Suppress("DEPRECATION")
        val data = MediaStore.MediaColumns.DATA
        return context.contentResolver.query(files, arrayOf(data), "$data LIKE ?", arrayOf("%/$suffix"), null)?.use { it.count } ?: -1
    }

    private fun waitFor(ok: () -> Boolean): Boolean {
        repeat(50) {
            if (ok()) return true
            Thread.sleep(200)
        }
        return false
    }

    private fun wav(): ByteArray {
        val samples = 800
        val data = samples * 2
        val b = java.nio.ByteBuffer.allocate(44 + data).order(java.nio.ByteOrder.LITTLE_ENDIAN)
        b.put("RIFF".toByteArray()).putInt(36 + data).put("WAVE".toByteArray())
        b.put("fmt ".toByteArray()).putInt(16).putShort(1).putShort(1).putInt(8000).putInt(16000).putShort(2).putShort(16)
        b.put("data".toByteArray()).putInt(data)
        return b.array()
    }
}
