package dev.capitata.mto

import android.content.Context
import java.text.NumberFormat
import java.util.Calendar

/** Numbers, sizes and times, written the same way as the PC app (design rules, section 10). */
object Fmt {
    fun count(n: Int): String = NumberFormat.getIntegerInstance().format(n)

    /** 1 GB = 1024³ bytes; three significant figures, whole numbers from 100 up. */
    fun size(bytes: Long): String {
        val units = listOf("B", "KB", "MB", "GB", "TB")
        var v = bytes.toDouble()
        var u = 0
        while (v >= 1024 && u < units.size - 1) {
            v /= 1024
            u++
        }
        val num = when {
            u == 0 || v >= 100 -> "%.0f".format(v)
            v >= 10 -> "%.1f".format(v)
            else -> "%.2f".format(v)
        }
        return "$num ${units[u]}"
    }

    fun left(c: Context, secs: Long): String {
        val min = ((secs + 59) / 60).toInt().coerceAtLeast(1)
        return if (min < 60) c.getString(R.string.left_min, min) else c.getString(R.string.left_hour, min / 60, min % 60)
    }

    fun clock(ms: Long): String {
        val c = Calendar.getInstance().apply { timeInMillis = ms }
        return "%d:%02d".format(c.get(Calendar.HOUR_OF_DAY), c.get(Calendar.MINUTE))
    }

    /** Within 7 days relative, this year without the year. */
    fun whenText(c: Context, ms: Long): String {
        val day = Calendar.getInstance().apply {
            timeInMillis = ms
            set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
        }
        val today = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
        }
        val days = ((today.timeInMillis - day.timeInMillis) / 86_400_000L).toInt()
        return when {
            days <= 0 -> c.getString(R.string.today, clock(ms))
            days == 1 -> c.getString(R.string.yesterday, clock(ms))
            days < 7 -> c.getString(R.string.days_ago, days)
            else -> c.getString(R.string.month_day, day.get(Calendar.MONTH) + 1, day.get(Calendar.DAY_OF_MONTH))
        }
    }
}
