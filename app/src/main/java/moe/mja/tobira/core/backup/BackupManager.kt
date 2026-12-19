package moe.mja.tobira.core.backup

import android.app.Application
import android.content.Context
import android.net.Uri
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import androidx.core.content.edit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import moe.mja.tobira.core.riot.AccountValidation
import moe.mja.tobira.core.riot.RiotController
import moe.mja.tobira.core.vault.Account
import moe.mja.tobira.core.vault.RiotSession
import moe.mja.tobira.core.vault.VaultData
import moe.mja.tobira.core.vault.VaultStore
import moe.mja.tobira.i18n.AppLang
import moe.mja.tobira.i18n.LanguageStore
import moe.mja.tobira.push.PushManager
import moe.mja.tobira.ui.theme.ThemeStore
import java.io.ByteArrayOutputStream
import java.io.FileNotFoundException
import java.io.IOException
import java.security.KeyStore
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

enum class BackupKeyState { NONE, SAVED, LOCKED }

enum class BackupErrorKind {
    AUTH,
    NETWORK,
    PASSWORD_MISMATCH,
    CORRUPT,
    NO_KEY,
    NO_BACKUP,
    IO,
    UNKNOWN,
}

data class BackupState(
    val driveConnected: Boolean = false,
    val driveEmail: String? = null,
    val keyState: BackupKeyState = BackupKeyState.NONE,
    val syncing: Boolean = false,
    val lastSyncAt: Long = 0L,
    val lastError: BackupErrorKind? = null,
    val canReplaceCloud: Boolean = false,
    val localBackupAt: Long = 0L,
)

data class SyncResult(
    val error: BackupErrorKind? = null,
    val pulled: Boolean = false,
)

data class RestoreCandidate(
    val content: BackupContent,
    val createdAt: Long,
    val rawKey: ByteArray,
    val salt: ByteArray,
    val iterations: Int,
)

private class BackupFailure(val kind: BackupErrorKind) : Exception(kind.name)

/**
 * Encrypted backup orchestration: Google Drive appdata sync, local SAF file backup/restore,
 * and the backup password key cached in the Android Keystore.
 */
object BackupManager {
    private const val TAG = "TobiraBackup"
    private const val PREFS = "tobira_backup"
    private const val KEYSTORE = "AndroidKeyStore"
    private const val WRAP_ALIAS = "tobira.backup.key.v1"
    private const val WRAP_PREFIX = "k1:"
    private const val MAX_LOCAL_FILE_BYTES = 1024 * 1024

    private const val K_DRIVE_CONNECTED = "drive_connected"
    private const val K_DRIVE_EMAIL = "drive_email"
    private const val K_SALT = "salt"
    private const val K_ITERATIONS = "iterations"
    private const val K_KEY_CHECK = "key_check"
    private const val K_WRAPPED_KEY = "wrapped_key"
    private const val K_LAST_HASH = "last_hash"
    private const val K_LAST_REMOTE_ID = "last_remote_id"
    private const val K_LAST_REMOTE_MOD = "last_remote_mod"
    private const val K_LAST_SYNC_AT = "last_sync_at"
    private const val K_LOCAL_BACKUP_AT = "local_backup_at"
    private const val K_NEEDS_UPLOAD = "needs_upload"

    private lateinit var app: Application
    private lateinit var prefs: android.content.SharedPreferences
    private val syncMutex = Mutex()

    private val _state = MutableStateFlow(BackupState())
    val state: StateFlow<BackupState> = _state.asStateFlow()

    @Volatile
    private var initialized = false

