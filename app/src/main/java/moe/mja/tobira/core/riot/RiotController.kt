package moe.mja.tobira.core.riot

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import moe.mja.tobira.core.vault.Account
import moe.mja.tobira.core.vault.RiotSession
import moe.mja.tobira.core.vault.VaultStore
import moe.mja.tobira.i18n.LanguageStore
import moe.mja.tobira.push.PushManager
import java.util.UUID

data class AccountValidation(
    val checked: Boolean,
    val valid: Boolean?,
    val session: RiotSession?,
    val active: Boolean?,
)

object RiotController {
    // Riot rotates the SSO cookies on every token mint, so concurrent mints with the same
    // stored cookies would invalidate each other.
    private val mintMutex = Mutex()

    suspend fun fetchCsrf(accountCookies: Map<String, String>, userAgent: String? = null): String? =
        withContext(Dispatchers.IO) { RiotApi.fetchCsrfToken(accountCookies, userAgent) }

    private fun resolveCsrf(
        accountCookies: Map<String, String>,
        csrf: String,
        userAgent: String?,
    ): String {
        if (csrf.isNotBlank()) return csrf
        val s = LanguageStore.current()
        return RiotApi.fetchCsrfToken(accountCookies, userAgent)
            ?: accountCookies["a12l-csrf-prod"]?.takeIf { it.isNotBlank() }
            ?: throw RiotAccountSessionException(s.errAccountSession)
    }

