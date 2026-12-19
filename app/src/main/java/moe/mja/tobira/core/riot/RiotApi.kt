package moe.mja.tobira.core.riot

import android.util.Base64
import moe.mja.tobira.core.totp.Base32
import moe.mja.tobira.core.totp.Totp
import moe.mja.tobira.i18n.LanguageStore
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener
import java.util.concurrent.TimeUnit

data class RiotUser(val puuid: String?, val displayName: String)

data class MintResult(val token: String, val sso: Map<String, String>)

data class QrSessionInfo(val lat: Double?, val lon: Double?, val timestampMs: Long?)

object RiotApi {
    private val JSON = "application/json; charset=utf-8".toMediaType()

    private val client = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .writeTimeout(20, TimeUnit.SECONDS)
        .build()

    private const val ACCOUNT_HOST = "https://account.riotgames.com"
    private const val AUTH_HOST = "https://auth.riotgames.com"
    private const val RSO_HOST = "https://authenticate.riotgames.com"
    private const val MPS_URL = "https://riot-geo.mps.si.riotgames.com/mps/v1/app/riotmobile-mfa/device"
    private const val MFA_VERIFY_URL = "https://api.account.riotgames.com/mfa/v1/factor/riotmobile/verify"
    private const val MFA_FACTORS_URL = "$ACCOUNT_HOST/api/mfa/v2/factors"
    private const val MFA_ENABLE_URL = "$ACCOUNT_HOST/api/mfa/v2/factors/riotmobile/enable"

    private const val WEB_UA =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/149.0.0.0 Safari/537.36"
    private const val RSO_UA =
        "RiotGamesApi/26.3.0.0 rso-authenticator (Android;12.31;SKQ1.211019.001 test-keys;) ritoplus/5.3.0"

    val SSO_COOKIE_NAMES = listOf("ssid", "clid", "csid", "tdid", "sub", "ccid", "asid")

    private fun JSONObject.str(name: String): String? =
        if (isNull(name)) null else optString(name).takeIf { it.isNotBlank() }

    private fun cookieHeader(cookies: Map<String, String>): String =
        cookies.entries.joinToString("; ") { "${it.key}=${it.value}" }

    fun parseCookieHeader(header: String?): Map<String, String> {
        val out = LinkedHashMap<String, String>()
        if (header.isNullOrBlank()) return out
        for (part in header.split(';')) {
            val idx = part.indexOf('=')
            if (idx <= 0) continue
            val name = part.substring(0, idx).trim()
            val value = part.substring(idx + 1).trim()
            if (name.isNotEmpty()) out[name] = value
        }
        return out
    }

