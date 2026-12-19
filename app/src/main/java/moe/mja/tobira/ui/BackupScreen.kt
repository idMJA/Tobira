package moe.mja.tobira.ui

import android.app.Activity
import android.content.Context
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.ApiException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.tasks.await
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import moe.mja.tobira.core.backup.BackupCrypto
import moe.mja.tobira.core.backup.BackupErrorKind
import moe.mja.tobira.core.backup.BackupKeyState
import moe.mja.tobira.core.backup.BackupManager
import moe.mja.tobira.core.backup.DriveAppData
import moe.mja.tobira.core.backup.DriveAuth
import moe.mja.tobira.core.backup.DriveAuthFailure
import moe.mja.tobira.core.backup.DriveAuthOutcome
import moe.mja.tobira.core.backup.DriveFile
import moe.mja.tobira.core.backup.RestoreCandidate
import moe.mja.tobira.core.backup.RestoreMode
import moe.mja.tobira.core.backup.RestoreSummary
import moe.mja.tobira.core.backup.SyncResult
import moe.mja.tobira.i18n.LocalStrings
import moe.mja.tobira.ui.theme.LocalTobiraColors
import java.text.DateFormat
import java.util.Date

/** Interactive Google authorization helper; launches the consent PendingIntent via a Compose launcher. */
class DriveAuthorizer internal constructor(
    private val context: Context,
    private val launch: (IntentSenderRequest) -> Unit,
    private val setPending: (CompletableDeferred<DriveAuthOutcome>?) -> Unit,
) {
    suspend fun authorize(interactive: Boolean = true): DriveAuthOutcome {
        val result = try {
            withContext(Dispatchers.Main) {
                Identity.getAuthorizationClient(context.applicationContext)
                    .authorize(DriveAuth.request())
                    .await()
            }
        } catch (e: ApiException) {
            val message = e.status.statusMessage
            Log.w("TobiraBackup", "Google authorization request failed: status=${e.statusCode} message=$message", e)
            return DriveAuthOutcome(null, DriveAuth.classify(e.statusCode, message))
        } catch (e: Exception) {
            Log.w("TobiraBackup", "Google authorization request failed", e)
            return DriveAuthOutcome(null, DriveAuthFailure.OTHER)
        }
        if (!result.hasResolution()) {
            val failure = if (result.accessToken.isNullOrBlank() || !DriveAuth.hasDriveScope(result)) {
                DriveAuthFailure.OTHER
            } else {
                DriveAuthFailure.NONE
            }
            return DriveAuthOutcome(result, failure)
        }
        if (!interactive) return DriveAuthOutcome(null, DriveAuthFailure.CANCELLED)
        val pendingIntent = result.pendingIntent
            ?: return DriveAuthOutcome(null, DriveAuthFailure.OTHER)
        val deferred = CompletableDeferred<DriveAuthOutcome>()
        setPending(deferred)
        launch(IntentSenderRequest.Builder(pendingIntent.intentSender).build())
        return try {
            withTimeoutOrNull(180_000) { deferred.await() }
                ?: DriveAuthOutcome(null, DriveAuthFailure.CANCELLED)
        } finally {
            setPending(null)
        }
    }
}

@Composable
fun rememberDriveAuthorizer(): DriveAuthorizer {
    val context = LocalContext.current
    var pending by remember { mutableStateOf<CompletableDeferred<DriveAuthOutcome>?>(null) }
    val launcher = rememberLauncherForActivityResult(
        ActivityResultContracts.StartIntentSenderForResult()
    ) { result ->
        val deferred = pending
        pending = null
        if (deferred == null || deferred.isCompleted) return@rememberLauncherForActivityResult
        val data = result.data
        if (data == null) {
            deferred.complete(DriveAuthOutcome(null, DriveAuthFailure.CANCELLED))
        } else {
            deferred.complete(DriveAuth.resultFromIntent(context, data, result.resultCode == Activity.RESULT_OK))
        }
    }
    return remember(context, launcher) {
        DriveAuthorizer(
            context = context,
            launch = { launcher.launch(it) },
            setPending = { pending = it },
        )
    }
}

private enum class RestoreSource { DRIVE, LOCAL }

private data class PendingRestore(
    val source: RestoreSource,
    val text: String,
    val file: DriveFile? = null,
    val email: String? = null,
)