    @Synchronized
    fun init(context: Context) {
        if (initialized) return
        app = context.applicationContext as Application
        prefs = app.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val hasSalt = !prefs.getString(K_SALT, null).isNullOrEmpty()
        val wrapped = prefs.getString(K_WRAPPED_KEY, null)
        val keyState = when {
            !hasSalt -> BackupKeyState.NONE
            !wrapped.isNullOrEmpty() && savedKey() != null -> BackupKeyState.SAVED
            else -> BackupKeyState.LOCKED
        }
        _state.value = BackupState(
            driveConnected = prefs.getBoolean(K_DRIVE_CONNECTED, false),
            driveEmail = prefs.getString(K_DRIVE_EMAIL, null),
            keyState = keyState,
            lastSyncAt = prefs.getLong(K_LAST_SYNC_AT, 0L),
            localBackupAt = prefs.getLong(K_LOCAL_BACKUP_AT, 0L),
        )
    }

    private fun currentContent(): BackupContent = BackupContent(
        vault = BackupPayload.snapshot(VaultStore.data.value),
        prefs = BackupPrefs(
            lang = LanguageStore.lang.value.code,
            oledBlack = ThemeStore.oled.value,
        ),
    )

    private fun seal(content: BackupContent, key: SavedKey): String {
        val payload = BackupPayload.encode(content, System.currentTimeMillis())
        return BackupCrypto.sealWithKey(
            payload.toByteArray(Charsets.UTF_8),
            key.raw,
            key.salt,
            key.iterations,
        )
    }


    data class SavedKey(val raw: ByteArray, val salt: ByteArray, val iterations: Int, val key: javax.crypto.spec.SecretKeySpec)

    private data class OpenedKey(val raw: ByteArray, val salt: ByteArray, val iterations: Int)

    private fun savedKey(): SavedKey? {
        if (!::prefs.isInitialized) return null
        val wrapped = prefs.getString(K_WRAPPED_KEY, null) ?: return null
        val saltB64 = prefs.getString(K_SALT, null) ?: return null
        val raw = unwrapKey(wrapped) ?: return null
        if (raw.size != BackupCrypto.KEY_BYTES) return null
        val salt = runCatching { Base64.getDecoder().decode(saltB64) }.getOrNull() ?: return null
        val iterations = prefs.getInt(K_ITERATIONS, BackupCrypto.DEFAULT_ITERATIONS)
        return SavedKey(raw, salt, iterations, BackupCrypto.keySpec(raw))
    }

