package moe.mja.tobira.push

import android.content.Context
import android.util.Log
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import moe.mja.tobira.core.riot.RiotApi
import moe.mja.tobira.core.riot.RiotController
import moe.mja.tobira.core.vault.FcmCredentials
import moe.mja.tobira.core.vault.VaultStore

/**
 * Runs the Riot push listener only while an activity is visible. There is no service, receiver or
 * socket once the app leaves the foreground.
 */
object PushManager {
    private const val TAG = "TobiraPush"
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var foreground = false
    private var generation = 0
    private var sessionJob: Job? = null
    private var client: FcmPushClient? = null

    @Synchronized
    fun onForeground(context: Context) {
        foreground = true
        reconcile(context.applicationContext)
    }

    @Synchronized
    fun onBackground() {
        foreground = false
        stopSessionLocked()
        PushBus.status.value = "off"
    }

    /** Re-evaluates whether the listener should run. Call while the app is in the foreground. */
    @Synchronized
    fun sync(context: Context) {
        reconcile(context.applicationContext)
    }

    @Synchronized
    fun stop(context: Context) {
        foreground = false
        stopSessionLocked()
        PushBus.status.value = "off"
    }

    private fun reconcile(app: Context) {
        val vault = VaultStore.data.value
        val shouldRun = foreground && vault.pushEnabled && vault.sessions.isNotEmpty()
        if (!shouldRun) {
            stopSessionLocked()
            PushBus.status.value = "off"
            return
        }
        if (sessionJob?.isActive == true) return
        val gen = ++generation
        sessionJob = scope.launch { runSession(app, gen) }
    }

    private fun stopSessionLocked() {
        generation++
        client?.stop()
        client = null
        sessionJob?.cancel()
        sessionJob = null
    }

    private suspend fun runSession(app: Context, gen: Int) {
        PushBus.status.value = "connecting"
        while (currentCoroutineContext().isActive) {
            if (!isCurrent(gen)) return
            try {
                val vault = VaultStore.data.value
                val creds = vault.fcm ?: FcmRegister.register().also { c ->
                    if (!isCurrent(gen)) return
                    VaultStore.update { it.copy(fcm = c) }
                    Log.i(TAG, "new FCM credentials saved")
                }
                if (!isCurrent(gen)) return
                registerDevices(creds, gen)
                if (!isCurrent(gen)) return
                val pushClient = FcmPushClient(
                    creds = creds,
                    initialPersistentIds = VaultStore.data.value.persistentIds,
                    onPush = { data, _ -> handlePush(data) },
                    onState = { state ->
                        synchronized(this) {
                            if (gen == generation) PushBus.status.value = state
                        }
                    },
                    onPersistentIds = { ids -> VaultStore.update { it.copy(persistentIds = ids) } },
                )
                val accepted = synchronized(this) {
                    if (gen != generation || !foreground) {
                        false
                    } else {
                        client = pushClient
                        true
                    }
                }
                if (!accepted) {
                    pushClient.stop()
                    return
                }
                pushClient.run()
                synchronized(this) { if (client === pushClient) client = null }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (!isCurrent(gen)) return
                val reason = e.message ?: e.javaClass.simpleName
                Log.e(TAG, "push session failed: $reason")
                PushBus.status.value = "error"
            }
            if (!isCurrent(gen)) return
            delay(15_000)
        }
    }

    private fun isCurrent(gen: Int): Boolean = synchronized(this) {
        val vault = VaultStore.data.value
        foreground && gen == generation && vault.pushEnabled && vault.sessions.isNotEmpty()
    }

    private suspend fun registerDevices(creds: FcmCredentials, gen: Int) {
        val sessions = VaultStore.data.value.sessions.values.toList()
        for (session in sessions) {
            if (!isCurrent(gen)) return
            if (session.pushToken == creds.fcmToken) continue
            val token = RiotController.ensureAccessToken(session.accountId) ?: continue
            if (!isCurrent(gen)) return
            val ok = runCatching { RiotApi.registerPushDevice(token, creds.fcmToken) }.getOrDefault(false)
            if (ok) {
                Log.i(TAG, "account ${session.accountId} registered for push")
                VaultStore.update { v ->
                    val cur = v.sessions[session.accountId] ?: return@update v
                    v.copy(sessions = v.sessions + (session.accountId to cur.copy(pushToken = creds.fcmToken)))
                }
            } else {
                Log.w(TAG, "push registration failed for account ${session.accountId}")
            }
        }
    }

    private fun handlePush(data: Map<String, String>) {
        if (PushResponder.isStale(data)) {
            Log.i(TAG, "stale push ignored")
            return
        }
        val vault = VaultStore.data.value
        if (PushResponder.findAccount(vault, data["puuid"]) == null) {
            Log.w(TAG, "push for unknown account ignored")
            return
        }
        if (data["suuid"] == null || data["cluster"] == null) return
        PushBus.events.tryEmit(data)
    }
}
