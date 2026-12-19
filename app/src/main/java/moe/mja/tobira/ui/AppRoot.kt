package moe.mja.tobira.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import moe.mja.tobira.core.backup.BackupManager
import moe.mja.tobira.core.totp.QrPayloads
import moe.mja.tobira.core.vault.VaultStore
import moe.mja.tobira.i18n.LanguageStore
import moe.mja.tobira.i18n.LocalStrings
import moe.mja.tobira.i18n.stringsFor
import moe.mja.tobira.push.PushBus
import moe.mja.tobira.push.PushManager
import moe.mja.tobira.push.PushPrompt
import moe.mja.tobira.push.PushResponder
import moe.mja.tobira.ui.theme.LocalTobiraColors

private sealed interface Route {
    data object Home : Route
    data object AddAccount : Route
    data object ScanSignIn : Route
    data class Link(val accountId: String) : Route
    data object Enroll : Route
    data object Settings : Route
    data object SettingsAccounts : Route
    data object Backup : Route
}

@Composable
fun AppRoot() {
    val lang by LanguageStore.lang.collectAsStateWithLifecycle()
    val strings = remember(lang) { stringsFor(lang) }
    CompositionLocalProvider(LocalStrings provides strings) {
        AppRootContent()
    }
}

@Composable
private fun AppRootContent() {
    val context = LocalContext.current
    val s = LocalStrings.current
    val vault by VaultStore.data.collectAsStateWithLifecycle()
    var route by remember { mutableStateOf<Route>(Route.Home) }
    var flash by remember { mutableStateOf<String?>(null) }
    var pendingQr by remember { mutableStateOf<QrRequest?>(null) }
    var pushData by remember { mutableStateOf<Map<String, String>?>(null) }
    val scope = rememberCoroutineScope()

    LaunchedEffect(Unit) {
        PushBus.events.collect { data -> pushData = data }
    }

    val lifecycleOwner = LocalLifecycleOwner.current
    LaunchedEffect(lifecycleOwner, context) {
        lifecycleOwner.lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            // Check + sync the encrypted Drive backup every time Tobira comes to the foreground.
            launch { BackupManager.autoSync(context) }
            // Debounced push after local vault edits while the app stays open.
            launch {
                VaultStore.revision.collectLatest { revision ->
                    if (revision > 0L) {
                        delay(2500)
                        BackupManager.autoSync(context)
                    }
                }
            }
        }
    }

    BackHandler(enabled = route !is Route.Home) {
        route = when (route) {
            is Route.SettingsAccounts -> Route.Settings
            is Route.Backup -> Route.Settings
            else -> Route.Home
        }
    }

    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        when (val current = route) {
            is Route.Home -> HomeScreen(
                vault = vault,
                flashMessage = flash,
                onFlashShown = { flash = null },
                onAddManual = { route = Route.AddAccount },
                onWebLogin = { route = Route.Enroll },
                onScanSignIn = {
                    if (vault.sessions.isEmpty()) {
                        flash = s.flashNoLinkedSession
                    } else {
                        route = Route.ScanSignIn
                    }
                },
                onLinkSession = { account -> route = Route.Link(account.id) },
                onSettings = { route = Route.Settings },
            )

            is Route.AddAccount -> AddAccountScreen(
                onBack = { route = Route.Home },
                onSave = { account, session ->
                    VaultStore.update { v ->
                        v.copy(
                            accounts = v.accounts + account,
                            sessions = if (session != null) {
                                v.sessions + (account.id to session)
                            } else {
                                v.sessions
                            },
                        )
                    }
                    PushManager.sync(context)
                    flash = s.flashAccountAdded(account.label)
                    route = Route.Home
                },
            )

            is Route.ScanSignIn -> ScannerScreen(
                title = s.scanTitleSignIn,
                hint = s.scanHintSignIn,
                parse = { raw -> QrPayloads.parseSignIn(raw) },
                invalidMessage = { s.scanInvalidSignIn },
                onBack = { route = Route.Home },
                onResult = { parsed ->
                    @Suppress("UNCHECKED_CAST")
                    val pair = parsed as? Pair<String, String>
                    if (pair != null) pendingQr = QrRequest(pair.first, pair.second)
                    route = Route.Home
                },
            )

            is Route.Link -> {
                val account = vault.accounts.firstOrNull { it.id == current.accountId }
                if (account == null) {
                    LaunchedEffect(Unit) { route = Route.Home }
                } else {
                    LinkSessionScreen(
                        accountId = account.id,
                        accountLabel = account.riotId ?: account.label,
                        onBack = { route = Route.Home },
                        onDone = { ok, message ->
                            flash = message
                            route = Route.Home
                            if (!ok) PushManager.sync(context)
                        },
                    )
                }
            }

            is Route.Enroll -> LinkSessionScreen(
                accountId = null,
                accountLabel = null,
                onBack = { route = Route.Home },
                onDone = { ok, message ->
                    flash = message
                    route = Route.Home
                    if (!ok) PushManager.sync(context)
                },
            )

            is Route.Settings -> SettingsScreen(
                vault = vault,
                onBack = { route = Route.Home },
                onOpenAccounts = { route = Route.SettingsAccounts },
                onOpenBackup = { route = Route.Backup },
            )

            is Route.Backup -> BackupScreen(
                onBack = { route = Route.Settings },
            )

            is Route.SettingsAccounts -> AccountsSettingsScreen(
                vault = vault,
                onBack = { route = Route.Settings },
                onDeleteAccount = { account ->
                    VaultStore.update { v ->
                        v.copy(
                            accounts = v.accounts.filterNot { it.id == account.id },
                            sessions = v.sessions - account.id,
                        )
                    }
                    PushManager.sync(context)
                    flash = s.accountDeleted(account.label)
                },
            )
        }
    }

    pendingQr?.let { request ->
        QrSignInDialog(
            request = request,
            vault = vault,
            onDismiss = { pendingQr = null },
            onResult = { _, message ->
                flash = message
                pendingQr = null
            },
        )
    }

    pushData?.let { data ->
        PushApprovalDialog(
            data = data,
            vault = vault,
            onDismiss = { pushData = null },
            onResult = { message ->
                flash = message
                pushData = null
            },
        )
    }
}

