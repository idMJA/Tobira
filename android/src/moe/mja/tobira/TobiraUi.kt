package moe.mja.tobira

import android.app.Activity
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import java.lang.ref.WeakReference

/** Main-thread hub for native login/scanner dialogs; called from Rust via JNI. */
object TobiraUi {
    const val REQUEST_CAMERA: Int = 0x7B01
    fun dp(activity: Activity, value: Float): Int =
        (value * activity.resources.displayMetrics.density + 0.5f).toInt()

    private val mainHandler = Handler(Looper.getMainLooper())
    @Volatile
    private var activityRef: WeakReference<Activity>? = null
    private var webLogin: TobiraWebLogin? = null
    private var scanner: TobiraScanner? = null

    fun attach(activity: Activity) {
        activityRef = WeakReference(activity)
    }

    fun detach(activity: Activity) {
        if (activityRef?.get() !== activity) return
        activityRef = null
        mainHandler.post {
            webLogin?.dismissFromHost()
            webLogin = null
            scanner?.dismissFromHost()
            scanner = null
        }
    }

    private fun onMain(block: (Activity) -> Unit) {
        mainHandler.post {
            val activity = activityRef?.get() ?: return@post
            if (activity.isFinishing || activity.isDestroyed) return@post
            block(activity)
        }
    }

    @JvmStatic
    fun openWebLogin(requestId: Long, configJson: String) {
        onMain { activity ->
            webLogin?.dismissFromHost()
            val login = TobiraWebLogin(activity, requestId, configJson)
            webLogin = login
            login.show()
        }
    }

    @JvmStatic
    fun closeWebLogin(requestId: Long) {
        onMain { _ ->
            if (webLogin?.requestId == requestId) {
                webLogin?.closeFromRust()
                webLogin = null
            }
        }
    }

    @JvmStatic
    fun loginBusy(requestId: Long, message: String) {
        onMain { _ ->
            if (webLogin?.requestId == requestId) webLogin?.onBusy(message)
        }
    }

    @JvmStatic
    fun loginFailed(requestId: Long, message: String) {
        onMain { _ ->
            if (webLogin?.requestId == requestId) webLogin?.onFailed(message)
        }
    }

    @JvmStatic
    fun loginNeedsReplace(requestId: Long) {
        onMain { _ ->
            if (webLogin?.requestId == requestId) webLogin?.onNeedsReplace()
        }
    }

    @JvmStatic
    fun openScanner(requestId: Long, configJson: String) {
        onMain { activity ->
            scanner?.dismissFromHost()
            val scan = TobiraScanner(activity, requestId, configJson)
            scanner = scan
            scan.show()
        }
    }

    @JvmStatic
    fun wrapDeviceKey(alias: String, plainBase64: String): String? =
        TobiraKeystore.wrap(alias, plainBase64)

    @JvmStatic
    fun unwrapDeviceKey(alias: String, blobBase64: String): String? =
        TobiraKeystore.unwrap(alias, blobBase64)

    @JvmStatic
    fun legacyVault(): String? =
        activityRef?.get()?.applicationContext?.let { TobiraLegacy.vaultPlain(it) }

    @JvmStatic
    fun legacyBackupInfo(): String? =
        activityRef?.get()?.applicationContext?.let { TobiraLegacy.backupInfo(it) }

    @JvmStatic
    fun legacyPrefs(): String? =
        activityRef?.get()?.applicationContext?.let { TobiraLegacy.prefsInfo(it) }

    @JvmStatic
    fun closeScanner(requestId: Long) {
        onMain { _ ->
            if (scanner?.requestId == requestId) {
                scanner?.closeFromRust()
                scanner = null
            }
        }
    }

    fun onPermissionResult(requestCode: Int, grantResults: IntArray) {
        if (requestCode != REQUEST_CAMERA) return
        mainHandler.post {
            val granted =
                grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED
            scanner?.onCameraPermissionResult(granted)
        }
    }

    fun onHostStart() {
        mainHandler.post {
            webLogin?.onHostResume()
            scanner?.onHostResume()
        }
    }

    fun onHostStop() {
        mainHandler.post {
            webLogin?.onHostPause()
            scanner?.onHostPause()
        }
    }

    internal fun onWebLoginClosed(login: TobiraWebLogin) {
        if (webLogin === login) webLogin = null
    }

    internal fun onScannerClosed(scan: TobiraScanner) {
        if (scanner === scan) scanner = null
    }
}