private data class RestorePlan(
    val candidate: RestoreCandidate,
    val source: RestoreSource,
    val file: DriveFile?,
    val email: String?,
)

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun BackupScreen(onBack: () -> Unit) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val state by BackupManager.state.collectAsStateWithLifecycle()
    val authorizer = rememberDriveAuthorizer()
    val snackbar = remember { SnackbarHostState() }
    val snackbarJob = remember { arrayOfNulls<Job>(1) }
    var working by remember { mutableStateOf(false) }

    var showCreatePassword by remember { mutableStateOf(false) }
    var showChangePassword by remember { mutableStateOf(false) }
    var showUnlockPassword by remember { mutableStateOf(false) }
    var confirmForget by remember { mutableStateOf(false) }
    var confirmDisconnect by remember { mutableStateOf(false) }
    var confirmReplaceCloud by remember { mutableStateOf(false) }
    var pendingRestore by remember { mutableStateOf<PendingRestore?>(null) }
    var restorePlan by remember { mutableStateOf<RestorePlan?>(null) }

    val busy = working || state.syncing

    fun showMessage(message: String) {
        snackbarJob[0]?.cancel()
        snackbarJob[0] = scope.launch { snackbar.showSnackbar(message) }
    }

    fun syncErrorMessage(kind: BackupErrorKind?): String? = when (kind) {
        null -> null
        BackupErrorKind.AUTH -> s.backupSyncAuthFailed
        BackupErrorKind.NETWORK -> s.backupSyncNetworkFailed
        BackupErrorKind.PASSWORD_MISMATCH -> s.backupSyncPasswordMismatch
        BackupErrorKind.CORRUPT -> s.backupSyncCorrupt
        BackupErrorKind.NO_KEY -> s.backupSyncNoKey
        BackupErrorKind.NO_BACKUP -> s.backupNoBackup
        BackupErrorKind.IO, BackupErrorKind.UNKNOWN -> s.backupSyncGenericFailed
    }

    fun syncOutcomeMessage(result: SyncResult): String = when {
        result.error != null -> syncErrorMessage(result.error) ?: s.backupSyncGenericFailed
        result.pulled -> s.backupSyncPulled
        else -> s.backupSyncSynced
    }

    suspend fun authorizeToken(): String? {
        val outcome = authorizer.authorize(interactive = true)
        val token = outcome.result?.accessToken?.takeIf { it.isNotBlank() }
        if (token == null) {
            showMessage(
                if (outcome.failure == DriveAuthFailure.NOT_CONFIGURED) s.backupAuthNotConfigured
                else s.backupSyncAuthFailed
            )
        }
        return token
    }

    fun launchDriveSync() {
        if (!BackupManager.state.value.driveConnected) return
        scope.launch {
            working = true
            val token = authorizeToken()
            if (token == null) {
                working = false
                return@launch
            }
            val result = BackupManager.syncNow(context, token)
            working = false
            showMessage(syncOutcomeMessage(result))
        }
    }

    fun connectDrive() {
        if (busy) return
        scope.launch {
            working = true
            val token = authorizeToken()
            if (token == null) {
                working = false
                return@launch
            }
            val email = runCatching { DriveAuth.fetchEmail(token) }.getOrNull()
            BackupManager.connectDrive(email)
            if (BackupManager.state.value.keyState == BackupKeyState.SAVED) {
                val result = BackupManager.syncNow(context, token)
                working = false
                showMessage(syncOutcomeMessage(result))
            } else {
                working = false
                showMessage(s.backupDriveConnectedToast)
            }
        }
    }

    fun startDriveRestore() {
        if (busy) return
        scope.launch {
            working = true
            val token = authorizeToken()
            if (token == null) {
                working = false
                return@launch
            }
            val email = runCatching { DriveAuth.fetchEmail(token) }.getOrNull()
            val result = BackupManager.fetchDriveBackup(token)
            working = false
            val download = result.getOrNull()
            if (download == null) {
                val kind = result.exceptionOrNull()?.let { BackupManager.errorKind(it) }
                showMessage(syncErrorMessage(kind) ?: s.backupSyncGenericFailed)
            } else {
                pendingRestore = PendingRestore(RestoreSource.DRIVE, download.text, download.file, email)
            }
        }
    }

    val createDocLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("application/octet-stream")
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            working = true
            val result = BackupManager.writeLocalBackup(context, uri)
            working = false
            showMessage(if (result.isSuccess) s.backupLocalSaved else s.backupLocalSaveFailed)
        }
    }

    val openDocLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            working = true
            val result = BackupManager.readLocalBackup(context, uri)
            working = false
            val text = result.getOrNull()
            if (text == null) {
                showMessage(s.backupLocalReadFailed)
            } else {
                pendingRestore = PendingRestore(RestoreSource.LOCAL, text)
            }
        }
    }

    Box(modifier = Modifier.fillMaxSize()) {
        AmbientBackdrop()
        Scaffold(
            topBar = {
                SettingsTopBar(title = s.backupTitle, onBack = onBack, backDescription = s.back)
            },
            containerColor = Color.Transparent,
            contentColor = colors.text,
            snackbarHost = {
                SnackbarHost(snackbar) { data ->
                    Surface(
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                        shape = RoundedCornerShape(14.dp),
                        color = colors.raised,
                        border = androidx.compose.foundation.BorderStroke(1.dp, colors.hairline),
                    ) {
                        Text(
                            data.visuals.message,
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.text,
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                        )
                    }
                }
            },
        ) { padding ->
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(padding)
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 18.dp),
            ) {
                SectionLabel(s.backupDriveSection)
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .cardSurface(RoundedCornerShape(18.dp))
                        .padding(16.dp),
                ) {
                    val driveTitle = when {
                        !state.driveConnected -> s.backupDriveNotConnected
                        !state.driveEmail.isNullOrBlank() -> s.backupDriveConnectedAs(state.driveEmail!!)
                        else -> s.backupDriveConnected
                    }
                    Text(driveTitle, style = MaterialTheme.typography.titleSmall, color = colors.text)
                    if (state.driveConnected) {
                        Spacer(Modifier.height(2.dp))
                        val driveSub = when {
                            state.syncing -> s.backupDriveSyncing
                            state.lastSyncAt > 0L -> s.backupLastSync(formatBackupTime(state.lastSyncAt))
                            else -> s.backupDriveNeverSynced
                        }
                        Text(driveSub, style = MaterialTheme.typography.bodySmall, color = colors.muted)
                    }
                    state.lastError?.let { kind ->
                        Spacer(Modifier.height(8.dp))
                        Text(
                            syncErrorMessage(kind) ?: s.backupSyncGenericFailed,
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.danger,
                        )
                    }
                    if (state.driveConnected && state.keyState == BackupKeyState.NONE) {
                        Spacer(Modifier.height(6.dp))
                        Text(
                            s.backupDriveNeedPassword,
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.accent,
                        )
                    }
                    Spacer(Modifier.height(14.dp))
                    FlowRow(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        if (!state.driveConnected) {
                            PrimaryActionButton(
                                text = s.backupDriveConnect,
                                onClick = { connectDrive() },
                                enabled = !busy,
                                compact = true,
                            )
                        } else {
                            PrimaryActionButton(
                                text = if (state.syncing) s.backupDriveSyncing else s.backupDriveSyncNow,
                                onClick = { launchDriveSync() },
                                enabled = !busy && state.keyState == BackupKeyState.SAVED,
                                compact = true,
                            )
                            SecondaryButton(
                                text = s.backupDriveRestore,
                                onClick = { startDriveRestore() },
                                enabled = !busy,
                                compact = true,
                            )
                            if (state.canReplaceCloud && state.keyState == BackupKeyState.SAVED) {
                                SecondaryButton(
                                    text = s.backupDriveReplaceCloud,
                                    onClick = { confirmReplaceCloud = true },
                                    enabled = !busy,
                                    compact = true,
                                )
                            }
                            SecondaryButton(
                                text = s.backupDriveDisconnect,
                                onClick = { confirmDisconnect = true },
                                enabled = !busy,
                                danger = true,
                                compact = true,
                            )
                        }
                    }
                }

                Spacer(Modifier.height(20.dp))
                SectionLabel(s.backupPasswordSection)
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .cardSurface(RoundedCornerShape(18.dp))
                        .padding(16.dp),
                ) {
                    val pwTitle = when (state.keyState) {
                        BackupKeyState.NONE -> s.backupPasswordNone
                        BackupKeyState.SAVED -> s.backupPasswordSaved
                        BackupKeyState.LOCKED -> s.backupPasswordLocked
                    }
                    Text(
                        pwTitle,
                        style = MaterialTheme.typography.titleSmall,
                        color = if (state.keyState == BackupKeyState.LOCKED) colors.accent else colors.text,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(s.backupPasswordNote, style = MaterialTheme.typography.bodySmall, color = colors.muted)
                    Spacer(Modifier.height(14.dp))
                    FlowRow(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        when (state.keyState) {
                            BackupKeyState.NONE -> PrimaryActionButton(
                                text = s.backupSetPassword,
                                onClick = { showCreatePassword = true },
                                enabled = !busy,
                                compact = true,
                            )
                            BackupKeyState.SAVED -> {
                                SecondaryButton(
                                    text = s.backupChangePassword,
                                    onClick = { showChangePassword = true },
                                    enabled = !busy,
                                    compact = true,
                                )
                                SecondaryButton(
                                    text = s.backupForgetPassword,
                                    onClick = { confirmForget = true },
                                    enabled = !busy,
                                    danger = true,
                                    compact = true,
                                )
                            }
                            BackupKeyState.LOCKED -> {
                                PrimaryActionButton(
                                    text = s.backupUnlockPassword,
                                    onClick = { showUnlockPassword = true },
                                    enabled = !busy,
                                    compact = true,
                                )
                                SecondaryButton(
                                    text = s.backupSetNewPassword,
                                    onClick = { showCreatePassword = true },
                                    enabled = !busy,
                                    compact = true,
                                )
                            }
                        }
                    }
                }

                Spacer(Modifier.height(20.dp))
                SectionLabel(s.backupLocalSection)
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .cardSurface(RoundedCornerShape(18.dp))
                        .padding(16.dp),
                ) {
                    Text(
                        if (state.localBackupAt > 0L) {
                            s.backupLocalLastBackup(formatBackupTime(state.localBackupAt))
                        } else {
                            s.backupLocalNever
                        },
                        style = MaterialTheme.typography.titleSmall,
                        color = colors.text,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(s.backupLocalNote, style = MaterialTheme.typography.bodySmall, color = colors.muted)
                    if (state.keyState != BackupKeyState.SAVED) {
                        Spacer(Modifier.height(6.dp))
                        Text(s.backupSyncNoKey, style = MaterialTheme.typography.bodySmall, color = colors.accent)
                    }
                    Spacer(Modifier.height(14.dp))
                    FlowRow(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        SecondaryButton(
                            text = s.backupLocalBackupNow,
                            onClick = { createDocLauncher.launch(DriveAppData.FILE_NAME) },
                            enabled = !busy && state.keyState == BackupKeyState.SAVED,
                            compact = true,
                        )
                        SecondaryButton(
                            text = s.backupLocalRestoreNow,
                            onClick = { openDocLauncher.launch(arrayOf("*/*")) },
                            enabled = !busy,
                            compact = true,
                        )
                    }
                }

                Spacer(Modifier.height(24.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    TobiraMark(modifier = Modifier.size(22.dp))
                    Spacer(Modifier.width(9.dp))
                    Text(
                        s.privacyFooter,
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.muted,
                    )
                }
                Spacer(Modifier.height(12.dp))
                MadeByFooter()
                Spacer(Modifier.height(24.dp))
            }
        }
    }

    if (showCreatePassword) {
        val locked = state.keyState == BackupKeyState.LOCKED
        CreatePasswordDialog(
            title = s.backupCreatePasswordTitle,
            text = if (locked) s.backupCreatePasswordReplaceText else s.backupCreatePasswordText,
            onDismiss = { showCreatePassword = false },
            onSubmit = { password ->
                val result = BackupManager.createPassword(password, replaceCloud = locked)
                if (result.isSuccess) null else s.backupSyncGenericFailed
            },
            onDone = {
                showMessage(s.backupPasswordSavedToast)
                launchDriveSync()
            },
        )
    }

    if (showChangePassword) {
        ChangePasswordDialog(
            title = s.backupChangePasswordTitle,
            text = s.backupChangePasswordText,
            onDismiss = { showChangePassword = false },
            onSubmit = { current, next ->
                if (BackupManager.changePassword(current, next)) null else s.backupPasswordWrong
            },
            onDone = {
                showMessage(s.backupPasswordChangedToast)
                launchDriveSync()
            },
        )
    }

    if (showUnlockPassword) {
        SinglePasswordDialog(
            title = s.backupUnlockTitle,
            text = s.backupUnlockText,
            label = s.backupPasswordCurrent,
            confirmLabel = s.backupRestorePasswordConfirm,
            onDismiss = { showUnlockPassword = false },
            onSubmit = { password ->
                if (BackupManager.unlockWithPassword(password)) null else s.backupPasswordWrong
            },
            onDone = {
                showMessage(s.backupPasswordUnlockedToast)
                launchDriveSync()
            },
        )
    }

    if (confirmForget) {
        BackupConfirmDialog(
            title = s.backupForgetTitle,
            text = s.backupForgetText,
            confirmLabel = s.backupForgetConfirm,
            danger = true,
            onDismiss = { confirmForget = false },
            onConfirm = {
                confirmForget = false
                BackupManager.forgetSavedKey()
                showMessage(s.backupForgetToast)
            },
        )
    }

    if (confirmDisconnect) {
        BackupConfirmDialog(
            title = s.backupDriveDisconnectTitle,
            text = s.backupDriveDisconnectText,
            confirmLabel = s.backupDriveDisconnectConfirm,
            danger = true,
            onDismiss = { confirmDisconnect = false },
            onConfirm = {
                confirmDisconnect = false
                val email = BackupManager.state.value.driveEmail
                BackupManager.disconnectDrive()
                showMessage(s.backupDriveDisconnectedToast)
                scope.launch {
                    withTimeoutOrNull(15_000) { DriveAuth.revoke(context, email) }
                }
            },
        )
    }

    if (confirmReplaceCloud) {
        BackupConfirmDialog(
            title = s.backupDriveReplaceTitle,
            text = s.backupDriveReplaceText,
            confirmLabel = s.backupDriveReplaceCloud,
            danger = true,
            onDismiss = { confirmReplaceCloud = false },
            onConfirm = {
                confirmReplaceCloud = false
                BackupManager.requestReplaceCloud()
                launchDriveSync()
            },
        )
    }

    pendingRestore?.let { pending ->
        SinglePasswordDialog(
            title = s.backupRestorePasswordTitle,
            text = s.backupRestorePasswordText,
            label = s.backupPasswordCurrent,
            confirmLabel = s.backupRestorePasswordConfirm,
            onDismiss = { pendingRestore = null },
            onSubmit = { password ->
                val candidate = BackupManager.unlockRestore(pending.text, password)
                if (candidate == null) {
                    s.backupWrongPasswordOrCorrupt
                } else {
                    restorePlan = RestorePlan(candidate, pending.source, pending.file, pending.email)
                    pendingRestore = null
                    null
                }
            },
        )
    }

    restorePlan?.let { plan ->
        val summary = remember(plan) { BackupManager.restoreSummary(plan.candidate) }
        fun applyRestore(mode: RestoreMode) {
            restorePlan = null
            scope.launch {
                working = true
                val ok = when (plan.source) {
                    RestoreSource.DRIVE ->
                        BackupManager.applyDriveRestore(context, plan.candidate, plan.file!!, plan.email, mode)
                    RestoreSource.LOCAL ->
                        BackupManager.applyLocalRestore(context, plan.candidate, mode)
                }
                working = false
                showMessage(if (ok) s.backupRestoreDone else s.backupRestoreFailed)
            }
        }
        RestorePreviewDialog(
            summary = summary,
            onDismiss = { restorePlan = null },
            onMerge = { applyRestore(RestoreMode.MERGE) },
            onReplace = { applyRestore(RestoreMode.REPLACE) },
        )
    }
}