@Composable
private fun PushApprovalDialog(
    data: Map<String, String>,
    vault: moe.mja.tobira.core.vault.VaultData,
    onDismiss: () -> Unit,
    onResult: (String) -> Unit,
) {
    val colors = LocalTobiraColors.current
    val context = LocalContext.current
    val s = LocalStrings.current
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val account = PushResponder.findAccount(vault, data["puuid"])
    val name = PushPrompt.displayName(data, account?.label ?: s.defaultRiotAccount)
    val details = listOfNotNull(
        PushPrompt.formatTime(data["attempted_at"]),
        PushPrompt.formatLocation(data),
    ).joinToString(" · ")

    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        shape = RoundedCornerShape(22.dp),
        containerColor = colors.raised,
        titleContentColor = colors.text,
        textContentColor = colors.secondary,
        title = { Text(s.pushDialogTitle) },
        text = {
            Column {
                Text(name, style = MaterialTheme.typography.titleMedium, color = colors.text)
                if (details.isNotEmpty()) {
                    Text(details, style = MaterialTheme.typography.bodyMedium, color = colors.secondary)
                }
                Spacer(Modifier.height(8.dp))
                if (account == null) {
                    Text(
                        s.pushAccountMissing,
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.danger,
                    )
                } else {
                    Text(
                        s.pushApproveQuestion,
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.text,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(
                        s.pushPrivacyNote,
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.muted,
                    )
                }
                error?.let {
                    Spacer(Modifier.height(6.dp))
                    Text(it, style = MaterialTheme.typography.bodySmall, color = colors.danger)
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = !busy && account != null,
                onClick = {
                    busy = true
                    scope.launch {
                        val (ok, message) = PushResponder.respond(context, data, true)
                        busy = false
                        if (ok) {
                            onResult(message)
                        } else {
                            error = message
                        }
                    }
                },
            ) { Text(if (busy) s.processing else s.allow, color = colors.accent) }
        },
        dismissButton = {
            TextButton(
                enabled = !busy && account != null,
                onClick = {
                    busy = true
                    scope.launch {
                        val (ok, message) = PushResponder.respond(context, data, false)
                        busy = false
                        if (ok) {
                            onResult(message)
                        } else {
                            error = message
                        }
                    }
                },
            ) { Text(s.deny, color = colors.secondary) }
        },
    )
}
