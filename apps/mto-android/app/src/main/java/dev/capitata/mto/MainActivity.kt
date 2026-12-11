package dev.capitata.mto

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.text.Editable
import android.text.InputFilter
import android.text.InputType
import android.text.TextWatcher
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/**
 * The one screen of MTO Link. It shows [Status]: first run, idle, waiting to start,
 * syncing, consent, done; and the settings. Design: canvas page "MTO Link（スマホ）",
 * wording: design/ui-text.md. [AttachActivity] receives the accessory and opens this screen.
 */
class MainActivity : Activity() {
    private lateinit var prefs: Prefs
    private lateinit var root: FrameLayout
    private var settings = false
    private var delayOpen = false
    private var confirmUnregister = false
    private val tick = Handler(Looper.getMainLooper())
    private val onState: (State) -> Unit = { render() }

    /** The six digits of pairing. Kept across renders, so the keyboard stays up. */
    private val pairCells = mutableListOf<TextView>()
    private val pairField by lazy {
        EditText(this).apply {
            inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD
            filters = arrayOf(InputFilter.LengthFilter(6))
            isCursorVisible = false
            setTextColor(0)
            background = null
            alpha = 0f
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun afterTextChanged(s: Editable) {
                    showCells(s.toString())
                    if (s.length == 6) {
                        val code = s.toString()
                        s.clear()
                        Pairing.submit(code)
                    }
                }
            })
        }
    }

    private fun showCells(digits: String) {
        pairCells.forEachIndexed { i, c ->
            c.text = digits.getOrNull(i)?.toString() ?: ""
            c.setBackgroundColor(if (i == digits.length) Look.F2 else Look.F1)
        }
    }

    /** Six cells (translucent, no frames) over the hidden field; a tap brings the keyboard back. */
    private fun pairInput(): View {
        pairCells.clear()
        (pairField.parent as? android.view.ViewGroup)?.removeView(pairField)
        val cells = row(8).apply {
            repeat(6) {
                val c = text("", 28f, 300).apply { gravity = Gravity.CENTER }
                pairCells += c
                addView(c, LinearLayout.LayoutParams(dp(44), dp(56)))
            }
        }
        showCells(pairField.text.toString())
        return FrameLayout(this).apply {
            addView(pairField, FrameLayout.LayoutParams(MATCH_PARENT, dp(56)))
            addView(cells)
            setOnClickListener { focusPair() }
            post { focusPair() }
        }
    }

    private fun focusPair() {
        pairField.requestFocus()
        (getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager).showSoftInput(pairField, InputMethodManager.SHOW_IMPLICIT)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        prefs = Prefs(this)
        Look.init(this)
        Pairing.init(this)
        window.statusBarColor = Look.BG
        window.navigationBarColor = Look.BG
        root = FrameLayout(this).apply {
            setBackgroundColor(Look.BG)
            setOnApplyWindowInsetsListener { v, insets ->
                if (Build.VERSION.SDK_INT >= 30) {
                    val bars = insets.getInsets(WindowInsets.Type.systemBars())
                    v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                } else {
                    @Suppress("DEPRECATION")
                    v.setPadding(insets.systemWindowInsetLeft, insets.systemWindowInsetTop, insets.systemWindowInsetRight, insets.systemWindowInsetBottom)
                }
                insets
            }
        }
        setContentView(root)
        askPermissions()
    }

    override fun onStart() {
        super.onStart()
        Status.listen(onState)
    }

    override fun onStop() {
        Status.unlisten(onState)
        tick.removeCallbacksAndMessages(null)
        super.onStop()
    }

    override fun onResume() {
        super.onResume()
        render()
    }

    @Deprecated("Back of the platform Activity")
    override fun onBackPressed() {
        if (settings) {
            settings = false
            render()
        } else {
            @Suppress("DEPRECATION")
            super.onBackPressed()
        }
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        render()
    }

    private fun granted(p: String) = Compat.granted(this, p)
    private val musicGranted get() = Compat.musicGranted(this)
    private val notifyGranted get() = Build.VERSION.SDK_INT < 33 || granted(Manifest.permission.POST_NOTIFICATIONS)

    /** Reading songs other routes wrote, and the sync notification. */
    private fun askPermissions() {
        val wanted = buildList {
            addAll(Compat.musicPermissions)
            if (Build.VERSION.SDK_INT >= 33) add(Manifest.permission.POST_NOTIFICATIONS)
        }.filter { !granted(it) }
        Compat.request(this, wanted)
    }

    // ---- building blocks ------------------------------------------------------------

    private fun text(s: CharSequence, sp: Float, weight: Int = 300, color: Int = Look.TEXT, lineDp: Int = 0) = TextView(this).apply {
        text = s
        setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
        typeface = Look.face(weight)
        // Same-width digits, so a number that changes (countdown, %, songs) does not shift the text around it.
        fontFeatureSettings = "'tnum'"
        setTextColor(color)
        includeFontPadding = false
        if (lineDp > 0) {
            if (Build.VERSION.SDK_INT >= 28) lineHeight = dp(lineDp)
            // What setLineHeight does: the gap between lines is the wanted height less the font's own.
            else setLineSpacing((dp(lineDp) - paint.getFontMetricsInt(null)).toFloat(), 1f)
        }
    }

    private fun head(s: CharSequence) = text(s, 17f, 400, lineDp = 26)
    private fun body(s: CharSequence) = text(s, 15f, lineDp = 24)
    private fun sub(s: CharSequence) = text(s, 13f, color = Look.TEXT2, lineDp = 21)
    private fun cap(s: CharSequence) = text(s, 11f, 400, Look.MUTE).apply { letterSpacing = 0.24f }

    /** The large thin number (64, weight 200, 1.16 tall), with its unit after it. */
    private fun bigNumber(n: String, unit: String) = LinearLayout(this).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.BOTTOM
        addView(text(n, 64f, 200).apply {
            letterSpacing = -0.01f
            scaleY = 1.16f
            // The pivot is set during layout, before the first draw. (Set later, in post {}, the
            // number was drawn once stretched from its centre and then jumped: on every redraw,
            // four times a second while counting down.)
            pivotX = 0f
            addOnLayoutChangeListener { v, _, top, _, bottom, _, _, _, _ -> v.pivotY = (bottom - top) * 0.85f }
        })
        addView(sub(unit).apply { setPadding(0, 0, 0, dp(6)) })
    }

    private fun column(gapDp: Int = 0) = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        if (gapDp > 0) {
            showDividers = LinearLayout.SHOW_DIVIDER_MIDDLE
            dividerDrawable = GradientDrawable().apply { setSize(0, dp(gapDp)) }
        }
    }

    private fun row(gapDp: Int = 0) = LinearLayout(this).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        if (gapDp > 0) {
            showDividers = LinearLayout.SHOW_DIVIDER_MIDDLE
            dividerDrawable = GradientDrawable().apply { setSize(dp(gapDp), 0) }
        }
    }

    private fun lp(w: Int = MATCH_PARENT, h: Int = WRAP_CONTENT, weight: Float = 0f) = LinearLayout.LayoutParams(w, h, weight)

    /** A 48 px button: `primary` is the silver one, `textOnly` has no surface. */
    private fun button(label: CharSequence, primary: Boolean = false, textOnly: Boolean = false, onClick: () -> Unit) = Button(this).apply {
        text = label
        isAllCaps = false
        stateListAnimator = null
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
        typeface = Look.face(if (primary) 400 else 300)
        setTextColor(if (primary) Look.BG else if (textOnly) Look.TEXT2 else Look.BUTTON_TEXT)
        background = android.graphics.drawable.RippleDrawable(
            android.content.res.ColorStateList.valueOf(Look.F2),
            GradientDrawable().apply { setColor(if (primary) Look.SILVER else if (textOnly) 0 else Look.F1) },
            GradientDrawable().apply { setColor(-1) },
        )
        minHeight = dp(48)
        minimumHeight = dp(48)
        setPadding(dp(20), 0, dp(20), 0)
        setOnClickListener { onClick() }
    }

    private fun iconButton(res: Int, label: Int, onClick: () -> Unit) = ImageButton(this).apply {
        setImageResource(res)
        imageTintList = android.content.res.ColorStateList.valueOf(Look.MUTE)
        contentDescription = getString(label)
        if (Build.VERSION.SDK_INT >= 26) tooltipText = getString(label)
        background = android.graphics.drawable.RippleDrawable(android.content.res.ColorStateList.valueOf(Look.F2), null, GradientDrawable().apply { setColor(-1) })
        setOnClickListener { onClick() }
        layoutParams = LinearLayout.LayoutParams(dp(48), dp(48))
    }

    private fun bar(): View = row().apply {
        setPadding(if (settings) dp(4) else dp(24), 0, dp(4), 0)
        layoutParams = LinearLayout.LayoutParams(MATCH_PARENT, dp(56))
        if (settings) {
            addView(iconButton(R.drawable.ic_arrow_back, R.string.back) { settings = false; render() })
        } else {
            addView(text(getString(R.string.app_name), 17f, 400, Look.SILVER).apply {
                typeface = Look.logo()
                letterSpacing = 0.06f
            }, lp(0, WRAP_CONTENT, 1f))
            addView(iconButton(R.drawable.ic_settings, R.string.settings) { settings = true; delayOpen = false; confirmUnregister = false; render() })
        }
    }

    /** The PC's name and what is happening with it. */
    private fun pcLine(pc: String, state: String) = row(12).apply {
        addView(Icon(context, R.drawable.ic_pc, 24))
        addView(column().apply {
            addView(head(pc))
            addView(sub(state))
        }, lp(0, WRAP_CONTENT, 1f))
    }

    private fun albumRows(albums: List<Album>, done: Boolean) = column().apply {
        for (a in albums) {
            addView(row(16).apply {
                minimumHeight = dp(64)
                addView(View(context).apply { setBackgroundColor(Look.coverColor(a.artist + "/" + a.title)) }, LinearLayout.LayoutParams(dp(48), dp(48)))
                addView(column().apply {
                    addView(body(a.title).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END })
                    addView(sub(getString(R.string.album_songs, a.artist, if (done) a.sent else a.songs)))
                }, lp(0, WRAP_CONTENT, 1f))
                when {
                    done || a.sent >= a.songs -> addView(Icon(context, R.drawable.ic_check, 20, holo = true).apply { contentDescription = getString(R.string.granted) })
                    a.sent > 0 -> addView(text("${a.sent} / ${a.songs}", 13f, color = Look.BUTTON_TEXT).apply { fontFeatureSettings = "tnum" })
                }
            }, lp(MATCH_PARENT, dp(64)))
        }
    }

    // ---- screens --------------------------------------------------------------------

    private fun render() {
        tick.removeCallbacksAndMessages(null)
        val page = column()
        page.addView(bar())
        val main = column(32).apply { setPadding(dp(24), dp(if (settings) 8 else 24), dp(24), dp(24)) }
        var foot: View? = null
        if (settings) {
            settingsScreen(main)
        } else {
            when (val s = Status.state) {
                State.Idle -> if (prefs.pc == null || !musicGranted || !notifyGranted) firstRun(main) else idle(main)
                is State.Waiting -> {
                    main.addView(pcLine(s.pc, getString(R.string.connected)))
                    val secs = ((s.startsAt - System.currentTimeMillis() + 999) / 1000).coerceAtLeast(0)
                    main.addView(bigNumber("$secs", getString(R.string.seconds_to_start)))
                    foot = button(getString(R.string.skip)) { Status.skip() }
                    tick.postDelayed({ render() }, 250)
                }
                is State.Skipped -> {
                    main.addView(pcLine(s.pc, getString(R.string.skipped_state)))
                    foot = button(getString(R.string.sync_now)) { Status.syncNow() }
                }
                is State.Syncing -> {
                    main.addView(pcLine(s.pc, getString(R.string.syncing)))
                    if (s.total > 0) {
                        main.addView(column(16).apply {
                            addView(bigNumber("${s.done * 100 / s.total}", " %"))
                            addView(HoloBar(context).apply {
                                fraction = s.done.toFloat() / s.total
                                contentDescription = getString(R.string.syncing)
                            }, lp(MATCH_PARENT, dp(2)))
                            addView(sub(if (s.leftSecs != null) getString(R.string.progress_left, s.done, s.total, Fmt.left(context, s.leftSecs)) else getString(R.string.progress, s.done, s.total)))
                        })
                        main.addView(albumRows(s.albums, false))
                    }
                    foot = button(getString(R.string.cancel)) { Status.cancel(); render() }.apply { isEnabled = !Status.cancelAsked; alpha = if (isEnabled) 1f else 0.4f }
                }
                is State.Consent -> {
                    main.addView(pcLine(s.pc, getString(R.string.consent_state)))
                    main.addView(column(16).apply {
                        addView(column().apply {
                            addView(sub(getString(R.string.consent_label)))
                            addView(bigNumber(Fmt.count(s.replace + s.delete), getString(R.string.songs_unit)))
                        })
                        addView(sub(getString(R.string.consent_detail, s.replace, s.delete)))
                    })
                    foot = button(getString(R.string.consent_button), primary = true) { SyncService.consentIntent?.let { startActivity(it) } }
                }
                is State.Done -> {
                    main.addView(pcLine(s.pc, getString(R.string.done_state, Fmt.clock(s.at))))
                    main.addView(column(16).apply {
                        addView(bigNumber("+${s.added}", getString(R.string.songs_unit)))
                        val size = Fmt.size(s.bytes)
                        addView(sub(if (s.removed > 0) getString(R.string.done_detail, size, s.removed) else size))
                    })
                    main.addView(albumRows(s.albums, true))
                }
                is State.Pairing -> {
                    main.addView(pcLine(s.pc, getString(R.string.pair_state)))
                    main.addView(column(12).apply {
                        addView(pairInput())
                        addView(if (s.wrong) sub(getString(R.string.pair_wrong)).apply { setTextColor(Look.ERROR) } else sub(getString(R.string.pair_hint)))
                    })
                    foot = button(getString(R.string.pair_cancel), textOnly = true) { pairField.text.clear(); Pairing.cancelHere() }
                }
                is State.Canceled -> {
                    main.addView(pcLine(s.pc, getString(R.string.canceled_state)))
                    main.addView(sub(getString(R.string.canceled_detail, s.done, s.total)))
                }
            }
        }
        page.addView(ScrollView(this).apply {
            isVerticalFadingEdgeEnabled = true
            setFadingEdgeLength(dp(112))
            isVerticalScrollBarEnabled = false
            addView(main)
        }, lp(MATCH_PARENT, 0, 1f))
        foot?.let { f ->
            page.addView(column().apply {
                setPadding(dp(24), dp(16), dp(24), dp(24))
                addView(f, lp(MATCH_PARENT, dp(48)))
            })
        }
        root.removeAllViews()
        root.addView(page, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
    }

    private fun firstRun(main: LinearLayout) {
        main.addView(text(getString(R.string.first_title), 40f, 200, lineDp = 48).apply {
            letterSpacing = 0.01f
            setPadding(0, dp(48), 0, 0)
        })
        main.addView(column().apply {
            fun step(icon: Int, label: Int, done: Boolean?) = row(16).apply {
                minimumHeight = dp(64)
                addView(Icon(context, icon, 24))
                addView(body(getString(label)), lp(0, WRAP_CONTENT, 1f))
                when (done) {
                    true -> addView(Icon(context, R.drawable.ic_check, 24, holo = true).apply { contentDescription = getString(R.string.granted) })
                    false -> addView(button(getString(R.string.allow)) { askPermissions() }, LinearLayout.LayoutParams(WRAP_CONTENT, dp(48)))
                    null -> {}
                }
            }
            addView(step(R.drawable.ic_music_note, R.string.first_music, musicGranted))
            addView(step(R.drawable.ic_notifications, R.string.first_notify, notifyGranted))
            addView(step(R.drawable.ic_usb, R.string.first_usb, null))
        })
    }

    private fun idle(main: LinearLayout) {
        val (count, bytes) = PrivateStore(filesDir).recorded()
        val last = prefs.lastDone
        main.addView(column(16).apply {
            addView(bigNumber(Fmt.count(count), getString(R.string.songs_unit)))
            addView(sub(if (last != null) getString(R.string.idle_meta, Fmt.size(bytes), Fmt.whenText(context, last.at)) else Fmt.size(bytes)))
        })
        if (last != null && last.albums.isNotEmpty()) {
            main.addView(column(8).apply {
                addView(row(8).apply {
                    addView(head(getString(R.string.last_sync)))
                    addView(sub(getString(R.string.plus_minus, last.added, last.removed)))
                })
                addView(albumRows(last.albums, true))
            })
        }
    }

    private fun settingsScreen(main: LinearLayout) {
        main.addView(text(getString(R.string.settings), 40f, 200, lineDp = 48).apply { letterSpacing = 0.01f })
        fun label(d: Int) = if (d == 0) getString(R.string.delay_now) else getString(R.string.delay_secs, d)
        fun settingRow(name: String, value: View?, under: String? = null) = row(16).apply {
            minimumHeight = dp(56)
            addView(column().apply {
                addView(body(name))
                under?.let { addView(sub(it)) }
            }, lp(0, WRAP_CONTENT, 1f))
            value?.let { addView(it) }
        }
        val busy = Status.state != State.Idle

        // 同期
        main.addView(column(8).apply {
            addView(cap(getString(R.string.section_sync)))
            val value = row(4).apply {
                minimumHeight = dp(48)
                setPadding(dp(12), 0, 0, 0)
                addView(body(label(prefs.delaySecs)).apply { setTextColor(Look.BUTTON_TEXT) })
                addView(Icon(context, R.drawable.ic_expand_more, 20, tint = Look.MUTE))
                isClickable = true
                contentDescription = getString(R.string.delay)
                setOnClickListener { delayOpen = !delayOpen; render() }
            }
            addView(settingRow(getString(R.string.delay), value))
            if (delayOpen) {
                for (d in Prefs.DELAYS) {
                    addView(row(16).apply {
                        minimumHeight = dp(48)
                        setPadding(dp(16), 0, 0, 0)
                        addView(body(label(d)), lp(0, WRAP_CONTENT, 1f))
                        if (d == prefs.delaySecs) addView(Icon(context, R.drawable.ic_check, 20, tint = Look.TEXT))
                        isClickable = true
                        setBackgroundColor(if (d == prefs.delaySecs) Look.F1 else 0)
                        setOnClickListener { prefs.delaySecs = d; delayOpen = false; render() }
                    })
                }
            }
        })

        // 登録
        main.addView(column(8).apply {
            addView(cap(getString(R.string.section_registration)))
            val pc = prefs.pc
            if (pc == null) {
                addView(settingRow(getString(R.string.not_registered), null))
            } else {
                addView(settingRow(pc, null, prefs.lastDone?.let { getString(R.string.last_synced, Fmt.whenText(context, it.at)) }))
                if (!confirmUnregister) {
                    addView(button(getString(R.string.unregister), textOnly = true) { confirmUnregister = true; render() }.apply {
                        setPadding(0, 0, dp(20), 0)
                        gravity = Gravity.START or Gravity.CENTER_VERTICAL
                        isEnabled = !busy
                        alpha = if (busy) 0.4f else 1f
                    }, LinearLayout.LayoutParams(WRAP_CONTENT, dp(48)))
                } else {
                    addView(column(16).apply {
                        setPadding(0, dp(8), 0, 0)
                        addView(head(getString(R.string.unregister_title)))
                        addView(sub(getString(R.string.unregister_text)))
                        addView(row(8).apply {
                            addView(button(getString(R.string.unregister_cancel)) { confirmUnregister = false; render() }, lp(0, dp(48), 1f))
                            addView(button(getString(R.string.unregister_ok), primary = true) {
                                PrivateStore(filesDir).clear()
                                prefs.forget()
                                Pairing.clear()
                                confirmUnregister = false
                                render()
                            }, lp(0, dp(48), 1f))
                        })
                    })
                }
            }
        })

        // このアプリ
        main.addView(column(8).apply {
            addView(cap(getString(R.string.section_app)))
            addView(ImageView(context).apply {
                setImageResource(R.drawable.capitata_logo)
                contentDescription = "Capitata"
                adjustViewBounds = true
                scaleType = ImageView.ScaleType.FIT_START
            }, LinearLayout.LayoutParams(WRAP_CONTENT, dp(28)).apply { topMargin = dp(8) })
            addView(sub(getString(R.string.made_by)))
            addView(settingRow(getString(R.string.website), sub("capitata.dev")).apply {
                isClickable = true
                setOnClickListener {
                    runCatching { startActivity(Intent(Intent.ACTION_VIEW, android.net.Uri.parse("https://capitata.dev"))) }
                }
            })
            val version = packageManager.getPackageInfo(packageName, 0).versionName ?: ""
            addView(settingRow(getString(R.string.version), sub(version)))
            addView(settingRow(getString(R.string.license), sub("FSL-1.1-ALv2")))
            addView(settingRow(getString(R.string.fonts), sub("M PLUS 1 · Poiret One — SIL OFL 1.1")))
        })
    }
}