private fun formatBackupTime(ms: Long): String =
    if (ms <= 0L) "" else DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(ms))

@Composable
private fun BackupPasswordField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    imeAction: ImeAction = ImeAction.Next,
) {
    val colors = LocalTobiraColors.current
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        singleLine = true,
        label = { Text(label, style = MaterialTheme.typography.bodySmall) },
        visualTransformation = PasswordVisualTransformation(),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = imeAction),
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(12.dp),
        colors = OutlinedTextFieldDefaults.colors(
            focusedContainerColor = Color.Transparent,
            unfocusedContainerColor = Color.Transparent,
            focusedBorderColor = colors.accent,
            unfocusedBorderColor = colors.hairline,
            cursorColor = colors.accent,
            focusedTextColor = colors.text,
            unfocusedTextColor = colors.text,
            focusedLabelColor = colors.accent,
            unfocusedLabelColor = colors.muted,
        ),
    )
}

@Composable
private fun CreatePasswordDialog(
    title: String,
    text: String,
    onDismiss: () -> Unit,
    onSubmit: suspend (String) -> String?,
    onDone: () -> Unit,
) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var confirm by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        shape = RoundedCornerShape(22.dp),
        containerColor = colors.raised,
        titleContentColor = colors.text,
        textContentColor = colors.secondary,
        title = { Text(title) },
        text = {
            Column {
                Text(text, style = MaterialTheme.typography.bodyMedium, color = colors.secondary)
                Spacer(Modifier.height(12.dp))
                BackupPasswordField(password, { password = it; error = null }, s.backupPasswordNew)
                Spacer(Modifier.height(8.dp))
                BackupPasswordField(
                    confirm,
                    { confirm = it; error = null },
                    s.backupPasswordConfirm,
                    imeAction = ImeAction.Done,
                )
                error?.let {
                    Spacer(Modifier.height(6.dp))
                    Text(it, style = MaterialTheme.typography.bodySmall, color = colors.danger)
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = !busy && password.isNotEmpty() && confirm.isNotEmpty(),
                onClick = {
                    when {
                        password.length < BackupCrypto.PASSWORD_MIN_LENGTH -> error = s.backupPasswordTooShort
                        password != confirm -> error = s.backupPasswordMismatch
                        else -> scope.launch {
                            busy = true
                            val err = onSubmit(password)
                            busy = false
                            if (err == null) {
                                onDone()
                                onDismiss()
                            } else {
                                error = err
                            }
                        }
                    }
                },
            ) { Text(if (busy) s.backupBusy else s.backupPasswordSave, color = colors.accent) }
        },
        dismissButton = {
            TextButton(enabled = !busy, onClick = onDismiss) { Text(s.cancel, color = colors.secondary) }
        },
    )
}

