package moe.mja.tobira

import android.app.Application
import moe.mja.tobira.core.backup.BackupManager
import moe.mja.tobira.core.vault.VaultStore
import moe.mja.tobira.i18n.LanguageStore
import moe.mja.tobira.ui.theme.ThemeStore

class TobiraApp : Application() {
    override fun onCreate() {
        super.onCreate()
        LanguageStore.init(this)
        ThemeStore.init(this)
        VaultStore.init(this)
        BackupManager.init(this)
    }
}
