package moe.mja.tobira.push

import moe.mja.tobira.i18n.LanguageStore
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Helpers for rendering a Riot login request inside the in-app approval dialog. */
object PushPrompt {
    fun displayName(data: Map<String, String>, fallback: String): String {
        val game = data["riot_id_game_name"]?.takeIf { it.isNotBlank() }
        val tag = data["riot_id_tag_line"]?.takeIf { it.isNotBlank() }
        return when {
            game != null && tag != null -> "$game#$tag"
            game != null -> game
            else -> fallback.ifBlank { LanguageStore.current().defaultRiotAccount }
        }
    }

    fun formatTime(attemptedAt: String?): String? {
        val ts = attemptedAt?.toLongOrNull() ?: return null
        return SimpleDateFormat("HH:mm", Locale.getDefault()).format(Date(ts))
    }

    fun formatLocation(data: Map<String, String>): String? {
        val lat = data["geolocation_latitude"]?.toDoubleOrNull() ?: return null
        val lon = data["geolocation_longitude"]?.toDoubleOrNull() ?: return null
        if (lat == 0.0 && lon == 0.0) return null
        return String.format(Locale.US, "%.3f, %.3f", lat, lon)
    }
}
