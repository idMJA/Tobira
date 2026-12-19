package moe.mja.tobira.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import moe.mja.tobira.core.totp.TransferCode
import moe.mja.tobira.core.vault.Account
import moe.mja.tobira.core.vault.VaultData
import moe.mja.tobira.core.vault.VaultStore
import moe.mja.tobira.i18n.AppLang
import moe.mja.tobira.i18n.LanguageStore
import moe.mja.tobira.i18n.LocalStrings
import moe.mja.tobira.push.PushManager
import moe.mja.tobira.ui.theme.LocalTobiraColors
import moe.mja.tobira.ui.theme.ThemeStore

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(
    vault: VaultData,
    onBack: () -> Unit,
    onOpenAccounts: () -> Unit,
    onOpenBackup: () -> Unit,
) {
    val colors = LocalTobiraColors.current
    val context = LocalContext.current
    val s = LocalStrings.current
    val lang by LanguageStore.lang.collectAsStateWithLifecycle()
    val oled by ThemeStore.oled.collectAsStateWithLifecycle()
    var showLanguage by remember { mutableStateOf(false) }
    var confirmUnlinkAll by remember { mutableStateOf(false) }

    Box(modifier = Modifier.fillMaxSize()) {
        AmbientBackdrop()
        Scaffold(
            topBar = {
                SettingsTopBar(title = s.settingsTitle, onBack = onBack, backDescription = s.back)
            },
            containerColor = Color.Transparent,
            contentColor = colors.text,
        ) { padding ->
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(padding)
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 18.dp),
            ) {
                SectionLabel(s.preferencesSection)
                Column(modifier = Modifier.fillMaxWidth().cardSurface(RoundedCornerShape(18.dp))) {
                    ToggleRow(
                        title = s.pushApproval,
                        subtitle = s.pushApprovalSub,
                        checked = vault.pushEnabled,
                        onCheckedChange = { enabled ->
                            VaultStore.update { it.copy(pushEnabled = enabled) }
                            PushManager.sync(context)
                        },
                    )
                    HairlineDivider()
                    ToggleRow(
                        title = s.oledBlack,
                        subtitle = s.oledBlackSub,
                        checked = oled,
                        onCheckedChange = { enabled -> ThemeStore.set(context, enabled) },
                    )
                    HairlineDivider()
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { showLanguage = true }
                            .padding(horizontal = 16.dp, vertical = 14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            s.languageTitle,
                            style = MaterialTheme.typography.bodyLarge,
                            color = colors.text,
                            modifier = Modifier.weight(1f),
                        )
                        Text(
                            lang.nativeName,
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.secondary,
                        )
                        Spacer(Modifier.width(4.dp))
                        Text("›", style = MaterialTheme.typography.titleMedium, color = colors.muted)
                    }
                }

                Spacer(Modifier.height(20.dp))

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .cardSurface(RoundedCornerShape(18.dp))
                        .clickable(onClick = onOpenAccounts)
                        .padding(horizontal = 16.dp, vertical = 15.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        s.accountsTitle,
                        style = MaterialTheme.typography.bodyLarge,
                        color = colors.text,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        s.accountsCount(vault.accounts.size),
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.secondary,
                    )
                    Spacer(Modifier.width(4.dp))
                    Text("›", style = MaterialTheme.typography.titleMedium, color = colors.muted)
                }

                Spacer(Modifier.height(12.dp))

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .cardSurface(RoundedCornerShape(18.dp))
                        .clickable(onClick = onOpenBackup)
                        .padding(horizontal = 16.dp, vertical = 15.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            s.backupTitle,
                            style = MaterialTheme.typography.bodyLarge,
                            color = colors.text,
                        )
                        Spacer(Modifier.height(2.dp))
                        Text(
                            s.backupSubtitle,
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.muted,
                        )
                    }
                    Spacer(Modifier.width(4.dp))
                    Text("›", style = MaterialTheme.typography.titleMedium, color = colors.muted)
                }

                Spacer(Modifier.height(20.dp))

                SectionLabel(s.dangerZone)
                val hasSessions = vault.sessions.isNotEmpty()
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .cardSurface(RoundedCornerShape(18.dp))
                        .clickable(enabled = hasSessions) { confirmUnlinkAll = true }
                        .padding(horizontal = 16.dp, vertical = 15.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        s.unlinkAll,
                        style = MaterialTheme.typography.bodyLarge,
                        color = if (hasSessions) colors.danger else colors.muted,
                    )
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

    if (showLanguage) {
        LanguageSheet(
            current = lang,
            onDismiss = { showLanguage = false },
            onSelect = { next ->
                if (next != LanguageStore.lang.value) {
                    LanguageStore.set(context, next)
                    PushManager.sync(context)
                }
                showLanguage = false
            },
        )
    }

    if (confirmUnlinkAll) {
        AlertDialog(
            onDismissRequest = { confirmUnlinkAll = false },
            shape = RoundedCornerShape(22.dp),
            containerColor = colors.raised,
            titleContentColor = colors.text,
            textContentColor = colors.secondary,
            title = { Text(s.unlinkDialogTitle) },
            text = { Text(s.unlinkDialogText) },
            confirmButton = {
                TextButton(onClick = {
                    VaultStore.update { it.copy(sessions = emptyMap()) }
                    PushManager.sync(context)
                    confirmUnlinkAll = false
                }) { Text(s.unlinkConfirm, color = colors.danger) }
            },
            dismissButton = {
                TextButton(onClick = { confirmUnlinkAll = false }) { Text(s.cancel, color = colors.secondary) }
            },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AccountsSettingsScreen(
    vault: VaultData,
    onBack: () -> Unit,
    onDeleteAccount: (Account) -> Unit,
) {
    val colors = LocalTobiraColors.current
    val context = LocalContext.current
    val s = LocalStrings.current
    var deleteTarget by remember { mutableStateOf<Account?>(null) }
    var copyKeyTarget by remember { mutableStateOf<Account?>(null) }
    var transferTarget by remember { mutableStateOf<Account?>(null) }

    Box(modifier = Modifier.fillMaxSize()) {
        AmbientBackdrop()
        Scaffold(
            topBar = {
                SettingsTopBar(title = s.accountsTitle, onBack = onBack, backDescription = s.back)
            },
            containerColor = Color.Transparent,
            contentColor = colors.text,
        ) { padding ->
            LazyColumn(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(padding)
                    .padding(horizontal = 18.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
                contentPadding = PaddingValues(bottom = 28.dp),
            ) {
                item(key = "intro") {
                    Text(
                        s.accountsSubtitle,
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.secondary,
                        modifier = Modifier.padding(start = 2.dp, end = 2.dp, bottom = 4.dp),
                    )
                }
                if (vault.accounts.isEmpty()) {
                    item(key = "empty") {
                        Text(
                            s.noAccounts,
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.muted,
                            modifier = Modifier
                                .fillMaxWidth()
                                .cardSurface(RoundedCornerShape(16.dp))
                                .padding(16.dp),
                        )
                    }
                } else {
                    items(vault.accounts, key = { it.id }) { account ->
                        val linked = vault.sessions.containsKey(account.id)
                        val dotColor = when {
                            linked && account.riotMobileActive -> colors.success
                            linked && !account.riotMobileActive -> colors.accent
                            else -> colors.muted
                        }
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .cardSurface(RoundedCornerShape(16.dp))
                                .padding(start = 14.dp, end = 8.dp, top = 10.dp, bottom = 4.dp),
                        ) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Box(
                                    modifier = Modifier
                                        .size(6.dp)
                                        .clip(CircleShape)
                                        .background(dotColor)
                                )
                                Spacer(Modifier.width(10.dp))
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        account.label,
                                        style = MaterialTheme.typography.titleSmall,
                                        color = colors.text,
                                        maxLines = 1,
                                    )
                                    val sub = account.riotId?.takeIf { it.isNotBlank() && it != account.label }
                                    if (sub != null) {
                                        Text(
                                            sub,
                                            style = MaterialTheme.typography.bodySmall,
                                            color = colors.muted,
                                            maxLines = 1,
                                        )
                                    } else if (!linked) {
                                        Text(
                                            s.statusNoSession,
                                            style = MaterialTheme.typography.bodySmall,
                                            color = colors.muted,
                                        )
                                    }
                                }
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.End,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                TextButton(
                                    onClick = { copyKeyTarget = account },
                                    contentPadding = PaddingValues(horizontal = 8.dp),
                                ) {
                                    Text(s.copyKeyAction, color = colors.accent)
                                }
                                TextButton(
                                    onClick = { transferTarget = account },
                                    contentPadding = PaddingValues(horizontal = 8.dp),
                                ) {
                                    Text(s.transferAction, color = colors.accent)
                                }
                                TextButton(
                                    onClick = { deleteTarget = account },
                                    contentPadding = PaddingValues(horizontal = 8.dp),
                                ) {
                                    Text(s.delete, color = colors.danger)
                                }
                            }
                        }
                    }
                }
                item(key = "footer") {
                    MadeByFooter(modifier = Modifier.padding(top = 8.dp, bottom = 4.dp))
                }
            }
        }
    }

    copyKeyTarget?.let { account ->
        CopyKeyDialog(
            onDismiss = { copyKeyTarget = null },
            onConfirm = {
                copyToClipboard(context, account.label, account.secret, sensitive = true)
                copyKeyTarget = null
            },
        )
    }

    transferTarget?.let { account ->
        TransferCodeDialog(
            onDismiss = { transferTarget = null },
            onConfirm = {
                val code = TransferCode.encode(account, vault.sessions[account.id])
                copyToClipboard(context, account.label, code, sensitive = true)
                transferTarget = null
            },
        )
    }

    deleteTarget?.let { account ->
        DeleteAccountDialog(
            account = account,
            onDismiss = { deleteTarget = null },
            onConfirm = {
                deleteTarget = null
                onDeleteAccount(account)
            },
        )
    }
}