@Composable
private fun ChangePasswordDialog(
    title: String,
    text: String,
    onDismiss: () -> Unit,
    onSubmit: suspend (String, String) -> String?,
    onDone: () -> Unit,
) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    val scope = rememberCoroutineScope()
    var current by remember { mutableStateOf("") }
    var next by remember { mutableStateOf("") }
    var confirm by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        shape = RoundedCornerShape(22.dp),
        containerColor = colors.raised,
        titleContentColor = colors.text,
        textContentColor = colors.secondary,
        title = { Text(title) },
        text = {
            Column {
                Text(text, style = MaterialTheme.typography.bodyMedium, color = colors.secondary)
                Spacer(Modifier.height(12.dp))
                BackupPasswordField(current, { current = it; error = null }, s.backupPasswordCurrent)
                Spacer(Modifier.height(8.dp))
                BackupPasswordField(next, { next = it; error = null }, s.backupPasswordNew)
                Spacer(Modifier.height(8.dp))
                BackupPasswordField(
                    confirm,
                    { confirm = it; error = null },
                    s.backupPasswordConfirm,
                    imeAction = ImeAction.Done,
                )
                error?.let {
                    Spacer(Modifier.height(6.dp))
                    Text(it, style = MaterialTheme.typography.bodySmall, color = colors.danger)
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = !busy && current.isNotEmpty() && next.isNotEmpty() && confirm.isNotEmpty(),
                onClick = {
                    when {
                        next.length < BackupCrypto.PASSWORD_MIN_LENGTH -> error = s.backupPasswordTooShort
                        next != confirm -> error = s.backupPasswordMismatch
                        else -> scope.launch {
                            busy = true
                            val err = onSubmit(current, next)
                            busy = false
                            if (err == null) {
                                onDone()
                                onDismiss()
                            } else {
                                error = err
                            }
                        }
                    }
                },
            ) { Text(if (busy) s.backupBusy else s.backupPasswordSaveNew, color = colors.accent) }
        },
        dismissButton = {
            TextButton(enabled = !busy, onClick = onDismiss) { Text(s.cancel, color = colors.secondary) }
        },
    )
}

