package moe.mja.tobira.core.totp

import moe.mja.tobira.core.vault.Account
import moe.mja.tobira.core.vault.RiotSession
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.util.Base64
import java.util.zip.Deflater
import java.util.zip.Inflater

data class TransferPayload(
    val name: String?,
    val secret: String,
    val puuid: String?,
    val riotId: String?,
    val sso: Map<String, String>,
    val accessToken: String?,
    val active: Boolean?,
)

/**
 * Tobira's own single-string account transfer format:
 * TOBIRA1- + unpadded urlsafe-base64(zlib(json)).
 * Carries the seed plus the linked Riot session when available, so another Tobira device can
 * generate codes and register for push without signing in again.
 */
object TransferCode {
    private const val PREFIX = "TOBIRA1-"
    private const val MAX_PAYLOAD = 256 * 1024

    fun encode(account: Account, session: RiotSession?): String {
        val payload = JSONObject()
        payload.put("name", account.label)
        payload.put("seed", account.secret)
        (account.puuid ?: session?.puuid)?.let { payload.put("puuid", it) }
        (session?.riotId ?: account.riotId)?.let { payload.put("riotId", it) }
        if (session != null) {
            if (session.sso.isNotEmpty()) {
                val sso = JSONObject()
                for ((key, value) in session.sso) sso.put(key, value)
                payload.put("sso", sso)
            }
            if (!session.accessToken.isNullOrBlank()) payload.put("accessToken", session.accessToken)
        }
        payload.put("active", account.riotMobileActive)
        val raw = payload.toString().toByteArray(Charsets.UTF_8)
        val deflater = Deflater(Deflater.BEST_COMPRESSION)
        val compressed = ByteArrayOutputStream()
        try {
            deflater.setInput(raw)
            deflater.finish()
            val buffer = ByteArray(1024)
            while (!deflater.finished()) {
                val count = deflater.deflate(buffer)
                if (count > 0) compressed.write(buffer, 0, count)
            }
        } finally {
            deflater.end()
        }
        val packed = Base64.getUrlEncoder().withoutPadding().encodeToString(compressed.toByteArray())
        return PREFIX + packed
    }

    fun decode(raw: String): TransferPayload? {
        val text = raw.trim().replace(Regex("\\s+"), "")
        if (!text.startsWith(PREFIX)) return null
        val packed = text.substring(PREFIX.length)
        if (packed.isEmpty()) return null
        val bytes = runCatching {
            val padded = packed + "=".repeat((4 - packed.length % 4) % 4)
            Base64.getUrlDecoder().decode(padded)
        }.getOrNull() ?: return null
        val rawJson = runCatching { inflate(bytes) }.getOrNull() ?: return null
        val obj = runCatching { JSONObject(String(rawJson, Charsets.UTF_8)) }.getOrNull() ?: return null
        val secret = obj.str("seed") ?: return null
        if (!Base32.isValid(secret)) return null
        val sso = LinkedHashMap<String, String>()
        obj.optJSONObject("sso")?.let { map ->
            for (key in map.keys()) {
                val value = map.str(key)
                if (!value.isNullOrEmpty()) sso[key] = value
            }
        }
        return TransferPayload(
            name = obj.str("name"),
            secret = Base32.clean(secret),
            puuid = obj.str("puuid"),
            riotId = obj.str("riotId"),
            sso = sso,
            accessToken = obj.str("accessToken"),
            active = if (obj.has("active") && !obj.isNull("active")) obj.optBoolean("active") else null,
        )
    }

    private fun JSONObject.str(name: String): String? =
        if (!has(name) || isNull(name)) null else optString(name).takeIf { it.isNotBlank() }

    private fun inflate(bytes: ByteArray): ByteArray {
        val inflater = Inflater()
        val out = ByteArrayOutputStream()
        try {
            inflater.setInput(bytes)
            val buffer = ByteArray(1024)
            while (!inflater.finished()) {
                val count = inflater.inflate(buffer)
                if (count == 0) {
                    if (inflater.needsInput() || inflater.needsDictionary()) break
                    continue
                }
                out.write(buffer, 0, count)
                if (out.size() > MAX_PAYLOAD) error("Transfer code too large")
            }
        } finally {
            inflater.end()
        }
        return out.toByteArray()
    }
}
