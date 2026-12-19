package moe.mja.tobira.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import moe.mja.tobira.core.riot.QrSessionInfo
import moe.mja.tobira.core.riot.RiotController
import moe.mja.tobira.core.vault.VaultData
import moe.mja.tobira.i18n.LocalStrings
import moe.mja.tobira.ui.theme.LocalTobiraColors
import java.text.SimpleDateFormat
import java.util.Date

data class QrRequest(val suuid: String, val cluster: String)

@Composable
fun QrSignInDialog(
    request: QrRequest,
    vault: VaultData,
    onDismiss: () -> Unit,
    onResult: (Boolean, String) -> Unit,
) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    val locale = LocalConfiguration.current.locales[0]
    val linkedAccounts = vault.accounts.filter { vault.sessions.containsKey(it.id) }
    var selectedId by remember { mutableStateOf(linkedAccounts.firstOrNull()?.id) }
    var info by remember { mutableStateOf<QrSessionInfo?>(null) }
    var infoLoading by remember { mutableStateOf(false) }
    var infoError by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()

    LaunchedEffect(selectedId) {
        val id = selectedId ?: return@LaunchedEffect
        infoLoading = true
        infoError = null
        val result = RiotController.qrInfo(id, request.suuid, request.cluster)
        result.onSuccess { info = it }
            .onFailure { infoError = it.message ?: s.qrInfoError }
        infoLoading = false
    }

    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        shape = RoundedCornerShape(22.dp),
        containerColor = colors.raised,
        titleContentColor = colors.text,
        textContentColor = colors.secondary,
        title = { Text(s.qrDialogTitle) },
        text = {
            Column {
                Text(
                    s.qrDialogIntro,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.height(12.dp))
                when {
                    linkedAccounts.isEmpty() -> {
                        Text(
                            s.qrNoLinked,
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.danger,
                        )
                    }
                    infoLoading -> {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            CircularProgressIndicator(modifier = Modifier.size(18.dp), color = colors.accent, strokeWidth = 2.dp)
                            Spacer(Modifier.width(10.dp))
                            Text(s.qrLoading, style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                    info != null -> {
                        val sessionInfo = info!!
                        val details = buildString {
                            val lat = sessionInfo.lat
                            val lon = sessionInfo.lon
                            if (lat != null && lon != null) {
                                append(s.qrLocation(lat, lon))
                            } else {
                                append(s.qrLocationUnavailable)
                            }
                            val ts = sessionInfo.timestampMs
                            if (ts != null && ts > 0) {
                                val ms = if (ts < 10_000_000_000L) ts * 1000 else ts
                                append("\n")
                                append(s.qrRequestTime)
                                append(SimpleDateFormat("d MMM HH:mm", locale).format(Date(ms)))
                            }
                        }
                        Text(details, style = MaterialTheme.typography.bodyMedium)
                        Spacer(Modifier.height(8.dp))
                    }
                    else -> {
                        infoError?.let {
                            Text(it, style = MaterialTheme.typography.bodySmall, color = colors.danger)
                            Spacer(Modifier.height(8.dp))
                        }
                    }
                }

                if (linkedAccounts.size > 1) {
                    Spacer(Modifier.height(4.dp))
                    Text(s.qrUseAccount, style = MaterialTheme.typography.labelLarge)
                    linkedAccounts.forEach { account ->
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable(enabled = !busy) { selectedId = account.id }
                                .padding(vertical = 2.dp),
                        ) {
                            RadioButton(
                                selected = selectedId == account.id,
                                onClick = { selectedId = account.id },
                                enabled = !busy,
                            )
                            Text(account.riotId ?: account.label, style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                } else if (linkedAccounts.size == 1) {
                    Spacer(Modifier.height(4.dp))
                    Text(
                        s.qrAccount(linkedAccounts.first().riotId ?: linkedAccounts.first().label),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }

                error?.let {
                    Spacer(Modifier.height(8.dp))
                    Text(it, style = MaterialTheme.typography.bodySmall, color = colors.danger)
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = !busy && selectedId != null && linkedAccounts.isNotEmpty(),
                onClick = {
                    val id = selectedId ?: return@TextButton
                    busy = true
                    error = null
                    scope.launch {
                        val result = RiotController.qrApprove(id, request.suuid, request.cluster)
                        busy = false
                        result.onSuccess { onResult(true, s.qrApproved) }
                            .onFailure { error = it.message ?: s.qrApproveFailed }
                    }
                },
            ) { Text(if (busy) s.processing else s.allow, color = colors.accent) }
        },
        dismissButton = {
            TextButton(enabled = !busy, onClick = onDismiss) { Text(s.deny, color = colors.secondary) }
        },
    )
}