@Composable
private fun CopyKeyDialog(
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
        title = { Text(s.copyKeyDialogTitle) },
        text = { Text(s.copyKeyDialogText) },
        confirmButton = {
            TextButton(onClick = onConfirm) {
                Text(s.copyKeyConfirm, color = colors.accent)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(s.cancel, color = colors.secondary) }
        },
    )
}

@Composable
private fun TransferCodeDialog(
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
        title = { Text(s.transferDialogTitle) },
        text = { Text(s.transferDialogText) },
        confirmButton = {
            TextButton(onClick = onConfirm) {
                Text(s.transferConfirm, color = colors.accent)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(s.cancel, color = colors.secondary) }
        },
    )
}

@Composable
private fun DeleteAccountDialog(
    account: Account,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    var typed by remember(account.id) { mutableStateOf("") }
    val matches = typed == account.label

    AlertDialog(
        onDismissRequest = onDismiss,
        shape = RoundedCornerShape(22.dp),
        containerColor = colors.raised,
        titleContentColor = colors.text,
        textContentColor = colors.secondary,
        title = { Text(s.deleteAccountTitle(account.label)) },
        text = {
            Column {
                Text(
                    s.deleteAccountText(account.label),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.secondary,
                )
                Spacer(Modifier.height(12.dp))
                OutlinedTextField(
                    value = typed,
                    onValueChange = { typed = it },
                    singleLine = true,
                    placeholder = { Text(s.typeToConfirm(account.label)) },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(12.dp),
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedContainerColor = Color.Transparent,
                        unfocusedContainerColor = Color.Transparent,
                        focusedBorderColor = colors.danger,
                        unfocusedBorderColor = colors.hairline,
                        cursorColor = colors.danger,
                        focusedTextColor = colors.text,
                        unfocusedTextColor = colors.text,
                        focusedPlaceholderColor = colors.muted,
                        unfocusedPlaceholderColor = colors.muted,
                    ),
                )
                Spacer(Modifier.height(6.dp))
                Text(
                    s.deleteConfirmHint,
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.muted,
                )
            }
        },
        confirmButton = {
            TextButton(enabled = matches, onClick = onConfirm) {
                Text(s.delete, color = if (matches) colors.danger else colors.muted)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(s.cancel, color = colors.secondary) }
        },
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SettingsTopBar(title: String, onBack: () -> Unit, backDescription: String) {
    val colors = LocalTobiraColors.current
    TopAppBar(
        title = { Text(title, style = MaterialTheme.typography.titleLarge) },
        navigationIcon = {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = backDescription, tint = colors.secondary)
            }
        },
        colors = TopAppBarDefaults.topAppBarColors(
            containerColor = Color.Transparent,
            scrolledContainerColor = Color.Transparent,
            titleContentColor = colors.text,
        ),
    )
}

