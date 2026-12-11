package dev.capitata.mto

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.Shader
import android.graphics.Typeface
import android.os.Build
import android.view.View
import android.view.animation.LinearInterpolator

/** Colours and sizes of the design rules (canvas "MTO Link（スマホ）"). */
object Look {
    const val BG = 0xFF0B0B0D.toInt()
    const val TEXT = 0xFFF2F3F5.toInt()
    const val TEXT2 = 0xFFA7ABB3.toInt()
    const val MUTE = 0xFF8A8E96.toInt()
    const val SILVER = 0xFFC9CED6.toInt()
    const val BUTTON_TEXT = 0xFFE8EBEF.toInt()
    const val F1 = 0x0FFFFFFF // white 6%
    const val F2 = 0x1AFFFFFF // white 10%
    const val TRACK = 0x1FFFFFFF // white 12%
    const val ERROR = 0xFFE5534B.toInt()

    /** The rainbow of the progress line and the done check. */
    val HOLO = intArrayOf(0xFFE9EEF3.toInt(), 0xFF7FD4F5.toInt(), 0xFFA79BF3.toInt(), 0xFFF39BCB.toInt(), 0xFFA79BF3.toInt(), 0xFF7FD4F5.toInt(), 0xFFE9EEF3.toInt())

    private val faces = HashMap<Int, Typeface>()
    private var logoFace: Typeface? = null
    private var assets: android.content.res.AssetManager? = null

    /** Call once before drawing: the fonts are in the app's assets (SIL OFL 1.1, assets/licenses). */
    fun init(context: Context) {
        if (assets == null) assets = context.applicationContext.assets
    }

    /**
     * On the phone the type is one step heavier than on the PC (2026-12-11: the PC weights looked
     * too thin on a phone screen). Callers pass the PC weight (200 / 300 / 400).
     */
    private const val PHONE_EXTRA_WEIGHT = 100

    /** M PLUS 1, the same as the PC app, at a weight of its variable axis. */
    fun face(pcWeight: Int): Typeface = faces.getOrPut(pcWeight) {
        val weight = pcWeight + PHONE_EXTRA_WEIGHT
        val a = assets
        if (a == null || Build.VERSION.SDK_INT < 26) return@getOrPut system(weight)
        Typeface.Builder(a, "fonts/MPLUS1-wght.ttf")
            .setFontVariationSettings("'wght' $weight")
            .setWeight(weight)
            .build() ?: system(weight)
    }

    /**
     * The system font near [weight], when M PLUS 1 cannot be set to a weight (Android 7.1 and
     * earlier read a variable font at one weight only).
     */
    private fun system(weight: Int): Typeface = when {
        Build.VERSION.SDK_INT >= 28 -> Typeface.create(Typeface.DEFAULT, weight, false)
        weight <= 350 -> Typeface.create("sans-serif-light", Typeface.NORMAL)
        weight <= 450 -> Typeface.create("sans-serif", Typeface.NORMAL)
        else -> Typeface.create("sans-serif-medium", Typeface.NORMAL)
    }

    /** Poiret One, for the logo only. */
    fun logo(): Typeface = logoFace ?: (assets?.let { Typeface.createFromAsset(it, "fonts/PoiretOne-Regular.ttf") } ?: Typeface.DEFAULT).also { logoFace = it }

    /** A calm cover colour for an album (the phone has no cover art). */
    fun coverColor(key: String): Int {
        val h = (key.hashCode() and 0x7fffffff) % 360
        return Color.HSVToColor(floatArrayOf(h.toFloat(), 0.28f, 0.42f))
    }
}

fun Context.dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()
fun Context.dpf(v: Float): Float = v * resources.displayMetrics.density

/** The 2 px progress line: a track, and the rainbow flowing right to left in the done part. */
class HoloBar(context: Context) : View(context) {
    var fraction = 0f
        set(v) {
            field = v.coerceIn(0f, 1f)
            invalidate()
        }
    private val track = Paint().apply { color = Look.TRACK }
    private val fill = Paint()
    private val m = Matrix()
    private var shift = 0f
    private val anim = ValueAnimator.ofFloat(0f, 1f).apply {
        duration = 6000
        repeatCount = ValueAnimator.INFINITE
        interpolator = LinearInterpolator()
        addUpdateListener {
            shift = it.animatedValue as Float
            invalidate()
        }
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        if (Build.VERSION.SDK_INT < 26 || ValueAnimator.areAnimatorsEnabled()) anim.start()
    }

    override fun onDetachedFromWindow() {
        anim.cancel()
        super.onDetachedFromWindow()
    }

    override fun onDraw(c: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        c.drawRect(0f, 0f, w, h, track)
        if (fraction <= 0f) return
        // A gradient three times the width, moved from right to left.
        fill.shader = LinearGradient(0f, 0f, w * 3, 0f, Look.HOLO, null, Shader.TileMode.REPEAT)
        m.setTranslate(-w * 2 * (1 - shift), 0f)
        fill.shader.setLocalMatrix(m)
        c.drawRect(0f, 0f, w * fraction, h, fill)
    }
}

/** An icon filled with a colour, or with the rainbow (`holo`), like `.ok-icon` on the PC. */
class Icon(context: Context, private val res: Int, private val sizeDp: Int, private val holo: Boolean = false, private val tint: Int = Look.TEXT2) : View(context) {
    private var bmp: Bitmap? = null
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val s = context.dp(sizeDp)
        setMeasuredDimension(s, s)
    }

    override fun onDraw(c: Canvas) {
        val s = width
        val b = bmp ?: Bitmap.createBitmap(s, s, Bitmap.Config.ARGB_8888).also {
            val d = context.getDrawable(res)!!.mutate()
            d.setBounds(0, 0, s, s)
            d.draw(Canvas(it))
            bmp = it
        }
        if (holo) {
            val layer = c.saveLayer(0f, 0f, s.toFloat(), s.toFloat(), null)
            c.drawBitmap(b, 0f, 0f, null)
            paint.shader = LinearGradient(0f, 0f, s.toFloat(), s.toFloat(), intArrayOf(0xFFE9EEF3.toInt(), 0xFF7FD4F5.toInt(), 0xFFA79BF3.toInt(), 0xFFF39BCB.toInt()), floatArrayOf(0f, 0.3f, 0.65f, 1f), Shader.TileMode.CLAMP)
            paint.xfermode = PorterDuffXfermode(PorterDuff.Mode.SRC_IN)
            c.drawRect(0f, 0f, s.toFloat(), s.toFloat(), paint)
            paint.xfermode = null
            c.restoreToCount(layer)
        } else {
            paint.colorFilter = android.graphics.PorterDuffColorFilter(tint, PorterDuff.Mode.SRC_IN)
            c.drawBitmap(b, 0f, 0f, paint)
        }
    }
}