    fun fetchUser(accountCookies: Map<String, String>, csrf: String): RiotUser {
        val req = Request.Builder()
            .url("$ACCOUNT_HOST/api/account/v1/user")
            .header("accept", "application/json")
            .header("accept-language", "en-US,en;q=0.9")
            .header("cache-control", "no-cache")
            .header("cookie", cookieHeader(accountCookies))
            .header("csrf-token", csrf)
            .header("origin", ACCOUNT_HOST)
            .header("referer", "$ACCOUNT_HOST/")
            .header("pragma", "no-cache")
            .header("user-agent", WEB_UA)
            .get()
            .build()
        client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) error(LanguageStore.current().riotAccountRejected(resp.code))
            val o = JSONObject(resp.body?.string() ?: "{}")
            val alias = o.optJSONObject("alias")
            val game = alias?.str("game_name")
            val tag = alias?.str("tag_line")
            val username = o.str("username")
            val display = when {
                game != null && tag != null -> "$game#$tag"
                game != null -> game
                username != null -> username
                else -> LanguageStore.current().defaultRiotAccount
            }
            return RiotUser(o.str("puuid") ?: o.str("sub"), display)
        }
    }

    private fun accountApiBuilder(url: String, accountCookies: Map<String, String>, csrf: String): Request.Builder =
        Request.Builder()
            .url(url)
            .header("accept", "application/json")
            .header("accept-language", "en-US,en;q=0.9")
            .header("cache-control", "no-cache")
            .header("cookie", cookieHeader(accountCookies))
            .header("csrf-token", csrf)
            .header("origin", ACCOUNT_HOST)
            .header("referer", "$ACCOUNT_HOST/")
            .header("pragma", "no-cache")
            .header("user-agent", WEB_UA)

    /** Returns whether email MFA is enabled, or null when the factors list could not be read. */
    fun emailMfaEnabled(accountCookies: Map<String, String>, csrf: String): Boolean? {
        val req = accountApiBuilder(MFA_FACTORS_URL, accountCookies, csrf).get().build()
        return runCatching {
            client.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) return@use null
                val text = resp.body?.string().orEmpty()
                val root = JSONTokener(text).nextValue()
                val items: JSONArray = when (root) {
                    is JSONArray -> root
                    is JSONObject -> root.optJSONArray("factors") ?: return@use false
                    else -> return@use null
                }
                for (i in 0 until items.length()) {
                    val f = items.optJSONObject(i) ?: continue
                    if (f.optString("factor").equals("email", ignoreCase = true)) {
                        return@use f.optString("status").equals("enabled", ignoreCase = true)
                    }
                }
                false
            }
        }.getOrNull()
    }

    /**
     * Enrols Riot Mobile MFA over an authenticated account.riotgames.com session and returns the
     * freshly generated TOTP seed. Riot only returns a secret while no Riot Mobile factor is active.
     */
    fun enableRiotMobile(accountCookies: Map<String, String>, csrf: String): String {
        val s = LanguageStore.current()
        val req = accountApiBuilder(MFA_ENABLE_URL, accountCookies, csrf)
            .header("content-type", "application/json")
            .post(ByteArray(0).toRequestBody(JSON))
            .build()
        client.newCall(req).execute().use { resp ->
            val text = resp.body?.string().orEmpty()
            val secret = runCatching { JSONObject(text).str("secret") }.getOrNull()
            if (!secret.isNullOrBlank() && Base32.isValid(secret)) return Base32.clean(secret)
            if (!resp.isSuccessful) {
                val lower = text.lowercase()
                when {
                    resp.code == 401 || resp.code == 403 -> error(s.sessionExpiredRelink)
                    "email" in lower -> error(s.errEmailMfaRequired)
                    resp.code == 409 || "already" in lower || "enabled" in lower ->
                        error(s.errRiotMobileAlreadyEnabled)
                    else -> error(s.enableMfaFailed(resp.code))
                }
            }
            // 2xx without a secret: Riot only omits it when a Riot Mobile factor is already active.
            error(s.errNoSecret)
        }
    }

    fun mintAccessToken(sso: Map<String, String>): MintResult? {
        if (sso["ssid"].isNullOrEmpty()) return null
        val payload = JSONObject()
            .put("client_id", "ritoplus")
            .put("nonce", "1")
            .put("redirect_uri", "http://localhost/redirect")
            .put("response_type", "token id_token")
            .put(
                "scope",
                "openid account link ban lol summoner offline_access riot://riot.authenticator/session.auth",
            )
            .toString()
        val filtered = sso.filterKeys { it in SSO_COOKIE_NAMES }
        val req = Request.Builder()
            .url("$AUTH_HOST/api/v1/authorization")
            .header("Content-Type", "application/json")
            .header("User-Agent", WEB_UA)
            .header("Cookie", cookieHeader(filtered))
            .post(payload.toRequestBody(JSON))
            .build()
        client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) return null
            val o = JSONObject(resp.body?.string() ?: return null)
            if (o.optString("type") != "response") return null
            val uri = o.optJSONObject("response")?.optJSONObject("parameters")?.optString("uri") ?: ""
            val match = Regex("access_token=([^&]+)").find(uri) ?: return null
            // Riot rotates the SSO cookies on reauth; the rotated values must be kept or the session dies.
            val updated = filtered.toMutableMap()
            for (header in resp.headers("Set-Cookie")) {
                val pair = header.substringBefore(';')
                val idx = pair.indexOf('=')
                if (idx <= 0) continue
                val name = pair.substring(0, idx).trim()
                val value = pair.substring(idx + 1).trim()
                if (name in SSO_COOKIE_NAMES && value.isNotEmpty()) updated[name] = value
            }
            return MintResult(match.groupValues[1], updated)
        }
    }

    fun jwtExpiry(token: String): Long {
        return try {
            val part = token.split('.')[1]
            val decoded = Base64.decode(part, Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING)
            JSONObject(String(decoded, Charsets.UTF_8)).optLong("exp", 0L)
        } catch (e: Exception) {
            0L
        }
    }

    fun isJwtValid(token: String?, nowSeconds: Long = System.currentTimeMillis() / 1000): Boolean {
        if (token.isNullOrBlank()) return false
        val exp = jwtExpiry(token)
        return exp == 0L || exp > nowSeconds
    }

    private fun rsoRequest(path: String, accessToken: String, body: JSONObject? = null): JSONObject? {
        val builder = Request.Builder()
            .url("$RSO_HOST$path")
            .header("Authorization", "Bearer $accessToken")
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .header("User-Agent", RSO_UA)
        if (body != null) builder.post(body.toString().toRequestBody(JSON)) else builder.get()
        client.newCall(builder.build()).execute().use { resp ->
            val text = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) error(LanguageStore.current().riotRejected(resp.code))
            return if (text.isBlank()) JSONObject() else JSONObject(text)
        }
    }

    fun qrSessionInfo(accessToken: String, suuid: String, cluster: String): QrSessionInfo {
        val o = rsoRequest(
            "/api/v1/session/info?suuid=${encode(suuid)}&cluster=${encode(cluster)}",
            accessToken,
        ) ?: JSONObject()
        var lat: Double? = null
        var lon: Double? = null
        var ts: Long? = null
        for (key in listOf("request", "auth_session")) {
            val node = o.optJSONObject(key) ?: continue
            val geo = node.optJSONObject("geolocation")
            if (geo != null) {
                val la = geo.optDouble("lat", Double.NaN)
                val lo = geo.optDouble("lon", Double.NaN)
                if (!la.isNaN() && !lo.isNaN() && (la != 0.0 || lo != 0.0)) {
                    lat = la
                    lon = lo
                }
            }
            if (ts == null && !node.isNull("timestamp")) {
                ts = node.optString("timestamp").toLongOrNull() ?: node.optLong("timestamp", 0L).takeIf { it > 0 }
            }
            if (lat != null) break
        }
        return QrSessionInfo(lat, lon, ts)
    }

    fun qrApprove(accessToken: String, suuid: String, cluster: String, remember: Boolean = true): Boolean {
        val body = JSONObject().put("suuid", suuid).put("cluster", cluster).put("remember", remember)
        val o = rsoRequest("/api/v1/session/authentication", accessToken, body) ?: JSONObject()
        return o.length() == 0 || o.optBoolean("success", false)
    }

    fun registerPushDevice(accessToken: String, fcmToken: String): Boolean {
        val body = JSONObject()
            .put("device_token", fcmToken)
            .put("platform", "android")
            .put("locale", "en-US")
            .toString()
        val req = Request.Builder()
            .url(MPS_URL)
            .header("Authorization", "Bearer $accessToken")
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .put(body.toRequestBody(JSON))
            .build()
        client.newCall(req).execute().use { return it.isSuccessful }
    }

    /**
     * Finishes Riot Mobile enrolment: confirms the pending factor with a TOTP generated from its
     * seed. Scanning Riot's enrolment QR only stores the seed; without this call the factor stays
     * NOT ACTIVATED and Riot never sends push approvals for it.
     */
    fun verifyRiotMobile(
        accessToken: String,
        seedBase32: String,
        device: String,
    ): Int {
        val body = JSONObject()
            .put("device", device)
            .put("otp", Totp.code(seedBase32, System.currentTimeMillis() / 1000))
            .toString()
        val req = Request.Builder()
            .url(MFA_VERIFY_URL)
            .header("Authorization", "Bearer $accessToken")
            .header("Content-Type", "application/json; charset=utf-8")
            .header("Accept", "application/json")
            .post(body.toRequestBody(JSON))
            .build()
        client.newCall(req).execute().use { return it.code }
    }

    fun respondMfa(
        suuid: String,
        cluster: String,
        puuid: String,
        seedBase32: String,
        approve: Boolean,
        nowSeconds: Long = System.currentTimeMillis() / 1000,
    ): Boolean {
        val body = JSONObject()
            .put("suuid", suuid)
            .put("cluster", cluster)
            .put("puuid", puuid)
            .put("totp", Totp.code(seedBase32, nowSeconds))
            .put("action", if (approve) "approve" else "deny")
            .put("known_value", JSONObject.NULL)
            .toString()
        val req = Request.Builder()
            .url("$RSO_HOST/api/v1/session/totp-verification")
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .post(body.toRequestBody(JSON))
            .build()
        client.newCall(req).execute().use { return it.isSuccessful }
    }

    private fun encode(s: String): String = java.net.URLEncoder.encode(s, "UTF-8")
}