    suspend fun linkSession(
        context: Context,
        accountId: String,
        accountCookies: Map<String, String>,
        csrf: String,
        sso: Map<String, String>,
        userAgent: String? = null,
    ): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            val s = LanguageStore.current()
            val token = resolveCsrf(accountCookies, csrf, userAgent)
            val user = RiotApi.fetchUser(accountCookies, token, userAgent)
            val mint = RiotApi.mintAccessToken(sso) ?: error(s.linkRejected)
            val exp = RiotApi.jwtExpiry(mint.token)
            val display = user.displayName.ifBlank { s.defaultRiotAccount }
            VaultStore.update { v ->
                val accounts = v.accounts.map { a ->
                    if (a.id != accountId) a else a.copy(
                        puuid = user.puuid ?: a.puuid,
                        riotId = user.displayName.ifBlank { a.riotId ?: s.defaultRiotAccount },
                    )
                }
                val session = RiotSession(
                    accountId = accountId,
                    sso = mint.sso,
                    puuid = user.puuid,
                    riotId = display,
                    accessToken = mint.token,
                    tokenExpiresAt = exp,
                )
                v.copy(accounts = accounts, sessions = v.sessions + (accountId to session))
            }
            PushManager.sync(context)
            val activation = activateRiotMobile(accountId)
            if (activation.isSuccess) s.linkedActive(display)
            else s.linkedInactive(display, activation.exceptionOrNull()?.message ?: s.unknownError)
        }
    }

    /**
     * Web-login enrolment: enables Riot Mobile MFA on the freshly signed-in account, stores the
     * returned seed plus the Riot session, and confirms the factor so push approvals start.
     */
    suspend fun enrollAccount(
        context: Context,
        accountCookies: Map<String, String>,
        csrf: String,
        sso: Map<String, String>,
        replaceExisting: Boolean = false,
        userAgent: String? = null,
    ): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            val s = LanguageStore.current()
            val token = resolveCsrf(accountCookies, csrf, userAgent)
            val user = RiotApi.fetchUser(accountCookies, token, userAgent)
            val puuid = user.puuid
            val vault = VaultStore.data.value
            val existing = if (puuid == null) null else vault.accounts.firstOrNull { a ->
                a.puuid == puuid || vault.sessions[a.id]?.puuid == puuid
            }
            if (existing != null) error(s.errAccountAlreadyAdded)
            val factors = RiotApi.mfaFactors(accountCookies, token, userAgent)
            if (factors?.emailEnabled == false) error(s.errEmailMfaRequired)
            if (factors?.riotMobileEnabled == true && !replaceExisting) {
                throw RiotMobileReplaceRequiredException()
            }
            // Enable the factor before minting the RSO token: minting rotates the SSO cookies,
            // and enabling must use the freshly signed-in account session.
            val secret = try {
                RiotApi.enableRiotMobile(accountCookies, token, allowReplace = replaceExisting, userAgent = userAgent)
            } catch (e: RiotMobileReplaceRequiredException) {
                if (factors?.riotMobileEnabled == false && factors.thirdPartyEnabled) {
                    error(s.errThirdPartyMfaEnabled)
                }
                throw e
            }
            val id = UUID.randomUUID().toString()
            val display = user.displayName.ifBlank { s.defaultRiotAccount }
            val mint = RiotApi.mintAccessToken(sso)
            if (mint == null) {
                // The factor already exists on Riot's side; keep its seed even when the session
                // could not be linked, so the account can still generate codes and be relinked.
                VaultStore.update { v ->
                    val account = Account(
                        id = id,
                        label = display,
                        secret = secret,
                        puuid = puuid,
                        riotId = display,
                        riotMobileActive = false,
                    )
                    v.copy(accounts = v.accounts + account)
                }
                return@runCatching s.enrolledInactive(display, s.sessionNotLinked)
            }
            val exp = RiotApi.jwtExpiry(mint.token)
            VaultStore.update { v ->
                val account = Account(
                    id = id,
                    label = display,
                    secret = secret,
                    puuid = puuid,
                    riotId = display,
                    riotMobileActive = false,
                )
                val session = RiotSession(
                    accountId = id,
                    sso = mint.sso,
                    puuid = puuid,
                    riotId = display,
                    accessToken = mint.token,
                    tokenExpiresAt = exp,
                )
                v.copy(accounts = v.accounts + account, sessions = v.sessions + (id to session))
            }
            val activation = activateRiotMobile(id)
            PushManager.sync(context)
            if (activation.isSuccess) s.enrolledActive(display)
            else s.enrolledInactive(display, activation.exceptionOrNull()?.message ?: s.unknownError)
        }
    }

    /**
     * Confirms the pending Riot Mobile factor for an account using its TOTP seed. Needs a linked
     * session; after this Riot marks the factor ACTIVATED and starts pushing sign-in requests to
     * the device registered by Tobira.
     */
    suspend fun activateRiotMobile(accountId: String): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            val s = LanguageStore.current()
            val account = VaultStore.data.value.accounts.firstOrNull { it.id == accountId }
                ?: error(s.accountNotFound)
            val token = ensureAccessToken(accountId) ?: error(s.sessionNotLinked)
            val result = RiotApi.verifyRiotMobile(
                accessToken = token,
                seedBase32 = account.secret,
                device = "Tobira (${android.os.Build.MODEL})",
            )
            when {
                result.accepted -> {
                    setRiotMobileActive(accountId, true)
                    s.activated(account.label)
                }
                result.code == 409 -> {
                    setRiotMobileActive(accountId, true)
                    s.alreadyActive(account.label)
                }
                else -> {
                    setRiotMobileActive(accountId, false)
                    error(s.activationRejected(result.code))
                }
            }
        }
    }

    private fun setRiotMobileActive(accountId: String, active: Boolean) {
        VaultStore.update { v ->
            v.copy(accounts = v.accounts.map { if (it.id == accountId) it.copy(riotMobileActive = active) else it })
        }
    }

    /** Returns a usable access token, minting a fresh one from the stored SSO session when possible. */
    suspend fun ensureAccessToken(accountId: String): String? = withContext(Dispatchers.IO) {
        mintMutex.withLock {
            val session = VaultStore.data.value.sessions[accountId] ?: return@withLock null
            if (session.sso.isNotEmpty()) {
                val mint = runCatching { RiotApi.mintAccessToken(session.sso) }.getOrNull()
                if (mint != null) {
                    val exp = RiotApi.jwtExpiry(mint.token)
                    VaultStore.update { v ->
                        val cur = v.sessions[accountId] ?: return@update v
                        v.copy(
                            sessions = v.sessions + (accountId to cur.copy(
                                sso = mint.sso,
                                accessToken = mint.token,
                                tokenExpiresAt = exp,
                            ))
                        )
                    }
                    return@withLock mint.token
                }
            }
            val cached = session.accessToken
            if (RiotApi.isJwtValid(cached)) cached else null
        }
    }

    /**
     * Checks an account candidate without touching the vault: mints a fresh token from its
     * linked session when possible, then asks Riot whether its TOTP seed is accepted by the
     * Riot Mobile factor (2xx activates, 409 means already active). Network failures are
     * reported as unchecked so callers can fall back to offline heuristics.
     */
    suspend fun validateAccount(account: Account, session: RiotSession?): AccountValidation =
        withContext(Dispatchers.IO) {
            val minted = session?.sso?.takeIf { it.isNotEmpty() }
                ?.let { runCatching { RiotApi.mintAccessToken(it) }.getOrNull() }
            val token = minted?.token ?: session?.accessToken?.takeIf { RiotApi.isJwtValid(it) }
            val refreshed = when {
                session == null -> null
                minted != null -> session.copy(
                    sso = minted.sso,
                    accessToken = minted.token,
                    tokenExpiresAt = RiotApi.jwtExpiry(minted.token),
                )
                else -> session
            }
            if (token == null) {
                return@withContext AccountValidation(
                    checked = false,
                    valid = null,
                    session = refreshed,
                    active = null,
                )
            }
            val result = runCatching {
                RiotApi.verifyRiotMobile(token, account.secret, "Tobira (${android.os.Build.MODEL})")
            }.getOrNull()
            when {
                result == null -> AccountValidation(checked = false, valid = null, session = refreshed, active = null)
                result.accepted || result.code == 409 -> AccountValidation(
                    checked = true,
                    valid = true,
                    session = refreshed,
                    active = true,
                )
                result.code in 200..299 || result.code == 400 || result.code == 401 -> AccountValidation(
                    checked = true,
                    valid = false,
                    session = refreshed,
                    active = false,
                )
                else -> AccountValidation(checked = false, valid = null, session = refreshed, active = null)
            }
        }

    suspend fun qrInfo(accountId: String, suuid: String, cluster: String): Result<QrSessionInfo> =
        withContext(Dispatchers.IO) {
            runCatching {
                val s = LanguageStore.current()
                val token = ensureAccessToken(accountId) ?: error(s.sessionExpiredRelink)
                RiotApi.qrSessionInfo(token, suuid, cluster)
            }
        }

    suspend fun qrApprove(accountId: String, suuid: String, cluster: String): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val s = LanguageStore.current()
                val token = ensureAccessToken(accountId) ?: error(s.sessionExpiredRelink)
                if (!RiotApi.qrApprove(token, suuid, cluster, true)) {
                    error(s.qrNotConfirmed)
                }
            }
        }
}
