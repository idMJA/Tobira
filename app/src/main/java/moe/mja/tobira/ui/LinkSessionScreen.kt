package moe.mja.tobira.ui

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import java.util.concurrent.atomic.AtomicReference
import moe.mja.tobira.core.riot.RiotAccountSessionException
import moe.mja.tobira.core.riot.RiotApi
import moe.mja.tobira.core.riot.RiotController
import moe.mja.tobira.core.riot.RiotMobileReplaceRequiredException
import moe.mja.tobira.i18n.LocalStrings

private const val REMEMBER_JS = """
(function() {
  if (window.top !== window || window.__tobiraRemember) return;
  window.__tobiraRemember = true;
  var attempt = 0;
  var timer = setInterval(function() {
    if (attempt++ > 40) {
      clearInterval(timer);
      return;
    }
    var box = document.getElementById('rememberme');
    if (!box || box.checked) return;
    if (box.closest && box.closest('[data-testid="mfa-rememberme-checkbox"]')) return;
    box.click();
  }, 500);
})();
"""

/**
 * Shared Riot WebView login. With [accountId] it links the Riot session to an existing seed-only
 * account; with a null [accountId] it enrols a new account over the web session (enables Riot
 * Mobile MFA server-side, stores the returned seed, then links and activates it).
 */
