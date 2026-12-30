package moe.mja.tobira

import android.app.Activity
import android.app.Dialog
import android.content.Context
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.view.WindowInsets
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.TextView

/** Shared palette matching the Rune desktop theme. */
object TColors {
    val canvas: Int = 0xFF0B1017.toInt()
    val surface: Int = 0xFF121923.toInt()
    val raised: Int = 0xFF1A2330.toInt()
    val hairline: Int = 0xFF263140.toInt()
    val text: Int = 0xFFF1EFE9.toInt()
    val secondary: Int = 0xFF9BA7B4.toInt()
    val muted: Int = 0xFF6F7B89.toInt()
    val accent: Int = 0xFFCBA96A.toInt()
    val onAccent: Int = 0xFF1A1408.toInt()
    val accentSoft: Int = 0x24CBA96A
    val success: Int = 0xFF69B18D.toInt()
    val danger: Int = 0xFFD96C63.toInt()
    val onDanger: Int = 0xFF1A1408.toInt()
}

fun Context.density(): Float = resources.displayMetrics.density

fun Context.dp(value: Float): Int = (value * density() + 0.5f).toInt()

fun Context.rounded(
    color: Int,
    radiusDp: Float,
    strokeColor: Int? = null,
    strokeDp: Float = 1f,
): GradientDrawable {
    val drawable = GradientDrawable()
    drawable.shape = GradientDrawable.RECTANGLE
    drawable.cornerRadius = dp(radiusDp).toFloat()
    drawable.setColor(color)
    if (strokeColor != null) drawable.setStroke(dp(strokeDp), strokeColor)
    return drawable
}

fun Context.oval(color: Int, strokeColor: Int? = null, strokeDp: Float = 1f): GradientDrawable {
    val drawable = GradientDrawable()
    drawable.shape = GradientDrawable.OVAL
    drawable.setColor(color)
    if (strokeColor != null) drawable.setStroke(dp(strokeDp), strokeColor)
    return drawable
}

fun Context.label(
    text: String,
    sizeSp: Float,
    color: Int,
    bold: Boolean = false,
): TextView = TextView(this).apply {
    this.text = text
    textSize = sizeSp
    setTextColor(color)
    includeFontPadding = false
    typeface = if (bold) {
        Typeface.create("sans-serif-medium", Typeface.NORMAL)
    } else {
        Typeface.create("sans-serif", Typeface.NORMAL)
    }
}

fun Context.madeByFooter(dark: Boolean = false): LinearLayout {
    val row = LinearLayout(this)
    row.orientation = LinearLayout.HORIZONTAL
    row.gravity = Gravity.CENTER
    row.setPadding(0, dp(10f), 0, dp(10f))
    val mutedColor = if (dark) 0x9EFFFFFF.toInt() else TColors.muted
    row.addView(label("made by ", 12f, mutedColor))
    row.addView(label("mja.moe", 13f, TColors.accent, bold = true))
    row.layoutParams = LinearLayout.LayoutParams(
        ViewGroup.LayoutParams.MATCH_PARENT,
        ViewGroup.LayoutParams.WRAP_CONTENT,
    )
    return row
}

/** Dialog with an overridable hardware Back handler. */
open class BackDialog(context: Activity) : Dialog(context, android.R.style.Theme_DeviceDefault_NoActionBar) {
    var onBack: (() -> Unit)? = null

    @Deprecated("Deprecated in Android 13; kept for dialog back handling across API levels.")
    @Suppress("DEPRECATION")
    override fun onBackPressed() {
        val handler = onBack
        if (handler != null) handler() else super.onBackPressed()
    }
}

/** Configures a fullscreen Dialog window with hardware acceleration before showing. */
fun prepareFullscreenDialog(dialog: Dialog, background: Int) {
    dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
    dialog.setCancelable(false)
    dialog.setCanceledOnTouchOutside(false)
    val window = dialog.window
    if (window != null) {
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        window.addFlags(WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED)
        window.setBackgroundDrawable(ColorDrawable(background))
        window.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
    }
}

fun applyContentInsets(root: View, onChange: (Int, Int) -> Unit) {
    root.setOnApplyWindowInsetsListener { _, insets ->
        val top: Int
        val bottom: Int
        if (Build.VERSION.SDK_INT >= 30) {
            val bars = insets.getInsets(WindowInsets.Type.systemBars())
            top = bars.top
            bottom = bars.bottom
        } else {
            @Suppress("DEPRECATION")
            top = insets.systemWindowInsetTop
            @Suppress("DEPRECATION")
            bottom = insets.systemWindowInsetBottom
        }
        onChange(top, bottom)
        insets
    }
    root.requestApplyInsets()
}
