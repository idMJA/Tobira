package moe.mja.tobira

import android.content.Context
import android.util.Base64
import org.json.JSONObject
import java.io.File

/** One-time migration helpers for data left behind by the Kotlin Tobira app. */
object TobiraLegacy {
    private const val LEGACY_VAULT_ALIAS = "tobira.vault.v1"
    private const val LEGACY_BACKUP_ALIAS = "tobira.backup.key.v1"
    private const val LEGACY_BACKUP_PREFS = "tobira_backup"
    private const val LEGACY_PREFS = "tobira_prefs"

    fun vaultPlain(context: Context): String? = runCatching {
        val file = File(context.filesDir, "vault.bin")
        if (!file.isFile) return@runCatching null
        val payload = file.readText().trim()
        if (!payload.startsWith("v1:")) return@runCatching null
        val plain = TobiraKeystore.unwrapExisting(
            LEGACY_VAULT_ALIAS,
            payload.removePrefix("v1:").trim(),
        ) ?: return@runCatching null
        String(Base64.decode(plain, Base64.NO_WRAP), Charsets.UTF_8)
    }.getOrNull()

    fun backupInfo(context: Context): String? = runCatching {
        val prefs = context.getSharedPreferences(LEGACY_BACKUP_PREFS, Context.MODE_PRIVATE)
        val salt = prefs.getString("salt", null)
        val wrapped = prefs.getString("wrapped_key", null)
        if (salt.isNullOrEmpty() && wrapped.isNullOrEmpty()) return@runCatching null
        val out = JSONObject()
        salt?.let { out.put("salt", it) }
        out.put("iterations", prefs.getInt("iterations", 0))
        prefs.getString("key_check", null)?.let { out.put("key_check", it) }
        prefs.getLong("local_backup_at", 0L).takeIf { it > 0 }?.let {
            out.put("local_backup_at", it)
        }
        if (!wrapped.isNullOrEmpty()) {
            TobiraKeystore.unwrapExisting(
                LEGACY_BACKUP_ALIAS,
                wrapped.removePrefix("k1:"),
            )?.let { out.put("raw_key", it) }
        }
        out.toString()
    }.getOrNull()

    fun prefsInfo(context: Context): String? = runCatching {
        val prefs = context.getSharedPreferences(LEGACY_PREFS, Context.MODE_PRIVATE)
        if (prefs.all.isEmpty()) return@runCatching null
        val out = JSONObject()
        prefs.getString("lang", null)?.let { out.put("lang", it) }
        if (prefs.contains("oled_black")) {
            out.put("oled_black", prefs.getBoolean("oled_black", false))
        }
        out.toString()
    }.getOrNull()
}