@Composable
private fun SinglePasswordDialog(
    title: String,
    text: String,
    label: String,
    confirmLabel: String,
    onDismiss: () -> Unit,
    onSubmit: suspend (String) -> String?,
    onDone: (() -> Unit)? = null,
) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        shape = RoundedCornerShape(22.dp),
        containerColor = colors.raised,
        titleContentColor = colors.text,
        textContentColor = colors.secondary,
        title = { Text(title) },
        text = {
            Column {
                Text(text, style = MaterialTheme.typography.bodyMedium, color = colors.secondary)
                Spacer(Modifier.height(12.dp))
                BackupPasswordField(
                    password,
                    { password = it; error = null },
                    label,
                    imeAction = ImeAction.Done,
                )
                error?.let {
                    Spacer(Modifier.height(6.dp))
                    Text(it, style = MaterialTheme.typography.bodySmall, color = colors.danger)
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = !busy && password.isNotEmpty(),
                onClick = {
                    scope.launch {
                        busy = true
                        val err = onSubmit(password)
                        busy = false
                        if (err == null) {
                            onDone?.invoke()
                            onDismiss()
                        } else {
                            error = err
                        }
                    }
                },
            ) { Text(if (busy) s.backupBusy else confirmLabel, color = colors.accent) }
        },
        dismissButton = {
            TextButton(enabled = !busy, onClick = onDismiss) { Text(s.cancel, color = colors.secondary) }
        },
    )
}

