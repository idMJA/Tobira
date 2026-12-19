package moe.mja.tobira.i18n

/** Registered UI languages. Each locale keeps its strings in its own file (EnUs.kt, IdId.kt). */
enum class AppLang(val code: String, val nativeName: String) {
    EN_US("en_US", "English"),
    ID_ID("id_ID", "Bahasa Indonesia");

    companion object {
        /** Reads the stored code, enum name, or legacy short code ("EN"/"ID"). */
        fun fromStored(value: String?): AppLang? {
            if (value.isNullOrBlank()) return null
            return entries.firstOrNull {
                it.code.equals(value, ignoreCase = true) ||
                    it.name.equals(value, ignoreCase = true) ||
                    it.code.substringBefore('_').equals(value, ignoreCase = true)
            }
        }
    }
}