@SuppressLint("SetJavaScriptEnabled")
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LinkSessionScreen(
    accountId: String?,
    accountLabel: String?,
    onBack: () -> Unit,
    onDone: (Boolean, String) -> Unit,
) {
    val context = LocalContext.current
    val s = LocalStrings.current
    val enrolling = accountId == null
    val debuggable = remember { (context.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0 }
    var status by remember { mutableStateOf(s.loadingPage) }
    var progress by remember { mutableIntStateOf(0) }
    var pageError by remember { mutableStateOf<String?>(null) }
    var pageLoadStartedAt by remember { mutableLongStateOf(0L) }
    var busy by remember { mutableStateOf(false) }
    var failed by remember { mutableStateOf(false) }
    var attempt by remember { mutableIntStateOf(0) }
    var webReady by remember { mutableStateOf(false) }
    var finished by remember { mutableStateOf(false) }
    var needsReplace by remember { mutableStateOf(false) }
    var replaceDeclined by remember { mutableStateOf(false) }
    var replaceExisting by remember { mutableStateOf(false) }
    val pageCsrf = remember { AtomicReference<String?>(null) }

    val webView = remember {
        WebView(context).apply {
            // WRAP_CONTENT layout params break viewport units (100vh becomes 0) on Riot's login page.
            layoutParams = android.view.ViewGroup.LayoutParams(
                android.view.ViewGroup.LayoutParams.MATCH_PARENT,
                android.view.ViewGroup.LayoutParams.MATCH_PARENT,
            )
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.javaScriptCanOpenWindowsAutomatically = true
            // Riot's login form is light; force-dark makes the panel and labels blend into the page.
            if (Build.VERSION.SDK_INT >= 33) {
                settings.isAlgorithmicDarkeningAllowed = false
            }
            settings.userAgentString = settings.userAgentString
                .replace("; wv", "")
                .replace("Version/4.0 ", "")
            CookieManager.getInstance().setAcceptCookie(true)
            CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)
            if (debuggable) WebView.setWebContentsDebuggingEnabled(true)
            webChromeClient = object : WebChromeClient() {
                override fun onProgressChanged(view: WebView?, newProgress: Int) {
                    progress = newProgress
                }

                override fun onConsoleMessage(consoleMessage: ConsoleMessage?): Boolean {
                    if (debuggable) {
                        Log.d("TobiraWeb", "[${consoleMessage?.messageLevel()}] ${consoleMessage?.message()} @ ${consoleMessage?.sourceId()}:${consoleMessage?.lineNumber()}")
                    }
                    return true
                }
            }
            webViewClient = object : WebViewClient() {
                override fun shouldInterceptRequest(
                    view: WebView?,
                    request: WebResourceRequest?,
                ): WebResourceResponse? {
                    val url = request?.url ?: return null
                    if (url.host == "account.riotgames.com") {
                        val headers = request.requestHeaders ?: emptyMap()
                        val token = headers.entries.firstOrNull { (key, _) ->
                            key.equals("csrf-token", ignoreCase = true) ||
                                key.equals("x-csrf-token", ignoreCase = true)
                        }?.value
                        if (!token.isNullOrBlank()) pageCsrf.set(token)
                    }
                    return null
                }

                override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
                    pageError = null
                    progress = 0
                    pageLoadStartedAt = SystemClock.elapsedRealtime()
                    if (debuggable) Log.d("TobiraWeb", "start $url")
                    if (!busy && !failed && !needsReplace && !replaceDeclined) status = s.loadingPage
                }

                override fun onPageFinished(view: WebView?, url: String?) {
                    if (debuggable) Log.d("TobiraWeb", "finish $url")
                    pageLoadStartedAt = 0L
                    progress = 100
                    if (!busy && !failed && !needsReplace && !replaceDeclined) {
                        status = if (enrolling) s.enrollPrompt else s.signInPrompt
                    }
                    if (url != null && url.contains("riotgames.com")) {
                        view?.evaluateJavascript(REMEMBER_JS, null)
                    }
                }

                override fun onReceivedError(
                    view: WebView?,
                    request: WebResourceRequest?,
                    error: WebResourceError?,
                ) {
                    if (request?.isForMainFrame == true) {
                        val desc = error?.description?.toString() ?: "?"
                        if (debuggable) Log.d("TobiraWeb", "error ${request.url}: ${error?.errorCode} $desc")
                        pageError = s.pageLoadFailed(desc)
                    }
                }

                override fun onReceivedHttpError(
                    view: WebView?,
                    request: WebResourceRequest?,
                    errorResponse: android.webkit.WebResourceResponse?,
                ) {
                    if (request?.isForMainFrame == true) {
                        val code = errorResponse?.statusCode
                        if (debuggable) Log.d("TobiraWeb", "http error ${request.url}: $code")
                        if (code != null && code >= 400) pageError = s.pageHttpError(code)
                    }
                }
            }
        }
    }
    val webViewRef = remember { arrayOfNulls<WebView>(1) }
    webViewRef[0] = webView
    val apiUserAgent = remember(webView) { webView.settings.userAgentString }

    fun reloadLogin() {
        if (busy || finished) return
        pageError = null
        failed = false
        needsReplace = false
        replaceDeclined = false
        replaceExisting = false
        pageCsrf.set(null)
        progress = 0
        pageLoadStartedAt = SystemClock.elapsedRealtime()
        status = s.loadingPage
        webView.stopLoading()
        webView.loadUrl("https://account.riotgames.com/")
    }

    BackHandler {
        val wv = webViewRef[0]
        if (wv != null && wv.canGoBack()) wv.goBack() else onBack()
    }

    LaunchedEffect(Unit) {
        // Always start from a clean cookie jar; stale Riot cookies break the login flow.
        runCatching { CookieManager.getInstance().removeAllCookies(null) }
        runCatching { CookieManager.getInstance().flush() }
        delay(150)
        webReady = true
        webView.loadUrl("https://account.riotgames.com/")
    }

    DisposableEffect(Unit) {
        onDispose {
            runCatching {
                CookieManager.getInstance().removeAllCookies(null)
                CookieManager.getInstance().flush()
                WebStorage.getInstance().deleteAllData()
                webViewRef[0]?.stopLoading()
                webViewRef[0]?.destroy()
            }
        }
    }

    val resumed = rememberResumed()
    LaunchedEffect(attempt, resumed) {
        if (!resumed) return@LaunchedEffect
        var lastProbe = 0L
        var transientFailures = 0
        while (isActive && !finished) {
            delay(400)
            if (needsReplace || replaceDeclined) continue
            val cm = CookieManager.getInstance()
            val accountJar = RiotApi.parseCookieHeader(cm.getCookie("https://account.riotgames.com"))
            val authJar = RiotApi.parseCookieHeader(cm.getCookie("https://auth.riotgames.com"))
            val sso = LinkedHashMap<String, String>()
            for (name in RiotApi.SSO_COOKIE_NAMES) {
                val v = authJar[name] ?: accountJar[name] ?: continue
                if (v.isNotEmpty()) sso[name] = v
            }
            fun showWaitingStatus() {
                if (busy || failed) return
                val startedAt = pageLoadStartedAt
                if (pageError == null && startedAt > 0L && SystemClock.elapsedRealtime() - startedAt > 25_000L) {
                    pageError = s.pageTooSlow
                }
                val prompt = if (enrolling) s.enrollPrompt else s.signInPrompt
                status = when {
                    pageError != null -> pageError!!
                    progress in 1..99 -> s.loadingPagePct(progress)
                    progress >= 100 -> prompt
                    else -> s.loadingPage
                }
            }
            if (sso["ssid"] == null || accountJar.isEmpty()) {
                showWaitingStatus()
                continue
            }
            if (failed) continue
            val now = SystemClock.elapsedRealtime()
            if (now - lastProbe < 1000L) continue
            lastProbe = now
            val currentUrl = webView.url.orEmpty()
            val onAccountPage = currentUrl.startsWith("https://account.riotgames.com") &&
                !currentUrl.contains("/log-in") &&
                !currentUrl.contains("/login") &&
                !currentUrl.contains("/oauth2/")
            val csrf = RiotController.fetchCsrf(accountJar, apiUserAgent)
                ?: pageCsrf.get()?.takeIf { onAccountPage }
            if (csrf == null) {
                showWaitingStatus()
                continue
            }
            busy = true
            failed = false
            pageError = null
            status = if (enrolling) s.enrollingStatus else s.linkingStatus
            val result = if (accountId == null) {
                RiotController.enrollAccount(
                    context,
                    accountJar,
                    csrf,
                    sso,
                    replaceExisting,
                    userAgent = apiUserAgent,
                )
            } else {
                RiotController.linkSession(
                    context,
                    accountId,
                    accountJar,
                    csrf,
                    sso,
                    userAgent = apiUserAgent,
                )
            }
            if (result.isSuccess) {
                finished = true
                onDone(true, result.getOrThrow())
                return@LaunchedEffect
            }
            busy = false
            val error = result.exceptionOrNull()
            if (error is RiotMobileReplaceRequiredException) {
                needsReplace = true
                status = s.replaceRiotMobilePrompt
            } else if (error is RiotAccountSessionException && transientFailures < 10) {
                transientFailures++
                pageError = null
                status = if (enrolling) s.enrollPrompt else s.signInPrompt
                delay(1000)
            } else {
                failed = true
                status = error?.message ?: s.linkFailed
            }
        }
    }

    fun declineReplace() {
        needsReplace = false
        replaceDeclined = true
        failed = true
        status = s.errRiotMobileAlreadyEnabled
    }

    Box(modifier = Modifier.fillMaxSize()) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = {
                        Column {
                            Text(
                                if (enrolling) s.linkTitleEnroll else s.linkTitleExisting,
                                style = MaterialTheme.typography.titleMedium,
                            )
                            Text(
                                accountLabel ?: s.enrollAccountLabel,
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    },
                    navigationIcon = {
                        IconButton(onClick = onBack, enabled = !busy) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = s.back)
                        }
                    },
                    actions = {
                        IconButton(onClick = { reloadLogin() }, enabled = !busy && !finished) {
                            Icon(Icons.Filled.Refresh, contentDescription = s.reload)
                        }
                    },
                    colors = TopAppBarDefaults.topAppBarColors(
                        containerColor = MaterialTheme.colorScheme.background,
                    ),
                )
            },
            containerColor = MaterialTheme.colorScheme.background,
        ) { padding ->
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(padding),
            ) {
                Text(
                    status,
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (failed) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                )
                if (busy || (progress in 1..99 && pageError == null && !failed)) {
                    LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                }
                if (failed) {
                    TextButton(
                        onClick = {
                            failed = false
                            needsReplace = false
                            replaceDeclined = false
                            attempt++
                        },
                        modifier = Modifier.padding(horizontal = 8.dp),
                    ) { Text(s.retry) }
                } else if (pageError != null) {
                    TextButton(
                        onClick = { reloadLogin() },
                        modifier = Modifier.padding(horizontal = 8.dp),
                    ) { Text(s.reloadPage) }
                }
                Spacer(Modifier.height(4.dp))
                if (webReady) {
                    AndroidView(
                        factory = { webView },
                        modifier = Modifier
                            .fillMaxWidth()
                            .weight(1f),
                    )
                } else {
                    Spacer(Modifier.weight(1f))
                }
                Text(
                    s.webFooter,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 2.dp),
                )
                MadeByFooter(modifier = Modifier.padding(bottom = 10.dp))
            }
        }
        if (needsReplace) {
            AlertDialog(
                onDismissRequest = { declineReplace() },
                title = { Text(s.replaceRiotMobileTitle) },
                text = { Text(s.replaceRiotMobileText) },
                confirmButton = {
                    TextButton(
                        onClick = {
                            needsReplace = false
                            replaceDeclined = false
                            replaceExisting = true
                            failed = false
                            pageError = null
                            attempt++
                        },
                    ) { Text(s.replaceRiotMobileConfirm) }
                },
                dismissButton = {
                    TextButton(onClick = { declineReplace() }) {
                        Text(s.cancel)
                    }
                },
            )
        }
    }
}
