package moe.mja.tobira

import android.os.Bundle
import android.view.WindowManager
import dev.rune.RuneActivity

/** Host activity that wires runtime lifecycle and camera permissions into the native bridge. */
class TobiraActivity : RuneActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        TobiraUi.attach(this)
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }

    override fun onStart() {
        TobiraUi.attach(this)
        TobiraNative.setForeground(true)
        super.onStart()
        TobiraUi.onHostStart()
    }

    override fun onStop() {
        TobiraUi.onHostStop()
        TobiraNative.setForeground(false)
        super.onStop()
    }

    override fun onDestroy() {
        TobiraUi.detach(this)
        super.onDestroy()
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        TobiraUi.onPermissionResult(requestCode, grantResults)
    }
}
