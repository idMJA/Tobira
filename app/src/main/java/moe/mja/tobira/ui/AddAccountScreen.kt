package moe.mja.tobira.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import moe.mja.tobira.core.riot.RiotApi
import moe.mja.tobira.core.totp.QrPayloads
import moe.mja.tobira.core.totp.TransferCode
import moe.mja.tobira.core.totp.Totp
import moe.mja.tobira.core.vault.Account
import moe.mja.tobira.core.vault.RiotSession
import moe.mja.tobira.i18n.LocalStrings
import moe.mja.tobira.ui.theme.CodeLargeStyle
import moe.mja.tobira.ui.theme.LocalTobiraColors
import java.util.UUID

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AddAccountScreen(
    onBack: () -> Unit,
    onSave: (Account, RiotSession?) -> Unit,
) {
    val colors = LocalTobiraColors.current
    val str = LocalStrings.current
    var label by remember { mutableStateOf("") }
    var secretInput by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }

    val transfer = remember(secretInput) { TransferCode.decode(secretInput) }
    val parsed = remember(secretInput) {
        if (transfer != null) null else QrPayloads.parseSeed(secretInput)
    }
    val cleanSecret = transfer?.secret ?: parsed?.secret ?: ""
    val isAuthenticator = transfer == null && QrPayloads.isAuthenticatorQr(secretInput)
    val isValid = transfer != null || parsed != null
    val transferHasSession = transfer != null &&
        (transfer.sso.isNotEmpty() || !transfer.accessToken.isNullOrBlank())
    val nowMs = rememberNowWhileResumed(500)

    fun save() {
        val transferPayload = TransferCode.decode(secretInput)
        val payload = if (transferPayload != null) null else QrPayloads.parseSeed(secretInput)
        if (transferPayload == null && payload == null) {
            error = if (isAuthenticator) str.seedAuthenticatorReject else str.errPasteSeed
            return
        }
        val id = UUID.randomUUID().toString()
        val finalLabel = label.trim().ifEmpty {
            transferPayload?.name?.trim()?.takeIf { it.isNotEmpty() } ?: str.defaultRiotAccount
        }
        val session = transferPayload?.let { transfer ->
            if (transfer.sso.isEmpty() && transfer.accessToken.isNullOrBlank()) {
                null
            } else {
                RiotSession(
                    accountId = id,
                    sso = transfer.sso,
                    puuid = transfer.puuid,
                    riotId = transfer.riotId ?: transfer.name,
                    accessToken = transfer.accessToken,
                    tokenExpiresAt = transfer.accessToken?.let { RiotApi.jwtExpiry(it) } ?: 0L,
                )
            }
        }
        onSave(
            Account(
                id = id,
                label = finalLabel,
                secret = transferPayload?.secret ?: payload!!.secret,
                puuid = transferPayload?.puuid,
                riotId = transferPayload?.riotId ?: transferPayload?.name,
                riotMobileActive = transferPayload?.active ?: (transferPayload != null),
            ),
            session,
        )
    }

    Box(modifier = Modifier.fillMaxSize()) {
        AmbientBackdrop()
        Scaffold(
            topBar = {
                TopAppBar(
                    title = { Text(str.manualTitle, style = MaterialTheme.typography.titleLarge) },
                    navigationIcon = {
                        IconButton(onClick = onBack) {
                            Icon(
                                Icons.AutoMirrored.Filled.ArrowBack,
                                contentDescription = str.back,
                                tint = colors.secondary,
                            )
                        }
                    },
                    colors = TopAppBarDefaults.topAppBarColors(
                        containerColor = Color.Transparent,
                        scrolledContainerColor = Color.Transparent,
                        titleContentColor = colors.text,
                    ),
                )
            },
            containerColor = Color.Transparent,
            contentColor = colors.text,
        ) { padding ->
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(padding)
                    .verticalScroll(rememberScrollState())
                    .imePadding()
                    .padding(horizontal = 18.dp),
            ) {
                Text(
                    str.manualSubtitle,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.secondary,
                    modifier = Modifier.padding(start = 2.dp, end = 2.dp, bottom = 14.dp),
                )
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .cardSurface(RoundedCornerShape(18.dp))
                        .padding(16.dp),
                ) {
                    OutlinedTextField(
                        value = label,
                        onValueChange = {
                            label = it
                            error = null
                        },
                        label = { Text(str.accountName) },
                        placeholder = { Text(str.accountNamePlaceholder) },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(14.dp),
                        colors = formFieldColors(),
                    )
                    Spacer(Modifier.height(10.dp))
                    OutlinedTextField(
                        value = secretInput,
                        onValueChange = {
                            secretInput = it
                            error = null
                        },
                        label = { Text(str.seedLabelText) },
                        supportingText = if (secretInput.isBlank()) null else {
                            {
                                Text(
                                    when {
                                        isAuthenticator -> str.seedAuthenticatorReject
                                        transferHasSession -> str.seedValidTransfer
                                        isValid -> str.seedValid
                                        else -> str.seedInvalid
                                    }
                                )
                            }
                        },
                        isError = secretInput.isNotBlank() && !isValid,
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(
                            capitalization = KeyboardCapitalization.None,
                            autoCorrectEnabled = false,
                        ),
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(14.dp),
                        colors = formFieldColors(),
                    )
                    Spacer(Modifier.height(4.dp))
                    Text(
                        str.totpParamsNote,
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.muted,
                    )
                }

                if (isValid) {
                    Spacer(Modifier.height(12.dp))
                    val counter = Math.floorDiv(nowMs / 1000, Totp.PERIOD.toLong())
                    val preview = remember(cleanSecret, counter) {
                        Totp.code(cleanSecret, nowMs / 1000)
                    }
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .cardSurface(RoundedCornerShape(18.dp))
                            .padding(horizontal = 18.dp, vertical = 16.dp),
                    ) {
                        Text(
                            str.codePreview,
                            style = MaterialTheme.typography.labelSmall,
                            color = colors.secondary,
                        )
                        Spacer(Modifier.height(2.dp))
                        Text(
                            Totp.formatCode(preview),
                            style = CodeLargeStyle,
                            color = colors.accent,
                        )
                    }
                }

                error?.let {
                    Spacer(Modifier.height(10.dp))
                    Text(
                        it,
                        color = colors.danger,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }

                Spacer(Modifier.height(18.dp))
                PrimaryActionButton(
                    text = str.saveAccount,
                    onClick = { save() },
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(20.dp))
                MadeByFooter()
                Spacer(Modifier.height(12.dp))
            }
        }
    }
}

@Composable
private fun formFieldColors(): androidx.compose.material3.TextFieldColors {
    val colors = LocalTobiraColors.current
    return OutlinedTextFieldDefaults.colors(
        focusedContainerColor = Color.Transparent,
        unfocusedContainerColor = Color.Transparent,
        disabledContainerColor = Color.Transparent,
        focusedBorderColor = colors.accent,
        unfocusedBorderColor = colors.hairline,
        cursorColor = colors.accent,
        focusedLabelColor = colors.accent,
        unfocusedLabelColor = colors.secondary,
        focusedTextColor = colors.text,
        unfocusedTextColor = colors.text,
        focusedPlaceholderColor = colors.muted,
        unfocusedPlaceholderColor = colors.muted,
        focusedSupportingTextColor = colors.secondary,
        unfocusedSupportingTextColor = colors.muted,
        errorBorderColor = colors.danger,
        errorCursorColor = colors.danger,
        errorLabelColor = colors.danger,
        errorSupportingTextColor = colors.danger,
    )
}
