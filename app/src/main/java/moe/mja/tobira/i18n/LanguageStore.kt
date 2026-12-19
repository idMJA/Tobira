package moe.mja.tobira.i18n

import android.content.Context
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.core.content.edit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

fun stringsFor(lang: AppLang): Strings = when (lang) {
    AppLang.EN_US -> EnUs
    AppLang.ID_ID -> IdId
}

object LanguageStore {
    private const val PREFS = "tobira_prefs"
    private const val KEY_LANG = "lang"

    private val _lang = MutableStateFlow(AppLang.EN_US)
    val lang: StateFlow<AppLang> = _lang.asStateFlow()

    fun init(context: Context) {
        val app = context.applicationContext
        val saved = app.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY_LANG, null)
        _lang.value = AppLang.fromStored(saved) ?: AppLang.EN_US
    }

    fun set(context: Context, lang: AppLang) {
        _lang.value = lang
        context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit { putString(KEY_LANG, lang.code) }
    }

    fun current(): Strings = stringsFor(_lang.value)
}

val LocalStrings = staticCompositionLocalOf<Strings> { EnUs }