@Composable
private fun RestorePreviewDialog(
    summary: RestoreSummary,
    onDismiss: () -> Unit,
    onMerge: () -> Unit,
    onReplace: () -> Unit,
) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    val hasLocal = summary.localAccounts > 0
    AlertDialog(
        onDismissRequest = onDismiss,
        shape = RoundedCornerShape(22.dp),
        containerColor = colors.raised,
        titleContentColor = colors.text,
        textContentColor = colors.secondary,
        title = { Text(s.backupRestorePreviewTitle) },
        text = {
            Column {
                Text(
                    s.backupRestorePreviewText(
                        summary.backupAccounts,
                        summary.backupLinked,
                        formatBackupTime(summary.createdAt),
                    ),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.secondary,
                )
                if (summary.labels.isNotEmpty()) {
                    Spacer(Modifier.height(8.dp))
                    Text(
                        summary.labels.joinToString(", "),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.text,
                    )
                }
                if (hasLocal) {
                    Spacer(Modifier.height(12.dp))
                    Text(
                        s.backupRestoreOnDevice(summary.localAccounts),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.secondary,
                    )
                    if (summary.duplicates > 0) {
                        Spacer(Modifier.height(6.dp))
                        Text(
                            s.backupRestoreDuplicates(summary.duplicates),
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.accent,
                        )
                    } else if (summary.newAccounts > 0) {
                        Spacer(Modifier.height(6.dp))
                        Text(
                            s.backupRestoreAdds(summary.newAccounts),
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.muted,
                        )
                    }
                }
            }
        },
        confirmButton = {
            if (hasLocal) {
                Column(horizontalAlignment = Alignment.End) {
                    TextButton(onClick = onMerge) { Text(s.backupRestoreMerge, color = colors.accent) }
                    TextButton(onClick = onReplace) { Text(s.backupRestoreReplace, color = colors.danger) }
                }
            } else {
                TextButton(onClick = onReplace) { Text(s.backupRestoreConfirm, color = colors.accent) }
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(s.cancel, color = colors.secondary) }
        },
    )
}

@Composable
private fun BackupConfirmDialog(
    title: String,
    text: String,
    confirmLabel: String,
    danger: Boolean,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    AlertDialog(
        onDismissRequest = onDismiss,
        shape = RoundedCornerShape(22.dp),
        containerColor = colors.raised,
        titleContentColor = colors.text,
        textContentColor = colors.secondary,
        title = { Text(title) },
        text = { Text(text) },
        confirmButton = {
            TextButton(onClick = onConfirm) {
                Text(confirmLabel, color = if (danger) colors.danger else colors.accent)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(s.cancel, color = colors.secondary) }
        },
    )
}
