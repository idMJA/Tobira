package moe.mja.tobira.core.backup

import moe.mja.tobira.core.vault.Account
import moe.mja.tobira.core.vault.RiotSession
import moe.mja.tobira.core.vault.VaultData
import moe.mja.tobira.core.vault.VaultJson
import org.json.JSONArray
import org.json.JSONObject

data class BackupPrefs(
    val lang: String? = null,
    val oledBlack: Boolean? = null,
)

data class BackupContent(
    val vault: VaultData,
    val prefs: BackupPrefs = BackupPrefs(),
)

data class DecodedBackup(
    val content: BackupContent,
    val createdAt: Long,
)

data class BackupPreview(
    val accountCount: Int,
    val linkedCount: Int,
    val labels: List<String>,
    val createdAt: Long,
)

data class RestoreSummary(
    val backupAccounts: Int,
    val backupLinked: Int,
    val localAccounts: Int,
    val newAccounts: Int,
    val duplicates: Int,
    val labels: List<String>,
    val createdAt: Long,
)

enum class RestoreMode { MERGE, REPLACE }

/**
 * Plaintext payload inside the encrypted backup envelope.
 *
 * Device-bound material (FCM credentials, persistent message ids, access tokens, push tokens)
 * is never written to a backup; Tobira re-registers the device after a restore.
 */
object BackupPayload {
    const val VERSION = 1

    fun snapshot(vault: VaultData): VaultData {
        val ids = vault.accounts.map { it.id }.toSet()
        val sessions = LinkedHashMap<String, RiotSession>()
        for ((accountId, session) in vault.sessions) {
            if (accountId !in ids) continue
            sessions[accountId] = session.copy(
                accountId = accountId,
                accessToken = null,
                tokenExpiresAt = 0L,
                pushToken = null,
            )
        }
        return VaultData(
            accounts = vault.accounts,
            sessions = sessions,
            fcm = null,
            persistentIds = emptyList(),
            pushEnabled = vault.pushEnabled,
        )
    }

    fun content(vault: VaultData, prefs: BackupPrefs): BackupContent =
        BackupContent(snapshot(vault), prefs)

    fun encode(content: BackupContent, createdAt: Long = System.currentTimeMillis()): String {
        val root = JSONObject()
        root.put("version", VERSION)
        root.put("createdAt", createdAt)
        root.put("content", contentJson(BackupContent(snapshot(content.vault), content.prefs)))
        return root.toString()
    }

    fun decode(text: String): DecodedBackup? {
        return try {
            val root = JSONObject(text)
            if (root.optInt("version", -1) != VERSION) return null
            val c = root.optJSONObject("content") ?: return null
            val vaultObj = c.optJSONObject("vault") ?: return null
            val vault = snapshot(VaultJson.decode(vaultObj.toString()))
            val prefsObj = c.optJSONObject("prefs")
            val prefs = BackupPrefs(
                lang = prefsObj?.optString("lang")?.takeIf { it.isNotBlank() },
                oledBlack = prefsObj?.takeIf { it.has("oledBlack") && !it.isNull("oledBlack") }?.optBoolean("oledBlack"),
            )
            DecodedBackup(BackupContent(vault, prefs), root.optLong("createdAt", 0L))
        } catch (_: Exception) {
            null
        }
    }

    fun preview(content: BackupContent, createdAt: Long): BackupPreview {
        val ids = content.vault.accounts.map { it.id }.toSet()
        return BackupPreview(
            accountCount = content.vault.accounts.size,
            linkedCount = content.vault.sessions.keys.count { it in ids },
            labels = content.vault.accounts.map { it.label },
            createdAt = createdAt,
        )
    }

    /** Stable hash of everything that is backed up, independent of JSON key order and timestamps. */
    fun contentHash(content: BackupContent): String =
        BackupCrypto.sha256Hex(canonical(contentJson(BackupContent(snapshot(content.vault), content.prefs))))

    /**
     * True when two vault entries describe the same Riot account: same puuid when both know it,
     * otherwise the same TOTP factor (secret), otherwise the same Riot ID when neither is linked.
     */
    fun sameAccount(a: Account, b: Account): Boolean {
        if (a.id == b.id) return true
        val ap = a.puuid?.takeIf { it.isNotBlank() }
        val bp = b.puuid?.takeIf { it.isNotBlank() }
        if (ap != null && bp != null) return ap == bp
        if (a.secret.isNotBlank() && a.secret == b.secret) return true
        if (ap == null && bp == null) {
            val ar = a.riotId?.takeIf { it.isNotBlank() }
            val br = b.riotId?.takeIf { it.isNotBlank() }
            if (ar != null && br != null) return ar.equals(br, ignoreCase = true)
        }
        return false
    }

