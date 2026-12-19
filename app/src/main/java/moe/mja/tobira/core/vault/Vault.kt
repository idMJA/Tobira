package moe.mja.tobira.core.vault

import org.json.JSONArray
import org.json.JSONObject

data class Account(
    val id: String,
    val label: String,
    val secret: String,
    val puuid: String? = null,
    val riotId: String? = null,
    val riotMobileActive: Boolean = false,
)

data class RiotSession(
    val accountId: String,
    val sso: Map<String, String>,
    val puuid: String? = null,
    val riotId: String? = null,
    val accessToken: String? = null,
    val tokenExpiresAt: Long = 0L,
    val pushToken: String? = null,
)

data class FcmCredentials(
    val publicKey: String,
    val privateKey: String,
    val authSecret: String,
    val appId: String,
    val androidId: String,
    val securityToken: String,
    val gcmToken: String,
    val fcmToken: String,
)

data class VaultData(
    val accounts: List<Account> = emptyList(),
    val sessions: Map<String, RiotSession> = emptyMap(),
    val fcm: FcmCredentials? = null,
    val persistentIds: List<String> = emptyList(),
    val pushEnabled: Boolean = true,
)

object VaultJson {
    fun encode(v: VaultData): String {
        val root = JSONObject()
        root.put("version", 2)
        root.put("accounts", JSONArray().apply { v.accounts.forEach { put(accountToJson(it)) } })
        root.put("sessions", JSONObject().apply { v.sessions.forEach { (k, s) -> put(k, sessionToJson(s)) } })
        v.fcm?.let { root.put("fcm", fcmToJson(it)) }
        root.put("persistentIds", JSONArray(v.persistentIds))
        root.put("pushEnabled", v.pushEnabled)
        return root.toString()
    }

    fun decode(text: String): VaultData {
        val root = JSONObject(text)
        val accounts = ArrayList<Account>()
        root.optJSONArray("accounts")?.let { arr ->
            for (i in 0 until arr.length()) accounts.add(accountFromJson(arr.getJSONObject(i)))
        }
        val sessions = HashMap<String, RiotSession>()
        root.optJSONObject("sessions")?.let { obj ->
            for (key in obj.keys()) sessions[key] = sessionFromJson(obj.getJSONObject(key))
        }
        val fcm = root.optJSONObject("fcm")?.let { fcmFromJson(it) }
        val pids = ArrayList<String>()
        root.optJSONArray("persistentIds")?.let { arr ->
            for (i in 0 until arr.length()) pids.add(arr.getString(i))
        }
        return VaultData(
            accounts = accounts,
            sessions = sessions,
            fcm = fcm,
            persistentIds = pids,
            pushEnabled = root.optBoolean("pushEnabled", true),
        )
    }

    private fun accountToJson(a: Account) = JSONObject().apply {
        put("id", a.id)
        put("label", a.label)
        put("secret", a.secret)
        a.puuid?.let { put("puuid", it) }
        a.riotId?.let { put("riotId", it) }
        put("riotMobileActive", a.riotMobileActive)
    }

    // Vault v1 stored issuer/algorithm/digits/period for generic authenticator seeds. Those keys
    // are ignored now: every account is a Riot Mobile seed using SHA256 / 6 digits / 30 seconds.
    private fun accountFromJson(o: JSONObject) = Account(
        id = o.getString("id"),
        label = o.optString("label", "Riot account"),
        secret = o.getString("secret"),
        puuid = o.optString("puuid").takeIf { it.isNotEmpty() && !o.isNull("puuid") },
        riotId = o.optString("riotId").takeIf { it.isNotEmpty() && !o.isNull("riotId") },
        riotMobileActive = o.optBoolean("riotMobileActive", false),
    )

    private fun mapToJson(m: Map<String, String>) = JSONObject().apply { m.forEach { (k, v) -> put(k, v) } }

    private fun mapFromJson(o: JSONObject): Map<String, String> {
        val out = LinkedHashMap<String, String>()
        for (k in o.keys()) out[k] = o.getString(k)
        return out
    }

    private fun sessionToJson(s: RiotSession) = JSONObject().apply {
        put("accountId", s.accountId)
        put("sso", mapToJson(s.sso))
        s.puuid?.let { put("puuid", it) }
        s.riotId?.let { put("riotId", it) }
        s.accessToken?.let { put("accessToken", it) }
        put("tokenExpiresAt", s.tokenExpiresAt)
        s.pushToken?.let { put("pushToken", it) }
    }

    private fun sessionFromJson(o: JSONObject) = RiotSession(
        accountId = o.getString("accountId"),
        sso = o.optJSONObject("sso")?.let { mapFromJson(it) } ?: emptyMap(),
        puuid = o.optString("puuid").takeIf { it.isNotEmpty() && !o.isNull("puuid") },
        riotId = o.optString("riotId").takeIf { it.isNotEmpty() && !o.isNull("riotId") },
        accessToken = o.optString("accessToken").takeIf { it.isNotEmpty() && !o.isNull("accessToken") },
        tokenExpiresAt = o.optLong("tokenExpiresAt", 0L),
        pushToken = o.optString("pushToken").takeIf { it.isNotEmpty() && !o.isNull("pushToken") },
    )

    private fun fcmToJson(f: FcmCredentials) = JSONObject().apply {
        put("publicKey", f.publicKey)
        put("privateKey", f.privateKey)
        put("authSecret", f.authSecret)
        put("appId", f.appId)
        put("androidId", f.androidId)
        put("securityToken", f.securityToken)
        put("gcmToken", f.gcmToken)
        put("fcmToken", f.fcmToken)
    }

    private fun fcmFromJson(o: JSONObject) = FcmCredentials(
        publicKey = o.getString("publicKey"),
        privateKey = o.getString("privateKey"),
        authSecret = o.getString("authSecret"),
        appId = o.getString("appId"),
        androidId = o.getString("androidId"),
        securityToken = o.getString("securityToken"),
        gcmToken = o.getString("gcmToken"),
        fcmToken = o.getString("fcmToken"),
    )
}
