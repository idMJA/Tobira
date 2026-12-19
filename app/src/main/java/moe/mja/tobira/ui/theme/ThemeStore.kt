package moe.mja.tobira.ui.theme

import android.content.Context
import androidx.core.content.edit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

object ThemeStore {
    private const val PREFS = "tobira_prefs"
    private const val KEY_OLED = "oled_black"

    private val _oled = MutableStateFlow(false)
    val oled: StateFlow<Boolean> = _oled.asStateFlow()

    fun init(context: Context) {
        val app = context.applicationContext
        _oled.value = app.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean(KEY_OLED, false)
    }

    fun set(context: Context, enabled: Boolean) {
        val app = context.applicationContext
        _oled.value = enabled
        app.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit { putBoolean(KEY_OLED, enabled) }
    }
}