    fun summarize(local: BackupContent, backup: BackupContent, createdAt: Long): RestoreSummary {
        val backupVault = snapshot(backup.vault)
        val backupIds = backupVault.accounts.map { it.id }.toSet()
        val duplicates = backupVault.accounts.count { b -> local.vault.accounts.any { sameAccount(it, b) } }
        return RestoreSummary(
            backupAccounts = backupVault.accounts.size,
            backupLinked = backupVault.sessions.keys.count { it in backupIds },
            localAccounts = local.vault.accounts.size,
            newAccounts = (backupVault.accounts.size - duplicates).coerceAtLeast(0),
            duplicates = duplicates,
            labels = backupVault.accounts.map { it.label },
            createdAt = createdAt,
        )
    }

    /**
     * Conflict merge when both this device and Google Drive changed since the last sync.
     * Accounts and sessions are unioned by identity (not just id): duplicate entries for the same
     * Riot account collapse into one, local data wins, and remote metadata/sessions are used when
     * the local entry is missing them. Local preferences win.
     */
    fun merge(local: BackupContent, remote: BackupContent): BackupContent =
        mergeCandidates(
            localAccounts = local.vault.accounts,
            localSessions = local.vault.sessions,
            remoteAccounts = remote.vault.accounts,
            remoteSessions = remote.vault.sessions,
            localPrefs = local.prefs,
            pushEnabled = local.vault.pushEnabled,
        )

    /**
     * Pure merge used by sync and offline restore fallback. When several entries share an
     * identity, the one with a linked session wins, then one flagged active, then the local one.
     */
    fun mergeCandidates(
        localAccounts: List<Account>,
        localSessions: Map<String, RiotSession>,
        remoteAccounts: List<Account>,
        remoteSessions: Map<String, RiotSession>,
        localPrefs: BackupPrefs,
        pushEnabled: Boolean,
    ): BackupContent {
        data class Candidate(val account: Account, val session: RiotSession?, val local: Boolean)

        val candidates = localAccounts.map { Candidate(it, localSessions[it.id], true) } +
            remoteAccounts.map { Candidate(it, remoteSessions[it.id], false) }
        val groups = ArrayList<MutableList<Candidate>>()
        for (candidate in candidates) {
            val group = groups.firstOrNull { g -> g.any { sameAccount(it.account, candidate.account) } }
            if (group != null) group.add(candidate) else groups.add(mutableListOf(candidate))
        }
        val accounts = ArrayList<Account>()
        val sessions = LinkedHashMap<String, RiotSession>()
        for (group in groups) {
            val chosen = group.maxWithOrNull(
                compareBy<Candidate>(
                    { !it.session?.sso.isNullOrEmpty() },
                    { it.local },
                    { it.account.riotMobileActive },
                )
            ) ?: continue
            val account = chosen.account.copy(
                puuid = chosen.account.puuid ?: group.firstNotNullOfOrNull { it.account.puuid },
                riotId = chosen.account.riotId ?: group.firstNotNullOfOrNull { it.account.riotId },
                riotMobileActive = group.any { it.account.riotMobileActive },
            )
            accounts.add(account)
            val session = chosen.session ?: group.firstNotNullOfOrNull { it.session }
            if (session != null) sessions[account.id] = session.copy(accountId = account.id)
        }
        val vault = VaultData(
            accounts = accounts,
            sessions = sessions,
            fcm = null,
            persistentIds = emptyList(),
            pushEnabled = pushEnabled,
        )
        return BackupContent(vault, localPrefs)
    }

    /** Replaces backup data as-is (still collapsing duplicate identities inside the backup). */
    fun replace(backup: BackupContent): BackupContent =
        mergeCandidates(
            localAccounts = emptyList(),
            localSessions = emptyMap(),
            remoteAccounts = backup.vault.accounts,
            remoteSessions = backup.vault.sessions,
            localPrefs = backup.prefs,
            pushEnabled = backup.vault.pushEnabled,
        )

    private fun contentJson(content: BackupContent): JSONObject = JSONObject().apply {
        put("vault", JSONObject(VaultJson.encode(snapshot(content.vault))))
        put("prefs", JSONObject().apply {
            content.prefs.lang?.let { put("lang", it) }
            content.prefs.oledBlack?.let { put("oledBlack", it) }
        })
    }

    private fun canonical(value: Any?): String = when (value) {
        null, JSONObject.NULL -> "null"
        is JSONObject -> value.keys().asSequence().sorted().joinToString(",", "{", "}") { key ->
            JSONObject.quote(key) + ":" + canonical(value.get(key))
        }
        is JSONArray -> (0 until value.length()).joinToString(",", "[", "]") { canonical(value.get(it)) }
        is String -> JSONObject.quote(value)
        is Number, is Boolean -> value.toString()
        else -> JSONObject.quote(value.toString())
    }
}
