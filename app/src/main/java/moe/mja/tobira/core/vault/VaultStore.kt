package moe.mja.tobira.core.vault

import android.app.Application
import android.content.Context
import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.io.File

object VaultStore {
    private const val TAG = "TobiraVault"
    private lateinit var app: Application

    private val _data = MutableStateFlow(VaultData())
    val data: StateFlow<VaultData> = _data.asStateFlow()

    private val _revision = MutableStateFlow(0L)
    val revision: StateFlow<Long> = _revision.asStateFlow()

    @Volatile
    private var initialized = false

    @Synchronized
    fun init(context: Context) {
        if (initialized) return
        app = context.applicationContext as Application
        _data.value = loadFromDisk()
        initialized = true
    }

    private fun vaultFile() = File(app.filesDir, "vault.bin")

    private fun loadFromDisk(): VaultData {
        val f = vaultFile()
        if (!f.exists()) return VaultData()
        return try {
            VaultJson.decode(VaultCrypto.decrypt(f.readText()))
        } catch (e: Exception) {
            Log.e(TAG, "failed to read vault", e)
            VaultData()
        }
    }

    @Synchronized
    fun update(transform: (VaultData) -> VaultData): VaultData {
        init(app)
        val next = transform(_data.value)
        persist(next)
        _data.value = next
        _revision.value = _revision.value + 1
        return next
    }

    private fun persist(d: VaultData) {
        val tmp = File(app.filesDir, "vault.tmp")
        tmp.writeText(VaultCrypto.encrypt(VaultJson.encode(d)))
        if (!tmp.renameTo(vaultFile())) {
            vaultFile().writeText(tmp.readText())
            tmp.delete()
        }
    }
}
