package moe.mja.tobira.core.riot

import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

data class MfaFactors(
    val emailEnabled: Boolean,
    val riotMobileEnabled: Boolean,
    val thirdPartyEnabled: Boolean,
)

object RiotParsing {
    private val metaTag = Regex("""<meta\b[^>]*>""", RegexOption.IGNORE_CASE)
    private val nameAttr = Regex("""\bname\s*=\s*["']([^"']+)["']""", RegexOption.IGNORE_CASE)
    private val contentAttr = Regex("""\bcontent\s*=\s*["']([^"']+)["']""", RegexOption.IGNORE_CASE)

    fun parseCsrfToken(html: String): String? {
        for (match in metaTag.findAll(html)) {
            val tag = match.value
            val name = nameAttr.find(tag)?.groupValues?.get(1) ?: continue
            if (!name.equals("csrf-token", ignoreCase = true)) continue
            val content = contentAttr.find(tag)?.groupValues?.get(1)
            if (!content.isNullOrBlank()) return content
        }
        return null
    }

    fun errorCode(body: String): String? =
        runCatching { JSONObject(body).optString("errorCode").takeIf { it.isNotBlank() } }.getOrNull()

    fun parseFactors(text: String): MfaFactors? {
        val root = runCatching { JSONTokener(text).nextValue() }.getOrNull() ?: return null
        val items: JSONArray = when (root) {
            is JSONArray -> root
            is JSONObject -> root.optJSONArray("factors") ?: return null
            else -> return null
        }
        var email = false
        var mobile = false
        var thirdParty = false
        for (i in 0 until items.length()) {
            val factor = items.optJSONObject(i) ?: continue
            val enabled = factor.optString("status").equals("enabled", ignoreCase = true)
            when (factor.optString("factor").lowercase()) {
                "email" -> email = enabled
                "riotmobile" -> mobile = enabled
                "thirdparty" -> thirdParty = enabled
            }
        }
        return MfaFactors(email, mobile, thirdParty)
    }

    fun verifyAccepted(code: Int, body: String): Boolean {
        if (code !in 200..299) return false
        if (body.isBlank()) return true
        val root = runCatching { JSONObject(body) }.getOrNull() ?: return true
        if (root.has("verified") && !root.isNull("verified") && !root.optBoolean("verified", true)) return false
        if (root.has("success") && !root.isNull("success") && !root.optBoolean("success", true)) return false
        if (root.has("error") && !root.isNull("error") && root.optString("error").isNotBlank()) return false
        if (root.optString("status").equals("error", ignoreCase = true)) return false
        return true
    }
}
