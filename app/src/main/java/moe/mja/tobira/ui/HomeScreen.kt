package moe.mja.tobira.ui

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import moe.mja.tobira.core.riot.RiotController
import moe.mja.tobira.core.totp.Totp
import moe.mja.tobira.core.vault.Account
import moe.mja.tobira.core.vault.VaultData
import moe.mja.tobira.i18n.LocalStrings
import moe.mja.tobira.ui.theme.CodeCompactStyle
import moe.mja.tobira.ui.theme.CodeMaskStyle
import moe.mja.tobira.ui.theme.LocalTobiraColors
import moe.mja.tobira.ui.theme.MonoLabelStyle
import kotlin.math.roundToInt

private val SwipeTrayWidth = 144.dp

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(
    vault: VaultData,
    flashMessage: String?,
    onFlashShown: () -> Unit,
    onAddManual: () -> Unit,
    onWebLogin: () -> Unit,
    onScanSignIn: () -> Unit,
    onLinkSession: (Account) -> Unit,
    onSettings: () -> Unit,
) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }
    val snackbarJob = remember { arrayOfNulls<Job>(1) }
    var showAddSheet by remember { mutableStateOf(false) }
    var revealedIds by remember { mutableStateOf(setOf<String>()) }
    var openRowId by remember { mutableStateOf<String?>(null) }

    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_PAUSE || event == Lifecycle.Event.ON_STOP) {
                revealedIds = emptySet()
                openRowId = null
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    fun showMessage(message: String) {
        snackbarJob[0]?.cancel()
        snackbarJob[0] = scope.launch { snackbar.showSnackbar(message) }
    }

    LaunchedEffect(flashMessage) {
        val message = flashMessage ?: return@LaunchedEffect
        onFlashShown()
        showMessage(message)
    }

    val nowMs = rememberNowWhileResumed(1000)
    val epochSeconds = nowMs / 1000
    val remaining = Totp.secondsRemaining(epochSeconds)
    val attentionCount = vault.accounts.count { account ->
        vault.sessions.containsKey(account.id) && !account.riotMobileActive
    }

    Box(modifier = Modifier.fillMaxSize()) {
        AmbientBackdrop()
        Scaffold(
            topBar = {
                TopAppBar(
                    title = {
                        Text("Tobira", style = MaterialTheme.typography.titleLarge)
                    },
                    actions = {
                        IconButton(onClick = onSettings) {
                            Icon(
                                Icons.Default.Settings,
                                contentDescription = s.settingsCd,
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
            floatingActionButton = {
                FloatingActionButton(
                    onClick = { showAddSheet = true },
                    containerColor = colors.accent,
                    contentColor = colors.onAccent,
                    shape = CircleShape,
                ) {
                    Icon(Icons.Default.Add, contentDescription = s.addAccountCd)
                }
            },
            snackbarHost = {
                SnackbarHost(snackbar) { data ->
                    Surface(
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                        shape = RoundedCornerShape(14.dp),
                        color = colors.raised,
                        border = BorderStroke(1.dp, colors.hairline),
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
            containerColor = Color.Transparent,
            contentColor = colors.text,
        ) { padding ->
            LazyColumn(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(padding)
                    .padding(horizontal = 18.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
                contentPadding = PaddingValues(bottom = 104.dp),
            ) {
                if (attentionCount > 0) {
                    item(key = "attention") {
                        AttentionNotice(
                            text = if (attentionCount == 1) s.attentionOne else s.attentionMany(attentionCount),
                        )
                    }
                }

                item(key = "qr") {
                    QrSignInRow(onClick = onScanSignIn)
                }

                item(key = "accounts-header") {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(top = 8.dp, start = 2.dp, end = 2.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            s.accountsTitle,
                            style = MaterialTheme.typography.titleSmall,
                            color = colors.secondary,
                            modifier = Modifier.weight(1f),
                        )
                        if (vault.accounts.isNotEmpty()) {
                            Text(
                                s.nextIn(remaining),
                                style = MonoLabelStyle,
                                color = colors.muted,
                            )
                        }
                    }
                }

                if (vault.accounts.isEmpty()) {
                    item(key = "empty") {
                        EmptyVault(onAddManual = onAddManual, onWebLogin = onWebLogin)
                    }
                } else {
                    items(vault.accounts, key = { it.id }) { account ->
                        val linked = vault.sessions[account.id]
                        SwipeAccountRow(
                            account = account,
                            linked = linked != null,
                            revealed = account.id in revealedIds,
                            epochSeconds = epochSeconds,
                            isOpen = openRowId == account.id,
                            onOpenChange = { open ->
                                if (open) {
                                    openRowId = account.id
                                } else if (openRowId == account.id) {
                                    openRowId = null
                                }
                            },
                            onReveal = { revealedIds = revealedIds + account.id },
                            onCopy = {
                                val code = Totp.code(account.secret, System.currentTimeMillis() / 1000)
                                copyToClipboard(context, account.label, code, sensitive = true)
                            },
                            onLinkSession = {
                                openRowId = null
                                onLinkSession(account)
                            },
                            onActivateMobile = {
                                openRowId = null
                                scope.launch {
                                    val result = RiotController.activateRiotMobile(account.id)
                                    showMessage(result.getOrElse { it.message ?: s.failedActivateRiotMobile })
                                }
                            },
                        )
                    }
                }

                item(key = "footer") {
                    MadeByFooter(modifier = Modifier.padding(top = 8.dp, bottom = 4.dp))
                }
            }
        }
    }

    if (showAddSheet) {
        val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(
            onDismissRequest = { showAddSheet = false },
            sheetState = sheetState,
            shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
            containerColor = colors.surface,
            contentColor = colors.text,
            dragHandle = { BottomSheetDefaults.DragHandle(color = colors.hairline) },
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp)
                    .padding(bottom = 28.dp),
            ) {
                Text(s.addAccountTitle, style = MaterialTheme.typography.titleLarge)
                Spacer(Modifier.height(6.dp))
                Text(
                    s.addAccountHelper,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.secondary,
                )
                Spacer(Modifier.height(18.dp))
                PrimaryActionButton(
                    text = s.webLoginButton,
                    onClick = {
                        showAddSheet = false
                        onWebLogin()
                    },
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(10.dp))
                SecondaryButton(
                    text = s.addManualButton,
                    onClick = {
                        showAddSheet = false
                        onAddManual()
                    },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
private fun AttentionNotice(text: String) {
    val colors = LocalTobiraColors.current
    val shape = RoundedCornerShape(12.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(colors.accentSoft)
            .border(1.dp, colors.accent.copy(alpha = 0.28f), shape)
            .padding(horizontal = 12.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(6.dp)
                .clip(CircleShape)
                .background(colors.accent)
        )
        Spacer(Modifier.width(9.dp))
        Text(
            text,
            style = MaterialTheme.typography.bodySmall,
            color = colors.accent,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun QrSignInRow(onClick: () -> Unit) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    val shape = RoundedCornerShape(16.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .cardSurface(shape)
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(RoundedCornerShape(11.dp))
                .background(colors.accentSoft),
            contentAlignment = Alignment.Center,
        ) {
            QrGlyph(color = colors.accent, modifier = Modifier.size(21.dp))
        }
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                s.qrSignInTitle,
                style = MaterialTheme.typography.titleSmall,
                color = colors.text,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                s.qrSignInSubtitle,
                style = MaterialTheme.typography.bodySmall,
                color = colors.secondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Icon(
            Icons.AutoMirrored.Filled.ArrowForward,
            contentDescription = null,
            tint = colors.muted,
            modifier = Modifier.size(18.dp),
        )
    }
}

@Composable
private fun EmptyVault(onAddManual: () -> Unit, onWebLogin: () -> Unit) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .cardSurface(RoundedCornerShape(20.dp))
            .padding(22.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        TobiraMark(modifier = Modifier.size(56.dp))
        Spacer(Modifier.height(16.dp))
        Text(s.emptyTitle, style = MaterialTheme.typography.titleLarge)
        Spacer(Modifier.height(6.dp))
        Text(
            s.emptyBody,
            style = MaterialTheme.typography.bodyMedium,
            color = colors.secondary,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(20.dp))
        PrimaryActionButton(
            text = s.webLoginButton,
            onClick = onWebLogin,
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(10.dp))
        SecondaryButton(
            text = s.addManualButton,
            onClick = onAddManual,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

@Composable
private fun SwipeAccountRow(
    account: Account,
    linked: Boolean,
    revealed: Boolean,
    epochSeconds: Long,
    isOpen: Boolean,
    onOpenChange: (Boolean) -> Unit,
    onReveal: () -> Unit,
    onCopy: () -> Unit,
    onLinkSession: () -> Unit,
    onActivateMobile: () -> Unit,
) {
    val colors = LocalTobiraColors.current
    val s = LocalStrings.current
    val scope = rememberCoroutineScope()
    val shape = RoundedCornerShape(16.dp)
    val trayPx = with(LocalDensity.current) { SwipeTrayWidth.toPx() }
    var offsetX by remember { mutableFloatStateOf(0f) }

    LaunchedEffect(isOpen) {
        if (!isOpen && offsetX != 0f) {
            animate(offsetX, 0f, animationSpec = tween(180)) { value, _ -> offsetX = value }
        }
    }

    val counter = Math.floorDiv(epochSeconds, Totp.PERIOD.toLong())
    val code = remember(account.secret, counter) {
        Totp.code(account.secret, epochSeconds)
    }
    val dotColor = when {
        linked && account.riotMobileActive -> colors.success
        linked && !account.riotMobileActive -> colors.accent
        else -> colors.muted
    }
    val primaryLabel = when {
        !linked -> s.linkSessionAction
        !account.riotMobileActive -> s.activateAction
        else -> s.relinkAction
    }
    val primaryAction: () -> Unit =
        if (linked && !account.riotMobileActive) onActivateMobile else onLinkSession

    val revealPx = (-offsetX).coerceIn(0f, trayPx)

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(68.dp)
            .clip(shape)
            .background(colors.surface),
    ) {
        Row(
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(account.id, trayPx) {
                    detectHorizontalDragGestures(
                        onHorizontalDrag = { change, dragAmount ->
                            change.consume()
                            offsetX = (offsetX + dragAmount).coerceIn(-trayPx, 0f)
                        },
                        onDragEnd = {
                            val open = offsetX <= -trayPx * 0.35f
                            val target = if (open) -trayPx else 0f
                            scope.launch {
                                animate(offsetX, target, animationSpec = tween(180)) { value, _ ->
                                    offsetX = value
                                }
                                onOpenChange(open)
                            }
                        },
                        onDragCancel = {
                            val target = if (isOpen) -trayPx else 0f
                            scope.launch {
                                animate(offsetX, target, animationSpec = tween(180)) { value, _ ->
                                    offsetX = value
                                }
                            }
                        },
                    )
                }
                .padding(start = 16.dp, end = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        account.label,
                        style = MaterialTheme.typography.titleSmall,
                        color = colors.text,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    Spacer(Modifier.width(6.dp))
                    Box(
                        modifier = Modifier
                            .size(6.dp)
                            .clip(CircleShape)
                            .background(dotColor)
                    )
                }
                val sub = account.riotId?.takeIf { it.isNotBlank() && it != account.label }
                if (sub != null) {
                    Text(
                        sub,
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.muted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(10.dp))
                    .clickable(onClick = { if (revealed) onCopy() else onReveal() })
                    .padding(horizontal = 8.dp, vertical = 10.dp),
                contentAlignment = Alignment.CenterEnd,
            ) {
                if (revealed) {
                    Text(
                        text = Totp.formatCode(code),
                        style = CodeCompactStyle,
                        color = colors.accent,
                    )
                } else {
                    Text(
                        text = "••••••",
                        style = CodeMaskStyle.copy(fontSize = 18.sp, lineHeight = 22.sp, letterSpacing = 2.sp),
                        color = colors.muted,
                    )
                }
            }
        }

        if (revealPx > 0.5f) {
            Row(
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .offset { IntOffset((trayPx - revealPx).roundToInt(), 0) }
                    .width(SwipeTrayWidth)
                    .fillMaxHeight()
                    .background(colors.swipeTray),
            ) {
                SwipeAction(
                    label = s.copyAction,
                    onClick = {
                        onCopy()
                        onOpenChange(false)
                    },
                    modifier = Modifier.weight(1f),
                )
                SwipeAction(
                    label = primaryLabel,
                    onClick = {
                        onOpenChange(false)
                        primaryAction()
                    },
                    modifier = Modifier.weight(1f),
                )
            }
        }

        Box(
            modifier = Modifier
                .matchParentSize()
                .border(1.dp, colors.hairline, shape)
        )
    }
}

@Composable
private fun SwipeAction(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = LocalTobiraColors.current
    Box(
        modifier = modifier
            .fillMaxHeight()
            .clickable(onClick = onClick)
            .padding(horizontal = 4.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelMedium,
            fontWeight = FontWeight.Medium,
            color = colors.accent,
            textAlign = TextAlign.Center,
            maxLines = 2,
            lineHeight = 15.sp,
        )
    }
}
