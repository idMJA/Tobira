package moe.mja.tobira.core.backup

import org.json.JSONObject
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec

/**
 * Backup envelope format `TOBIRA-BACKUP1`: PBKDF2-HMAC-SHA256 + AES-256-GCM.
 *
 * Envelope (plain JSON text):
 * { format, kdf, iterations, salt, iv, data }
 * The encrypted payload is the BackupPayload JSON.
 */
object BackupCrypto {
    const val FORMAT = "TOBIRA-BACKUP1"
    const val KDF = "pbkdf2-sha256"
    const val DEFAULT_ITERATIONS = 120_000
    const val MIN_ITERATIONS = 10_000
    const val MAX_ITERATIONS = 2_000_000
    const val SALT_BYTES = 16
    const val KEY_BYTES = 32
    const val PASSWORD_MIN_LENGTH = 8

    private const val IV_BYTES = 12
    private const val GCM_TAG_BITS = 128
    private const val AAD = "TOBIRA-BACKUP1"
    private const val CHECK_PLAIN = "tobira-backup-key-check"

    data class Envelope(val iterations: Int, val salt: ByteArray, val iv: ByteArray, val ciphertext: ByteArray)
    data class Sealed(val text: String, val rawKey: ByteArray, val salt: ByteArray, val iterations: Int)
    data class Opened(val plain: ByteArray, val rawKey: ByteArray, val salt: ByteArray, val iterations: Int)

    private val random = SecureRandom()

    fun randomBytes(size: Int): ByteArray = ByteArray(size).also { random.nextBytes(it) }

    fun keySpec(rawKey: ByteArray): SecretKeySpec {
        require(rawKey.size == KEY_BYTES) { "invalid key size" }
        return SecretKeySpec(rawKey, "AES")
    }

    fun deriveKey(password: String, salt: ByteArray, iterations: Int): ByteArray {
        val spec = PBEKeySpec(password.toCharArray(), salt, iterations, KEY_BYTES * 8)
        try {
            return SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(spec).encoded
        } finally {
            spec.clearPassword()
        }
    }

    fun sealNew(plain: ByteArray, password: String, iterations: Int = DEFAULT_ITERATIONS): Sealed {
        val salt = randomBytes(SALT_BYTES)
        val rawKey = deriveKey(password, salt, iterations)
        return Sealed(sealWithKey(plain, rawKey, salt, iterations), rawKey, salt, iterations)
    }

    fun sealWithKey(
        plain: ByteArray,
        rawKey: ByteArray,
        salt: ByteArray,
        iterations: Int,
    ): String {
        val iv = randomBytes(IV_BYTES)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, keySpec(rawKey), GCMParameterSpec(GCM_TAG_BITS, iv))
        cipher.updateAAD(AAD.toByteArray(Charsets.UTF_8))
        val ct = cipher.doFinal(plain)
        return JSONObject().apply {
            put("format", FORMAT)
            put("kdf", KDF)
            put("iterations", iterations)
            put("salt", b64(salt))
            put("iv", b64(iv))
            put("data", b64(ct))
        }.toString()
    }

    fun parse(text: String): Envelope? = runCatching {
        val obj = JSONObject(text.trim())
        if (obj.optString("format") != FORMAT) return null
        if (obj.optString("kdf") != KDF) return null
        val iterations = obj.optInt("iterations", 0)
        if (iterations < MIN_ITERATIONS || iterations > MAX_ITERATIONS) return null
        val salt = unb64(obj.getString("salt")) ?: return null
        val iv = unb64(obj.getString("iv")) ?: return null
        val data = unb64(obj.getString("data")) ?: return null
        if (salt.size < 8 || iv.size != IV_BYTES || data.isEmpty()) return null
        Envelope(iterations, salt, iv, data)
    }.getOrNull()

    fun openWithPassword(text: String, password: String): Opened? {
        val env = parse(text) ?: return null
        val rawKey = deriveKey(password, env.salt, env.iterations)
        val plain = decrypt(env, rawKey) ?: return null
        return Opened(plain, rawKey, env.salt, env.iterations)
    }

    fun openWithKey(text: String, rawKey: ByteArray): ByteArray? {
        val env = parse(text) ?: return null
        return decrypt(env, rawKey)
    }

    fun openWithSavedKey(text: String, rawKey: ByteArray, salt: ByteArray): ByteArray? {
        val env = parse(text) ?: return null
        if (!env.salt.contentEquals(salt)) return null
        return decrypt(env, rawKey)
    }

    private fun decrypt(env: Envelope, rawKey: ByteArray): ByteArray? = runCatching {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, keySpec(rawKey), GCMParameterSpec(GCM_TAG_BITS, env.iv))
        cipher.updateAAD(AAD.toByteArray(Charsets.UTF_8))
        cipher.doFinal(env.ciphertext)
    }.getOrNull()

    /** Encrypted verifier stored on-device so a forgotten saved key can be unlocked with the password. */
    fun makeKeyCheck(rawKey: ByteArray, salt: ByteArray, iterations: Int): String =
        sealWithKey(CHECK_PLAIN.toByteArray(Charsets.UTF_8), rawKey, salt, iterations)

    fun verifyKeyCheck(password: String, checkText: String): Opened? {
        val opened = openWithPassword(checkText, password) ?: return null
        if (!opened.plain.contentEquals(CHECK_PLAIN.toByteArray(Charsets.UTF_8))) return null
        return opened
    }

    fun sha256Hex(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        return digest.joinToString("") { "%02x".format(it) }
    }

    fun sha256Hex(text: String): String = sha256Hex(text.toByteArray(Charsets.UTF_8))

    private fun b64(bytes: ByteArray): String = Base64.getEncoder().encodeToString(bytes)

    private fun unb64(text: String): ByteArray? = runCatching { Base64.getDecoder().decode(text) }.getOrNull()
}
