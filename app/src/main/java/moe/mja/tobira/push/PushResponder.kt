package moe.mja.tobira.push

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import moe.mja.tobira.core.riot.RiotApi
import moe.mja.tobira.core.vault.Account
import moe.mja.tobira.core.vault.VaultData
import moe.mja.tobira.core.vault.VaultStore
import moe.mja.tobira.i18n.LanguageStore
import java.util.concurrent.TimeUnit

object PushResponder {
    fun findAccount(vault: VaultData, puuid: String?): Account? {
        if (puuid.isNullOrEmpty()) return null
        return vault.accounts.firstOrNull { it.puuid == puuid }
            ?: vault.accounts.firstOrNull { vault.sessions[it.id]?.puuid == puuid }
    }

    fun isStale(data: Map<String, String>, nowMs: Long = System.currentTimeMillis()): Boolean {
        val attempted = data["attempted_at"]?.toLongOrNull() ?: return false
        return nowMs - attempted > TimeUnit.SECONDS.toMillis(180)
    }

    suspend fun respond(context: Context, data: Map<String, String>, approve: Boolean): Pair<Boolean, String> =
        withContext(Dispatchers.IO) {
            VaultStore.init(context)
            val s = LanguageStore.current()
            val puuid = data["puuid"]
            val suuid = data["suuid"]
            val cluster = data["cluster"]
            if (puuid.isNullOrEmpty() || suuid.isNullOrEmpty() || cluster.isNullOrEmpty()) {
                return@withContext false to s.responderIncomplete
            }
            val account = findAccount(VaultStore.data.value, puuid)
                ?: return@withContext false to s.responderAccountNotFound
            val ok = runCatching {
                RiotApi.respondMfa(suuid, cluster, puuid, account.secret, approve)
            }.getOrDefault(false)
            if (ok) {
                true to (if (approve) s.responderApproved else s.responderDenied)
            } else {
                false to s.responderFailed
            }
        }
}