@Composable
internal fun SectionLabel(text: String) {
    val colors = LocalTobiraColors.current
    Text(
        text,
        style = MaterialTheme.typography.labelMedium,
        color = colors.muted,
        modifier = Modifier.padding(start = 2.dp, top = 4.dp, bottom = 8.dp),
    )
}

@Composable
private fun HairlineDivider() {
    val colors = LocalTobiraColors.current
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(1.dp)
            .background(colors.hairline)
    )
}

@Composable
private fun ToggleRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    val colors = LocalTobiraColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable { onCheckedChange(!checked) }
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, color = colors.text)
            Spacer(Modifier.height(2.dp))
            Text(subtitle, style = MaterialTheme.typography.bodySmall, color = colors.muted)
        }
        Spacer(Modifier.width(12.dp))
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
            colors = SwitchDefaults.colors(
                checkedThumbColor = colors.onAccent,
                checkedTrackColor = colors.accent,
                checkedBorderColor = colors.accent,
                uncheckedThumbColor = colors.secondary,
                uncheckedTrackColor = colors.raised,
                uncheckedBorderColor = colors.hairline,
            ),
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LanguageSheet(
    current: AppLang,
    onDismiss: () -> Unit,
    onSelect: (AppLang) -> Unit,
) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var query by remember { mutableStateOf("") }
    val q = query.trim().lowercase()
    val languages = AppLang.entries.filter { q.isEmpty() || it.nativeName.lowercase().contains(q) }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
        containerColor = colors.raised,
        contentColor = colors.text,
        dragHandle = { BottomSheetDefaults.DragHandle(color = colors.hairline) },
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp)
                .padding(bottom = 20.dp),
        ) {
            Text(s.languageTitle, style = MaterialTheme.typography.titleLarge)
            Spacer(Modifier.height(12.dp))
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                singleLine = true,
                placeholder = { Text(s.languageSearch) },
                leadingIcon = {
                    Icon(Icons.Default.Search, contentDescription = null, tint = colors.muted)
                },
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedContainerColor = colors.surface,
                    unfocusedContainerColor = colors.surface,
                    focusedBorderColor = colors.accent,
                    unfocusedBorderColor = colors.hairline,
                    cursorColor = colors.accent,
                    focusedTextColor = colors.text,
                    unfocusedTextColor = colors.text,
                    focusedPlaceholderColor = colors.muted,
                    unfocusedPlaceholderColor = colors.muted,
                ),
            )
            Spacer(Modifier.height(10.dp))
            if (languages.isEmpty()) {
                Text(
                    s.languageNoResults,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.muted,
                    modifier = Modifier.padding(vertical = 24.dp),
                )
            } else {
                LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 360.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    items(languages, key = { it.code }) { lang ->
                        val selected = lang == current
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(if (selected) colors.accentSoft else Color.Transparent)
                                .clickable { onSelect(lang) }
                                .padding(horizontal = 12.dp, vertical = 13.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                lang.nativeName,
                                style = MaterialTheme.typography.bodyLarge,
                                fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
                                color = if (selected) colors.accent else colors.text,
                                modifier = Modifier.weight(1f),
                            )
                            if (selected) {
                                Icon(
                                    Icons.Default.Check,
                                    contentDescription = null,
                                    tint = colors.accent,
                                    modifier = Modifier.size(20.dp),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}
