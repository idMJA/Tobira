package moe.mja.tobira

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Wraps local device keys with non-exportable AES-GCM keys held in Android Keystore. */
object TobiraKeystore {
    private const val KEYSTORE = "AndroidKeyStore"
    private const val TRANSFORM = "AES/GCM/NoPadding"
    private const val IV_BYTES = 12
    private const val GCM_TAG_BITS = 128

    @JvmStatic
    fun wrap(alias: String, plainBase64: String): String? = runCatching {
        val plain = Base64.decode(plainBase64, Base64.NO_WRAP)
        val cipher = Cipher.getInstance(TRANSFORM)
        cipher.init(Cipher.ENCRYPT_MODE, key(alias))
        val blob = cipher.iv + cipher.doFinal(plain)
        Base64.encodeToString(blob, Base64.NO_WRAP)
    }.getOrNull()

    @JvmStatic
    fun unwrap(alias: String, blobBase64: String): String? = unwrapExisting(alias, blobBase64)

    @JvmStatic
    fun unwrapExisting(alias: String, blobBase64: String): String? = runCatching {
        val raw = Base64.decode(blobBase64, Base64.NO_WRAP)
        if (raw.size <= IV_BYTES) return@runCatching null
        val secret = existingKey(alias) ?: return@runCatching null
        val cipher = Cipher.getInstance(TRANSFORM)
        cipher.init(
            Cipher.DECRYPT_MODE,
            secret,
            GCMParameterSpec(GCM_TAG_BITS, raw, 0, IV_BYTES),
        )
        val plain = cipher.doFinal(raw, IV_BYTES, raw.size - IV_BYTES)
        Base64.encodeToString(plain, Base64.NO_WRAP)
    }.getOrNull()

    @Synchronized
    private fun existingKey(alias: String): SecretKey? {
        val ks = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        return (ks.getEntry(alias, null) as? KeyStore.SecretKeyEntry)?.secretKey
    }

    @Synchronized
    private fun key(alias: String): SecretKey {
        existingKey(alias)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        gen.init(
            KeyGenParameterSpec.Builder(
                alias,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return gen.generateKey()
    }
}
