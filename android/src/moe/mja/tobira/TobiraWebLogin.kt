package moe.mja.tobira

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.graphics.Bitmap
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import org.json.JSONObject
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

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

private val SSO_COOKIE_NAMES = arrayOf("ssid", "clid", "csid", "tdid", "sub", "ccid", "asid")

/** Framework-only Riot WebView login dialog driven by the Rust auth job. */
class TobiraWebLogin(
    private val activity: Activity,
    val requestId: Long,
    configJson: String,
) {
    private val cfg = JSONObject(configJson)
    private val enrolling = cfg.optBoolean("enrolling", false)
    private val debuggable =
        (activity.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0

    private val mainHandler = Handler(Looper.getMainLooper())
    private val closed = AtomicBoolean(false)
    private val pageCsrf = AtomicReference<String?>(null)

    private var dialog: BackDialog? = null
    private var replaceDialog: AlertDialog? = null
    private var statusView: TextView? = null
    private var progressBar: ProgressBar? = null
    private var retryButton: TextView? = null
    private var reloadPageButton: TextView? = null
    private var backButton: TextView? = null
    private var reloadButton: TextView? = null
    private var webContainer: FrameLayout? = null
    private var webView: WebView? = null
    private var apiUserAgent: String = ""
    private var webReady = false

    private var status: String = cfg.optString("loadingPage")
    private var progress = 0
    private var pageError: String? = null
    private var pageLoadStartedAt = 0L
    private var busy = false
    private var failed = false
    private var finished = false
    private var needsReplace = false
    private var replaceDeclined = false
    private var replaceExisting = false
    private var lastProbeAt = 0L

    private val pollRunnable = object : Runnable {
        override fun run() {
            if (closed.get()) return
            pollTick()
            if (!closed.get()) mainHandler.postDelayed(this, 400L)
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    fun show() {
        buildUi()
        val dlg = BackDialog(activity)
        dlg.onBack = { handleHardwareBack() }
        prepareFullscreenDialog(dlg, TColors.canvas)
        dlg.setContentView(buildRoot())
        dlg.setOnShowListener {
            dlg.window?.setLayout(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }
        dialog = dlg
        dlg.show()
        refreshUi()

        // Always start from a clean cookie jar; stale Riot cookies break the login flow.
        runCatching { CookieManager.getInstance().removeAllCookies(null) }
        runCatching { CookieManager.getInstance().flush() }
        mainHandler.postDelayed({
            if (closed.get()) return@postDelayed
            val wv = webView ?: return@postDelayed
            webReady = true
            webContainer?.addView(
                wv,
                FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT,
                ),
            )
            wv.loadUrl("https://account.riotgames.com/")
        }, 150L)
        mainHandler.postDelayed(pollRunnable, 400L)
    }

    fun closeFromRust() {
        finished = true
        dismissInternal(notifyRust = false)
    }

    fun dismissFromHost() {
        dismissInternal(notifyRust = false)
    }

    fun onBusy(message: String) {
        if (closed.get()) return
        busy = true
        failed = false
        pageError = null
        status = message
        refreshUi()
    }

    fun onFailed(message: String) {
        if (closed.get()) return
        busy = false
        failed = true
        status = message
        refreshUi()
    }

    fun onNeedsReplace() {
        if (closed.get()) return
        busy = false
        needsReplace = true
        status = cfg.optString("replacePrompt")
        refreshUi()
        showReplaceDialog()
    }

    fun onHostPause() {
        webView?.onPause()
    }

    fun onHostResume() {
        webView?.onResume()
    }

    private fun label(key: String, fallback: String = ""): String {
        val value = cfg.optString(key)
        return if (value.isEmpty()) fallback else value
    }

    private fun buildUi() {
        val wv = WebView(activity)
        wv.layoutParams = ViewGroup.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
        )
        wv.setBackgroundColor(TColors.canvas)
        val settings = wv.settings
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        settings.javaScriptCanOpenWindowsAutomatically = true
        if (Build.VERSION.SDK_INT >= 33) {
            settings.isAlgorithmicDarkeningAllowed = false
        }
        settings.userAgentString = settings.userAgentString
            .replace("; wv", "")
            .replace("Version/4.0 ", "")
        apiUserAgent = settings.userAgentString
        CookieManager.getInstance().setAcceptCookie(true)
        CookieManager.getInstance().setAcceptThirdPartyCookies(wv, true)
        if (debuggable) WebView.setWebContentsDebuggingEnabled(true)
        wv.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                progress = newProgress
                if (closed.get()) return
                if (!busy && !failed && !needsReplace && !replaceDeclined) {
                    updateWaitingStatus()
                } else {
                    refreshUi()
                }
            }

            override fun onConsoleMessage(consoleMessage: ConsoleMessage?): Boolean {
                if (debuggable) {
                    Log.d(
                        "TobiraWeb",
                        "[${consoleMessage?.messageLevel()}] ${consoleMessage?.message()} @ " +
                            "${consoleMessage?.sourceId()}:${consoleMessage?.lineNumber()}",
                    )
                }
                return true
            }
        }
        wv.webViewClient = object : WebViewClient() {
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
                if (!busy && !failed && !needsReplace && !replaceDeclined) {
                    updateWaitingStatus()
                } else {
                    refreshUi()
                }
            }

            override fun onPageFinished(view: WebView?, url: String?) {
                if (debuggable) Log.d("TobiraWeb", "finish $url")
                pageLoadStartedAt = 0L
                progress = 100
                if (!busy && !failed && !needsReplace && !replaceDeclined) {
                    updateWaitingStatus()
                } else {
                    refreshUi()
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
                    if (debuggable) {
                        Log.d("TobiraWeb", "error ${request.url}: ${error?.errorCode} $desc")
                    }
                    pageError = String.format(Locale.US, label("pageLoadFailed"), desc)
                    if (!busy && !failed && !needsReplace && !replaceDeclined) {
                        updateWaitingStatus()
                    } else {
                        refreshUi()
                    }
                }
            }

            override fun onReceivedHttpError(
                view: WebView?,
                request: WebResourceRequest?,
                errorResponse: WebResourceResponse?,
            ) {
                if (request?.isForMainFrame == true) {
                    val code = errorResponse?.statusCode
                    if (debuggable) {
                        Log.d("TobiraWeb", "http error ${request.url}: $code")
                    }
                    if (code != null && code >= 400) {
                        pageError = String.format(Locale.US, label("pageHttpError"), code)
                        if (!busy && !failed && !needsReplace && !replaceDeclined) {
                            updateWaitingStatus()
                        } else {
                            refreshUi()
                        }
                    }
                }
            }
        }
        webView = wv
    }

    private fun buildRoot(): View {
        val root = LinearLayout(activity)
        root.orientation = LinearLayout.VERTICAL
        root.setBackgroundColor(TColors.canvas)
        root.layoutParams = ViewGroup.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
        )

        val topBar = LinearLayout(activity)
        topBar.orientation = LinearLayout.HORIZONTAL
        topBar.gravity = Gravity.CENTER_VERTICAL
        topBar.setPadding(activity.dp(8f), activity.dp(6f), activity.dp(8f), activity.dp(6f))

        backButton = activity.label("←", 22f, TColors.text).apply {
            gravity = Gravity.CENTER
            contentDescription = label("back")
            setOnClickListener { onBackIcon() }
            layoutParams = LinearLayout.LayoutParams(activity.dp(44f), activity.dp(44f))
        }
        topBar.addView(backButton)

        val titleCol = LinearLayout(activity)
        titleCol.orientation = LinearLayout.VERTICAL
        titleCol.setPadding(activity.dp(4f), 0, activity.dp(4f), 0)
        titleCol.layoutParams = LinearLayout.LayoutParams(
            0,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            1f,
        )
        titleCol.addView(activity.label(label("title"), 16f, TColors.text, bold = true))
        titleCol.addView(activity.label(label("subtitle"), 12f, TColors.secondary))
        topBar.addView(titleCol)

        reloadButton = activity.label("⟳", 22f, TColors.text).apply {
            gravity = Gravity.CENTER
            contentDescription = label("reload")
            setOnClickListener { reloadLogin() }
            layoutParams = LinearLayout.LayoutParams(activity.dp(44f), activity.dp(44f))
        }
        topBar.addView(reloadButton)
        root.addView(topBar)

        statusView = activity.label(status, 14f, TColors.secondary).apply {
            setPadding(activity.dp(16f), activity.dp(6f), activity.dp(16f), activity.dp(8f))
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            )
        }
        root.addView(statusView)

        progressBar = ProgressBar(
            activity,
            null,
            android.R.attr.progressBarStyleHorizontal,
        ).apply {
            max = 100
            isIndeterminate = true
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                activity.dp(4f),
            )
            visibility = View.GONE
        }
        root.addView(progressBar)

        val actionRow = LinearLayout(activity)
        actionRow.orientation = LinearLayout.HORIZONTAL
        actionRow.setPadding(activity.dp(8f), 0, activity.dp(8f), 0)
        retryButton = activity.label(label("retry"), 13f, TColors.accent, bold = true).apply {
            setPadding(activity.dp(10f), activity.dp(12f), activity.dp(10f), activity.dp(8f))
            setOnClickListener { retryLogin() }
            visibility = View.GONE
        }
        actionRow.addView(retryButton)
        reloadPageButton = activity.label(label("reloadPage"), 13f, TColors.accent, bold = true).apply {
            setPadding(activity.dp(10f), activity.dp(12f), activity.dp(10f), activity.dp(8f))
            setOnClickListener { reloadLogin() }
            visibility = View.GONE
        }
        actionRow.addView(reloadPageButton)
        root.addView(actionRow)

        val spacer = View(activity)
        spacer.layoutParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            activity.dp(4f),
        )
        root.addView(spacer)

        val container = FrameLayout(activity)
        container.layoutParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            0,
            1f,
        )
        webContainer = container
        root.addView(container)

        root.addView(
            activity.label(label("webFooter"), 12f, TColors.secondary).apply {
                setPadding(activity.dp(16f), activity.dp(12f), activity.dp(16f), activity.dp(2f))
            },
        )
        val footer = activity.madeByFooter()
        footer.setPadding(0, 0, 0, activity.dp(10f))
        root.addView(footer)

        applyContentInsets(root) { _, _ -> }
        return root
    }

    private fun updateWaitingStatus() {
        if (busy || failed) return
        val started = pageLoadStartedAt
        if (pageError == null && started > 0L &&
            SystemClock.elapsedRealtime() - started > 25_000L
        ) {
            pageError = label("pageTooSlow")
        }
        val prompt = if (enrolling) label("enrollPrompt") else label("signInPrompt")
        val next = when {
            pageError != null -> pageError!!
            progress in 1..99 -> String.format(Locale.US, label("loadingPagePct"), progress)
            progress >= 100 -> prompt
            else -> label("loadingPage")
        }
        status = next
        refreshUi()
    }

    private fun refreshUi() {
        statusView?.let { view ->
            view.text = status
            view.setTextColor(if (failed) TColors.danger else TColors.secondary)
        }
        progressBar?.let { bar ->
            if (busy) {
                bar.visibility = View.VISIBLE
                bar.isIndeterminate = true
            } else if (progress in 1..99 && pageError == null && !failed) {
                bar.visibility = View.VISIBLE
                bar.isIndeterminate = false
                bar.progress = progress
            } else {
                bar.visibility = View.GONE
            }
        }
        retryButton?.visibility = if (failed) View.VISIBLE else View.GONE
        reloadPageButton?.visibility =
            if (!failed && pageError != null) View.VISIBLE else View.GONE
        backButton?.let { button ->
            button.isEnabled = !busy
            button.alpha = if (busy) 0.4f else 1f
        }
        reloadButton?.let { button ->
            button.isEnabled = !busy && !finished
            button.alpha = if (!busy && !finished) 1f else 0.4f
        }
    }

    private fun parseCookieHeader(header: String?): LinkedHashMap<String, String> {
        val out = LinkedHashMap<String, String>()
        if (header.isNullOrBlank()) return out
        for (part in header.split(';')) {
            val idx = part.indexOf('=')
            if (idx <= 0) continue
            val name = part.substring(0, idx).trim()
            val value = part.substring(idx + 1).trim()
            if (name.isNotEmpty()) out[name] = value
        }
        return out
    }

    private fun jsonObject(map: Map<String, String>): JSONObject {
        val obj = JSONObject()
        for ((k, v) in map) obj.put(k, v)
        return obj
    }

    private fun pollTick() {
        if (finished || needsReplace || replaceDeclined || busy || failed) return
        updateWaitingStatus()
        val cm = CookieManager.getInstance()
        val accountJar = parseCookieHeader(cm.getCookie("https://account.riotgames.com"))
        val authJar = parseCookieHeader(cm.getCookie("https://auth.riotgames.com"))
        val sso = LinkedHashMap<String, String>()
        for (name in SSO_COOKIE_NAMES) {
            val value = authJar[name] ?: accountJar[name] ?: continue
            if (value.isNotEmpty()) sso[name] = value
        }
        if (sso["ssid"] == null || accountJar.isEmpty()) return
        val now = SystemClock.elapsedRealtime()
        if (now - lastProbeAt < 1000L) return
        lastProbeAt = now
        val currentUrl = webView?.url.orEmpty()
        val onAccountPage = currentUrl.startsWith("https://account.riotgames.com") &&
            !currentUrl.contains("/log-in") &&
            !currentUrl.contains("/login") &&
            !currentUrl.contains("/oauth2/")
        // Empty CSRF tells Rust to resolve one from the account cookies (or `a12l-csrf-prod`).
        val csrf = pageCsrf.get()?.takeIf { onAccountPage }.orEmpty()
        submitLogin(
            jsonObject(accountJar).toString(),
            jsonObject(sso).toString(),
            csrf,
            apiUserAgent,
            replaceExisting,
        )
    }

    private fun submitLogin(
        accountJson: String,
        ssoJson: String,
        csrf: String,
        userAgent: String,
        replace: Boolean,
    ) {
        if (closed.get() || busy || failed || needsReplace || replaceDeclined || finished) return
        busy = true
        failed = false
        pageError = null
        status = if (enrolling) label("enrollingStatus") else label("linkingStatus")
        refreshUi()
        TobiraNative.onLoginReady(requestId, accountJson, ssoJson, csrf, userAgent, replace)
    }

    private fun retryLogin() {
        if (busy || finished) return
        failed = false
        needsReplace = false
        replaceDeclined = false
        lastProbeAt = 0L
        updateWaitingStatus()
    }

    private fun reloadLogin() {
        if (busy || finished || closed.get()) return
        pageError = null
        failed = false
        needsReplace = false
        replaceDeclined = false
        replaceExisting = false
        pageCsrf.set(null)
        progress = 0
        pageLoadStartedAt = SystemClock.elapsedRealtime()
        status = label("loadingPage")
        val wv = webView ?: return
        wv.stopLoading()
        wv.loadUrl("https://account.riotgames.com/")
        refreshUi()
    }

    private fun showReplaceDialog() {
        if (closed.get()) return
        replaceDialog?.dismiss()
        val builder = AlertDialog.Builder(activity)
        builder.setTitle(label("replaceTitle"))
        builder.setMessage(label("replaceText"))
        builder.setPositiveButton(label("replaceConfirm")) { _, _ -> confirmReplace() }
        builder.setNegativeButton(label("cancel")) { _, _ -> declineReplace() }
        builder.setOnCancelListener { declineReplace() }
        val alert = builder.create()
        alert.setCanceledOnTouchOutside(false)
        replaceDialog = alert
        alert.show()
        alert.window?.addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE)
    }

    private fun confirmReplace() {
        needsReplace = false
        replaceDeclined = false
        replaceExisting = true
        failed = false
        pageError = null
        lastProbeAt = 0L
        updateWaitingStatus()
    }

    private fun declineReplace() {
        needsReplace = false
        replaceDeclined = true
        failed = true
        status = label("errAlreadyEnabled")
        replaceDialog = null
        refreshUi()
    }

    private fun onBackIcon() {
        if (busy || finished || closed.get()) return
        userClose()
    }

    private fun handleHardwareBack() {
        if (busy || finished || closed.get()) return
        val wv = webView
        if (wv != null && wv.canGoBack()) {
            wv.goBack()
            return
        }
        userClose()
    }

    private fun userClose() {
        dismissInternal(notifyRust = true)
    }

    private fun dismissInternal(notifyRust: Boolean) {
        if (!closed.compareAndSet(false, true)) return
        mainHandler.removeCallbacksAndMessages(null)
        replaceDialog?.dismiss()
        replaceDialog = null
        val wv = webView
        runCatching {
            CookieManager.getInstance().removeAllCookies(null)
            CookieManager.getInstance().flush()
            WebStorage.getInstance().deleteAllData()
            wv?.stopLoading()
            wv?.destroy()
        }
        webView = null
        dialog?.dismiss()
        dialog = null
        TobiraUi.onWebLoginClosed(this)
        if (notifyRust) TobiraNative.onLoginClosed(requestId)
    }
}