    private fun wrapSecret(): SecretKey {
        val ks = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (ks.getEntry(WRAP_ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        gen.init(
            KeyGenParameterSpec.Builder(
                WRAP_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return gen.generateKey()
    }

    private fun wrapKey(raw: ByteArray): String? = runCatching {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, wrapSecret())
        val iv = cipher.iv
        val ct = cipher.doFinal(raw)
        WRAP_PREFIX + Base64.getEncoder().encodeToString(iv + ct)
    }.onFailure { Log.e(TAG, "failed to wrap backup key", it) }.getOrNull()

    private fun unwrapKey(payload: String): ByteArray? = runCatching {
        if (!payload.startsWith(WRAP_PREFIX)) return null
        val raw = Base64.getDecoder().decode(payload.removePrefix(WRAP_PREFIX))
        if (raw.size <= 12) return null
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, wrapSecret(), GCMParameterSpec(128, raw, 0, 12))
        cipher.doFinal(raw, 12, raw.size - 12)
    }.getOrNull()

    private fun saveKeyMaterial(rawKey: ByteArray, salt: ByteArray, iterations: Int) {
        val wrapped = wrapKey(rawKey) ?: throw BackupFailure(BackupErrorKind.UNKNOWN)
        val check = BackupCrypto.makeKeyCheck(rawKey, salt, iterations)
        prefs.edit {
            putString(K_SALT, Base64.getEncoder().encodeToString(salt))
            putInt(K_ITERATIONS, iterations)
            putString(K_KEY_CHECK, check)
            putString(K_WRAPPED_KEY, wrapped)
        }
        _state.update { it.copy(keyState = BackupKeyState.SAVED) }
    }

    /** Creates a brand new backup password and salt. Existing backups with another password cannot be read. */
    suspend fun createPassword(password: String, replaceCloud: Boolean): Result<Unit> =
        withContext(Dispatchers.Default) {
            runCatching {
                require(password.length >= BackupCrypto.PASSWORD_MIN_LENGTH)
                val salt = BackupCrypto.randomBytes(BackupCrypto.SALT_BYTES)
                val rawKey = BackupCrypto.deriveKey(password, salt, BackupCrypto.DEFAULT_ITERATIONS)
                saveKeyMaterial(rawKey, salt, BackupCrypto.DEFAULT_ITERATIONS)
                prefs.edit {
                    if (replaceCloud) {
                        putBoolean(K_NEEDS_UPLOAD, true)
                        remove(K_LAST_REMOTE_MOD)
                    }
                }
                _state.update { it.copy(lastError = null, canReplaceCloud = false) }
            }
        }

    suspend fun changePassword(current: String, next: String): Boolean =
        withContext(Dispatchers.Default) {
            val check = prefs.getString(K_KEY_CHECK, null) ?: return@withContext false
            if (BackupCrypto.verifyKeyCheck(current, check) == null) return@withContext false
            val salt = BackupCrypto.randomBytes(BackupCrypto.SALT_BYTES)
            val rawKey = BackupCrypto.deriveKey(next, salt, BackupCrypto.DEFAULT_ITERATIONS)
            saveKeyMaterial(rawKey, salt, BackupCrypto.DEFAULT_ITERATIONS)
            prefs.edit {
                putBoolean(K_NEEDS_UPLOAD, true)
                remove(K_LAST_REMOTE_MOD)
            }
            _state.update { it.copy(lastError = null, canReplaceCloud = false) }
            true
        }

    suspend fun unlockWithPassword(password: String): Boolean = withContext(Dispatchers.Default) {
        val check = prefs.getString(K_KEY_CHECK, null) ?: return@withContext false
        val opened = BackupCrypto.verifyKeyCheck(password, check) ?: return@withContext false
        val wrapped = wrapKey(opened.rawKey) ?: return@withContext false
        prefs.edit {
            putString(K_SALT, Base64.getEncoder().encodeToString(opened.salt))
            putInt(K_ITERATIONS, opened.iterations)
            putString(K_WRAPPED_KEY, wrapped)
        }
        _state.update { it.copy(keyState = BackupKeyState.SAVED, lastError = null, canReplaceCloud = false) }
        true
    }

    fun forgetSavedKey() {
        prefs.edit { remove(K_WRAPPED_KEY) }
        runCatching {
            KeyStore.getInstance(KEYSTORE).apply { load(null) }.deleteEntry(WRAP_ALIAS)
        }
        val keyState = if (prefs.getString(K_SALT, null).isNullOrEmpty()) {
            BackupKeyState.NONE
        } else {
            BackupKeyState.LOCKED
        }
        _state.update { it.copy(keyState = keyState, lastError = null, canReplaceCloud = false) }
    }


    fun connectDrive(email: String?) {
        val wasConnected = prefs.getBoolean(K_DRIVE_CONNECTED, false)
        prefs.edit {
            putBoolean(K_DRIVE_CONNECTED, true)
            if (!email.isNullOrBlank()) putString(K_DRIVE_EMAIL, email)
            if (!wasConnected) {
                remove(K_LAST_HASH).remove(K_LAST_REMOTE_ID).remove(K_LAST_REMOTE_MOD).remove(K_NEEDS_UPLOAD)
            }
        }
        _state.update {
            it.copy(
                driveConnected = true,
                driveEmail = email?.takeIf { s -> s.isNotBlank() } ?: it.driveEmail,
                lastError = null,
                canReplaceCloud = false,
            )
        }
    }

    fun disconnectDrive() {
        prefs.edit {
            putBoolean(K_DRIVE_CONNECTED, false)
            remove(K_DRIVE_EMAIL)
            remove(K_LAST_HASH)
            remove(K_LAST_REMOTE_ID)
            remove(K_LAST_REMOTE_MOD)
            remove(K_NEEDS_UPLOAD)
            putLong(K_LAST_SYNC_AT, 0L)
        }
        _state.update {
            it.copy(
                driveConnected = false,
                driveEmail = null,
                lastSyncAt = 0L,
                lastError = null,
                canReplaceCloud = false,
            )
        }
    }

    /** Called after the user confirms overwriting a cloud backup that uses another password. */
    fun requestReplaceCloud() {
        prefs.edit {
            putBoolean(K_NEEDS_UPLOAD, true)
            remove(K_LAST_REMOTE_MOD)
        }
        _state.update { it.copy(lastError = null, canReplaceCloud = false) }
    }

    fun errorKind(e: Throwable): BackupErrorKind = when (e) {
        is BackupFailure -> e.kind
        is DriveException.Unauthorized -> BackupErrorKind.AUTH
        is DriveException.Network -> BackupErrorKind.NETWORK
        is DriveException.NotFound -> BackupErrorKind.NO_BACKUP
        is DriveException -> BackupErrorKind.UNKNOWN
        is IOException -> BackupErrorKind.NETWORK
        is SecurityException -> BackupErrorKind.IO
        else -> BackupErrorKind.UNKNOWN
    }


    /** Silent foreground sync used when Tobira opens or the vault changes. Never shows UI. */
    suspend fun autoSync(context: Context) {
        init(context)
        val st = _state.value
        if (!st.driveConnected || st.keyState != BackupKeyState.SAVED) return
        val token = DriveAuth.silentToken(context) ?: return
        syncNow(context, token)
    }

    suspend fun syncNow(context: Context, token: String): SyncResult {
        init(context)
        return syncMutex.withLock {
            _state.update { it.copy(syncing = true) }
            var result = SyncResult()
            try {
                result = withContext(Dispatchers.IO) { performSync(context, token) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                val kind = errorKind(e)
                Log.w(TAG, "sync failed: $kind", e)
                result = SyncResult(error = kind)
                _state.update {
                    it.copy(
                        lastError = kind,
                        canReplaceCloud = kind == BackupErrorKind.PASSWORD_MISMATCH &&
                            it.keyState == BackupKeyState.SAVED,
                    )
                }
            } finally {
                _state.update { it.copy(syncing = false) }
            }
            result
        }
    }

    private fun performSync(context: Context, token: String): SyncResult {
        val key = savedKey() ?: throw BackupFailure(BackupErrorKind.NO_KEY)
        val local = currentContent()
        val localHash = BackupPayload.contentHash(local)
        val lastHash = prefs.getString(K_LAST_HASH, "").orEmpty()
        val needsUpload = prefs.getBoolean(K_NEEDS_UPLOAD, false)
        val lastMod = prefs.getString(K_LAST_REMOTE_MOD, "").orEmpty()
        val drive = DriveAppData(token)
        val remote = drive.findBackup()

        if (!needsUpload && remote != null && lastMod.isNotEmpty() &&
            remote.modifiedTime == lastMod && localHash == lastHash
        ) {
            recordSynced(localHash, remote, clearNeedsUpload = false)
            return SyncResult()
        }

        // Only local data changed and the remote file was not touched since the last sync.
        if (!needsUpload && remote != null && lastMod.isNotEmpty() &&
            remote.modifiedTime == lastMod && lastHash.isNotEmpty() && localHash != lastHash
        ) {
            val uploaded = drive.upload(remote.id, seal(local, key))
            recordSynced(localHash, uploaded, clearNeedsUpload = false)
            return SyncResult()
        }

        // Password changed or the user chose to replace the cloud backup.
        if (needsUpload) {
            val uploaded = drive.upload(remote?.id, seal(local, key))
            recordSynced(localHash, uploaded, clearNeedsUpload = true)
            return SyncResult()
        }

        if (remote == null) {
            val uploaded = drive.upload(null, seal(local, key))
            recordSynced(localHash, uploaded, clearNeedsUpload = false)
            return SyncResult()
        }

        val remoteText = drive.download(remote.id).text
        val remotePlain = BackupCrypto.openWithSavedKey(remoteText, key.raw, key.salt)
            ?: throw BackupFailure(BackupErrorKind.PASSWORD_MISMATCH)
        val decoded = BackupPayload.decode(String(remotePlain, Charsets.UTF_8))
            ?: throw BackupFailure(BackupErrorKind.CORRUPT)
        val remoteContent = decoded.content
        val remoteHash = BackupPayload.contentHash(remoteContent)

        return when {
            remoteHash == localHash -> {
                recordSynced(localHash, remote, clearNeedsUpload = false)
                SyncResult()
            }
            lastHash.isNotEmpty() && remoteHash == lastHash -> {
                val uploaded = drive.upload(remote.id, seal(local, key))
                recordSynced(localHash, uploaded, clearNeedsUpload = false)
                SyncResult()
            }
            lastHash.isNotEmpty() && localHash == lastHash -> {
                applyContent(context, remoteContent)
                val appliedHash = BackupPayload.contentHash(currentContent())
                recordSynced(appliedHash, remote, clearNeedsUpload = false)
                SyncResult(pulled = true)
            }
            else -> {
                if (local.vault.accounts.isEmpty() && remoteContent.vault.accounts.isNotEmpty()) {
                    applyContent(context, remoteContent)
                    val appliedHash = BackupPayload.contentHash(currentContent())
                    recordSynced(appliedHash, remote, clearNeedsUpload = false)
                    SyncResult(pulled = true)
                } else {
                    val merged = BackupPayload.merge(local, remoteContent)
                    applyContent(context, merged)
                    val mergedHash = BackupPayload.contentHash(currentContent())
                    val uploaded = drive.upload(remote.id, seal(merged, key))
                    recordSynced(mergedHash, uploaded, clearNeedsUpload = false)
                    SyncResult(pulled = true)
                }
            }
        }
    }

    private fun recordSynced(hash: String, file: DriveFile, clearNeedsUpload: Boolean) {
        val now = System.currentTimeMillis()
        prefs.edit {
            putString(K_LAST_HASH, hash)
            putString(K_LAST_REMOTE_ID, file.id)
            putString(K_LAST_REMOTE_MOD, file.modifiedTime ?: "")
            putLong(K_LAST_SYNC_AT, now)
            if (clearNeedsUpload) putBoolean(K_NEEDS_UPLOAD, false)
        }
        _state.update { it.copy(lastSyncAt = now, lastError = null, canReplaceCloud = false) }
    }

    private fun applyContent(context: Context, content: BackupContent) {
        VaultStore.update { cur ->
            cur.copy(
                accounts = content.vault.accounts,
                sessions = content.vault.sessions,
                pushEnabled = content.vault.pushEnabled,
            )
        }
        content.prefs.lang?.let { name ->
            AppLang.fromStored(name)?.let { LanguageStore.set(context, it) }
        }
        content.prefs.oledBlack?.let { ThemeStore.set(context, it) }
        PushManager.sync(context)
    }


    suspend fun fetchDriveBackup(token: String): Result<DriveDownload> = withContext(Dispatchers.IO) {
        runCatching {
            val drive = DriveAppData(token)
            val file = drive.findBackup() ?: throw BackupFailure(BackupErrorKind.NO_BACKUP)
            val downloaded = drive.download(file.id)
            DriveDownload(file, downloaded.text)
        }
    }

    suspend fun unlockRestore(text: String, password: String): RestoreCandidate? =
        withContext(Dispatchers.Default) {
            val opened = BackupCrypto.openWithPassword(text, password) ?: return@withContext null
            val decoded = BackupPayload.decode(String(opened.plain, Charsets.UTF_8))
                ?: return@withContext null
            RestoreCandidate(decoded.content, decoded.createdAt, opened.rawKey, opened.salt, opened.iterations)
        }

    fun restoreSummary(candidate: RestoreCandidate): RestoreSummary =
        BackupPayload.summarize(currentContent(), candidate.content, candidate.createdAt)

    private data class RestoreAccountCandidate(
        val account: Account,
        val session: RiotSession?,
        val local: Boolean,
    )

    private data class ScoredCandidate(
        val candidate: RestoreAccountCandidate,
        val validation: AccountValidation?,
    )

    /**
     * Builds the restored vault content. MERGE keeps local accounts and adds backup accounts;
     * REPLACE takes the backup only. Both collapse duplicate entries for the same Riot account:
     * when the duplicates differ, each seed is checked against Riot Mobile (via its linked
     * session) and the valid one is kept; offline or inconclusive checks fall back to the entry
     * with a linked session, then active flag, then the local one.
     */
    private suspend fun resolveRestoreContent(
        local: BackupContent,
        backup: BackupContent,
        mode: RestoreMode,
    ): BackupContent {
        val localAccounts = if (mode == RestoreMode.MERGE) local.vault.accounts else emptyList()
        val localSessions = if (mode == RestoreMode.MERGE) local.vault.sessions else emptyMap()
        val candidates = localAccounts.map { RestoreAccountCandidate(it, localSessions[it.id], true) } +
            backup.vault.accounts.map { RestoreAccountCandidate(it, backup.vault.sessions[it.id], false) }
        val groups = ArrayList<MutableList<RestoreAccountCandidate>>()
        for (candidate in candidates) {
            val group = groups.firstOrNull { g ->
                g.any { BackupPayload.sameAccount(it.account, candidate.account) }
            }
            if (group != null) group.add(candidate) else groups.add(mutableListOf(candidate))
        }
        val accounts = ArrayList<Account>()
        val sessions = LinkedHashMap<String, RiotSession>()
        for (group in groups) {
            val variants = group.distinctBy { it.account.secret to it.session?.sso }
            if (variants.size == 1) {
                val chosen = group.first()
                val account = mergeDuplicateMetadata(chosen.account, group.map { it.account })
                accounts.add(account)
                chosen.session?.let { sessions[account.id] = it.copy(accountId = account.id) }
                continue
            }
            val scored = group.map { candidate ->
                val validation = if (candidate.session != null) {
                    runCatching { RiotController.validateAccount(candidate.account, candidate.session) }.getOrNull()
                } else {
                    null
                }
                ScoredCandidate(candidate, validation)
            }
            val chosen = scored.maxWithOrNull(
                compareBy<ScoredCandidate>(
                    { s ->
                        when {
                            s.validation?.checked == true && s.validation.valid == true -> 3
                            s.validation?.checked == true && s.validation.valid == false -> 0
                            else -> 2
                        }
                    },
                    { s ->
                        if (s.validation?.checked != true &&
                            !s.candidate.session?.sso.isNullOrEmpty()
                        ) 1 else 0
                    },
                    { s -> if (s.candidate.local) 1 else 0 },
                    { s -> if (s.candidate.account.riotMobileActive) 1 else 0 },
                )
            ) ?: continue
            val validation = chosen.validation
            val account = mergeDuplicateMetadata(chosen.candidate.account, group.map { it.account }).let {
                when {
                    validation?.active != null -> it.copy(riotMobileActive = validation.active)
                    else -> it
                }
            }
            accounts.add(account)
            val session = validation?.session ?: chosen.candidate.session
                ?: group.firstNotNullOfOrNull { it.session }
            if (session != null) sessions[account.id] = session.copy(accountId = account.id)
        }
        val prefs = if (mode == RestoreMode.MERGE) local.prefs else backup.prefs
        val pushEnabled = if (mode == RestoreMode.MERGE) local.vault.pushEnabled else backup.vault.pushEnabled
        return BackupContent(
            vault = VaultData(
                accounts = accounts,
                sessions = sessions,
                fcm = null,
                persistentIds = emptyList(),
                pushEnabled = pushEnabled,
            ),
            prefs = prefs,
        )
    }

    private fun mergeDuplicateMetadata(primary: Account, group: List<Account>): Account =
        primary.copy(
            puuid = primary.puuid ?: group.firstNotNullOfOrNull { it.puuid },
            riotId = primary.riotId ?: group.firstNotNullOfOrNull { it.riotId },
            riotMobileActive = group.any { it.riotMobileActive } || primary.riotMobileActive,
        )

    suspend fun applyDriveRestore(
        context: Context,
        candidate: RestoreCandidate,
        file: DriveFile,
        email: String?,
        mode: RestoreMode = RestoreMode.REPLACE,
    ): Boolean = withContext(Dispatchers.IO) {
        runCatching {
            val content = resolveRestoreContent(currentContent(), candidate.content, mode)
            saveKeyMaterial(candidate.rawKey, candidate.salt, candidate.iterations)
            applyContent(context, content)
            val now = System.currentTimeMillis()
            val hash = BackupPayload.contentHash(currentContent())
            prefs.edit {
                putBoolean(K_DRIVE_CONNECTED, true)
                putBoolean(K_NEEDS_UPLOAD, false)
                putString(K_LAST_HASH, hash)
                putString(K_LAST_REMOTE_ID, file.id)
                putString(K_LAST_REMOTE_MOD, file.modifiedTime ?: "")
                putLong(K_LAST_SYNC_AT, now)
                if (!email.isNullOrBlank()) putString(K_DRIVE_EMAIL, email)
            }
            _state.update {
                it.copy(
                    driveConnected = true,
                    driveEmail = email?.takeIf { s -> s.isNotBlank() } ?: it.driveEmail,
                    lastSyncAt = now,
                    lastError = null,
                    canReplaceCloud = false,
                )
            }
            true
        }.onFailure { Log.w(TAG, "drive restore failed", it) }.getOrDefault(false)
    }

    suspend fun applyLocalRestore(
        context: Context,
        candidate: RestoreCandidate,
        mode: RestoreMode = RestoreMode.REPLACE,
    ): Boolean =
        withContext(Dispatchers.IO) {
            runCatching {
                val content = resolveRestoreContent(currentContent(), candidate.content, mode)
                saveKeyMaterial(candidate.rawKey, candidate.salt, candidate.iterations)
                applyContent(context, content)
                val connected = prefs.getBoolean(K_DRIVE_CONNECTED, false)
                prefs.edit {
                    remove(K_LAST_REMOTE_MOD)
                    if (connected) putBoolean(K_NEEDS_UPLOAD, true)
                }
                _state.update { it.copy(lastError = null, canReplaceCloud = false) }
                true
            }.onFailure { Log.w(TAG, "local restore failed", it) }.getOrDefault(false)
        }


    suspend fun writeLocalBackup(context: Context, uri: Uri): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            init(context)
            val key = savedKey() ?: throw BackupFailure(BackupErrorKind.NO_KEY)
            val text = seal(currentContent(), key)
            val out = context.contentResolver.openOutputStream(uri, "wt")
                ?: throw FileNotFoundException("Cannot open output stream")
            out.use { it.write(text.toByteArray(Charsets.UTF_8)) }
            val now = System.currentTimeMillis()
            prefs.edit { putLong(K_LOCAL_BACKUP_AT, now) }
            _state.update { it.copy(localBackupAt = now) }
        }
    }

    suspend fun readLocalBackup(context: Context, uri: Uri): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            val input = context.contentResolver.openInputStream(uri)
                ?: throw FileNotFoundException("Cannot open input stream")
            input.use { stream ->
                val out = ByteArrayOutputStream()
                val buffer = ByteArray(8192)
                while (true) {
                    val count = stream.read(buffer)
                    if (count < 0) break
                    out.write(buffer, 0, count)
                    if (out.size() > MAX_LOCAL_FILE_BYTES) throw IOException("Backup file too large")
                }
                String(out.toByteArray(), Charsets.UTF_8)
            }
        }
    }
}
