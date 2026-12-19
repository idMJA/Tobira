package moe.mja.tobira.core.backup

import android.accounts.Account
import android.content.Context
import android.content.Intent
import android.util.Log
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.auth.api.identity.RevokeAccessRequest
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.Scope
import com.google.android.gms.common.api.Status
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.tasks.await
import kotlinx.coroutines.withContext
import okhttp3.Request
import org.json.JSONObject

enum class DriveAuthFailure { NONE, CANCELLED, NOT_CONFIGURED, OTHER }

data class DriveAuthOutcome(
    val result: AuthorizationResult?,
    val failure: DriveAuthFailure = DriveAuthFailure.NONE,
)

/**
 * Google Identity authorization for the Drive appdata scope.
 *
 * The app must have an Android OAuth client (package name + signing SHA-1) registered in a
 * Google Cloud project with the Drive API enabled; no client id is stored in the APK.
 */
object DriveAuth {
    val DRIVE_APPDATA = Scope("https://www.googleapis.com/auth/drive.appdata")

    /**
     * Only the single non-sign-in scope is requested. Combining it with sign-in scopes makes
     * Google show the granular consent screen with an unticked Drive checkbox, which users
     * easily skip; a single non-sign-in scope gets a plain approve screen instead.
     */
    val SCOPES = listOf(DRIVE_APPDATA)

    fun hasDriveScope(result: AuthorizationResult?): Boolean {
        val granted = result?.grantedScopes ?: return false
        if (granted.isEmpty()) return true
        return granted.any { it == DRIVE_APPDATA.scopeUri }
    }

    fun request(): AuthorizationRequest =
        AuthorizationRequest.builder().setRequestedScopes(SCOPES).build()

    /** Returns a cached/granted token without showing UI, or null if consent is needed. */
    suspend fun silentToken(context: Context): String? {
        val result = runCatching {
            withContext(Dispatchers.Main) {
                Identity.getAuthorizationClient(context.applicationContext)
                    .authorize(request())
                    .await()
            }
        }.getOrNull() ?: return null
        if (result.hasResolution()) return null
        if (!hasDriveScope(result)) return null
        return result.accessToken?.takeIf { it.isNotBlank() }
    }

    suspend fun fetchEmail(token: String): String? = withContext(Dispatchers.IO) {
        runCatching {
            val request = Request.Builder()
                .url(DriveAppData.ABOUT_URL)
                .header("Authorization", "Bearer $token")
                .get()
                .build()
            DriveAppData.http.newCall(request).execute().use { resp ->
                if (!resp.isSuccessful) return@use null
                JSONObject(resp.body?.string().orEmpty())
                    .optJSONObject("user")
                    ?.optString("emailAddress")
                    ?.takeIf { it.isNotBlank() }
            }
        }.getOrNull()
    }

    /** Revokes Drive access so connecting again can pick a different Google account. */
    suspend fun revoke(context: Context, email: String?): Boolean = runCatching {
        val builder = RevokeAccessRequest.builder().setScopes(SCOPES)
        if (!email.isNullOrBlank()) builder.setAccount(Account(email, "com.google"))
        withContext(Dispatchers.Main) {
            Identity.getAuthorizationClient(context.applicationContext)
                .revokeAccess(builder.build())
                .await()
        }
        true
    }.getOrDefault(false)

    fun classify(statusCode: Int?, statusMessage: String?, statusLabel: String? = null): DriveAuthFailure {
        val message = listOfNotNull(statusMessage, statusLabel).joinToString(" ")
        return when {
            message.contains("UNREGISTERED_ON_API_CONSOLE", ignoreCase = true) -> DriveAuthFailure.NOT_CONFIGURED
            message.contains("DEVELOPER_ERROR", ignoreCase = true) -> DriveAuthFailure.NOT_CONFIGURED
            statusCode == 10 -> DriveAuthFailure.NOT_CONFIGURED
            statusCode == 16 -> DriveAuthFailure.CANCELLED
            else -> DriveAuthFailure.OTHER
        }
    }

    @Suppress("DEPRECATION")
    fun resultFromIntent(context: Context, data: Intent, resultOk: Boolean): DriveAuthOutcome {
        val status = statusFromExtra(data.extras?.get("status"))
        val failure = classify(status.first, status.second, status.third)
        if (!resultOk) {
            Log.w(
                "TobiraBackup",
                "Google authorization did not complete: code=${status.first} label=${status.third} message=${status.second}"
            )
            return DriveAuthOutcome(
                null,
                if (failure == DriveAuthFailure.NONE) DriveAuthFailure.CANCELLED else failure
            )
        }
        try {
            val result: AuthorizationResult? = Identity.getAuthorizationClient(context.applicationContext)
                .getAuthorizationResultFromIntent(data)
            if (result == null || result.accessToken.isNullOrBlank()) {
                Log.w(
                    "TobiraBackup",
                    "Google authorization returned no token: code=${status.first} label=${status.third}"
                )
                return DriveAuthOutcome(
                    result,
                    if (failure == DriveAuthFailure.NONE) DriveAuthFailure.OTHER else failure
                )
            }
            if (!hasDriveScope(result)) {
                Log.w("TobiraBackup", "Google authorization did not grant drive.appdata")
                return DriveAuthOutcome(null, DriveAuthFailure.OTHER)
            }
            return DriveAuthOutcome(result)
        } catch (e: ApiException) {
            val message = e.status.statusMessage ?: status.second
            Log.w("TobiraBackup", "Google authorization failed: code=${e.statusCode} message=$message", e)
            val classified = classify(e.statusCode, message, status.third)
            return DriveAuthOutcome(null, if (classified == DriveAuthFailure.NONE) DriveAuthFailure.OTHER else classified)
        } catch (e: Exception) {
            Log.w("TobiraBackup", "Google authorization result unreadable", e)
            return DriveAuthOutcome(null, if (failure == DriveAuthFailure.NONE) DriveAuthFailure.OTHER else failure)
        }
    }

    @Suppress("DEPRECATION")
    private fun statusFromExtra(raw: Any?): Triple<Int?, String?, String?> {
        if (raw is Status) return Triple(raw.statusCode, raw.statusMessage, null)
        val text = when (raw) {
            is ByteArray -> String(raw, Charsets.UTF_16LE)
            null -> return Triple(null, null, null)
            else -> raw.toString()
        }
        val label = Regex("status=([A-Z_]+)").find(text)?.groupValues?.get(1)
        return Triple(null, null, label)
    }
}
