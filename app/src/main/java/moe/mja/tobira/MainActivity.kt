package moe.mja.tobira

import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.core.graphics.drawable.toDrawable
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import moe.mja.tobira.core.vault.VaultStore
import moe.mja.tobira.push.PushManager
import moe.mja.tobira.ui.AppRoot
import moe.mja.tobira.ui.theme.ThemeStore
import moe.mja.tobira.ui.theme.TobiraTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        VaultStore.init(this)
        ThemeStore.init(this)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        setContent {
            val oled by ThemeStore.oled.collectAsStateWithLifecycle()
            LaunchedEffect(oled) {
                window.setBackgroundDrawable(
                    (if (oled) Color.BLACK else Color.rgb(11, 16, 23)).toDrawable()
                )
            }
            TobiraTheme(oled = oled) {
                AppRoot()
            }
        }
    }

    override fun onStart() {
        super.onStart()
        PushManager.onForeground(this)
    }

    override fun onStop() {
        PushManager.onBackground()
        super.onStop()
    }
}
