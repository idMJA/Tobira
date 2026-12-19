package moe.mja.tobira.push

import java.util.Base64
import java.io.ByteArrayOutputStream
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.SecureRandom
import java.security.spec.ECGenParameterSpec
import java.security.spec.PKCS8EncodedKeySpec
import java.security.spec.X509EncodedKeySpec
import javax.crypto.Cipher
import javax.crypto.KeyAgreement
import javax.crypto.Mac
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/** Web Push "aesgcm" decryption (RFC 8291 legacy encoding), as used by FCM data messages. */
object WebPushCrypto {
    data class Keys(val publicKey: String, val privateKey: String, val authSecret: String)

    private val SPKI_P256_PREFIX = byteArrayOf(
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2A, 0x86.toByte(), 0x48, 0xCE.toByte(), 0x3D, 0x02, 0x01,
        0x06, 0x08, 0x2A, 0x86.toByte(), 0x48, 0xCE.toByte(), 0x3D, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    )

    fun b64urlEncode(bytes: ByteArray): String =
        Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)

    fun b64urlDecode(text: String): ByteArray =
        Base64.getUrlDecoder().decode(text)

    fun generateKeys(): Keys {
        val kpg = KeyPairGenerator.getInstance("EC")
        kpg.initialize(ECGenParameterSpec("secp256r1"))
        val kp = kpg.generateKeyPair()
        val pubEncoded = kp.public.encoded
        val rawPublic = pubEncoded.copyOfRange(pubEncoded.size - 65, pubEncoded.size)
        val secret = ByteArray(16).also { SecureRandom().nextBytes(it) }
        return Keys(b64urlEncode(rawPublic), b64urlEncode(kp.private.encoded), b64urlEncode(secret))
    }

    /** Extracts a parameter from a Web Push header like `dh=...; p256ecdsa=...` or `salt=...`. */
    fun headerParam(header: String?, name: String): String? {
        if (header == null) return null
        for (part in header.split(';', ',')) {
            val idx = part.indexOf('=')
            if (idx <= 0) continue
            if (part.substring(0, idx).trim().equals(name, ignoreCase = true)) {
                return part.substring(idx + 1).trim().trim('"')
            }
        }
        return null
    }

    fun decrypt(keys: Keys, cryptoKeyHeader: String, encryptionHeader: String, rawData: ByteArray): ByteArray {
        val dh = b64urlDecode(headerParam(cryptoKeyHeader, "dh") ?: error("crypto-key missing dh"))
        val salt = b64urlDecode(headerParam(encryptionHeader, "salt") ?: error("encryption missing salt"))
        val authSecret = b64urlDecode(keys.authSecret)
        val ourPublic = b64urlDecode(keys.publicKey)
        require(dh.size == 65 && ourPublic.size == 65) { "invalid EC public key" }

        val privateKey = KeyFactory.getInstance("EC")
            .generatePrivate(PKCS8EncodedKeySpec(b64urlDecode(keys.privateKey)))
        val remotePublic = KeyFactory.getInstance("EC")
            .generatePublic(X509EncodedKeySpec(SPKI_P256_PREFIX + dh))

        val agreement = KeyAgreement.getInstance("ECDH")
        agreement.init(privateKey)
        agreement.doPhase(remotePublic, true)
        val shared = agreement.generateSecret()

        val context = ByteArrayOutputStream().apply {
            write("P-256\u0000".toByteArray(Charsets.US_ASCII))
            write(byteArrayOf((ourPublic.size shr 8).toByte(), (ourPublic.size and 0xFF).toByte()))
            write(ourPublic)
            write(byteArrayOf((dh.size shr 8).toByte(), (dh.size and 0xFF).toByte()))
            write(dh)
        }.toByteArray()

        val ikm = hkdf(shared, authSecret, "Content-Encoding: auth\u0000".toByteArray(Charsets.US_ASCII), 32)
        val key = hkdf(ikm, salt, "Content-Encoding: aesgcm\u0000".toByteArray(Charsets.US_ASCII) + context, 16)
        val nonce = hkdf(ikm, salt, "Content-Encoding: nonce\u0000".toByteArray(Charsets.US_ASCII) + context, 12)

        val chunkSize = 4096 + 16
        require(rawData.isNotEmpty() && rawData.size % chunkSize != 0) { "truncated payload" }
        val out = ByteArrayOutputStream()
        var counter = 0L
        var offset = 0
        while (offset < rawData.size) {
            val len = minOf(chunkSize, rawData.size - offset)
            val record = rawData.copyOfRange(offset, offset + len)
            val iv = iv(nonce, counter)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(
                Cipher.DECRYPT_MODE,
                SecretKeySpec(key, "AES"),
                GCMParameterSpec(128, iv),
            )
            val plain = cipher.doFinal(record)
            // Legacy aesgcm record: 2-byte big-endian pad length, then zero padding, then data.
            require(plain.size >= 2) { "invalid padding" }
            val pad = ((plain[0].toInt() and 0xFF) shl 8) or (plain[1].toInt() and 0xFF)
            require(2 + pad <= plain.size) { "invalid padding" }
            for (i in 2 until 2 + pad) require(plain[i].toInt() == 0) { "invalid padding" }
            out.write(plain, 2 + pad, plain.size - 2 - pad)
            offset += len
            counter++
        }
        return out.toByteArray()
    }

    private fun iv(nonce: ByteArray, counter: Long): ByteArray {
        if (counter == 0L) return nonce
        var mask = 0L
        for (i in 4 until 12) mask = (mask shl 8) or (nonce[i].toLong() and 0xFF)
        val mixed = mask xor counter
        return nonce.copyOf().also {
            for (i in 0 until 8) it[4 + i] = ((mixed ushr (56 - i * 8)) and 0xFF).toByte()
        }
    }

    private fun hkdf(ikm: ByteArray, salt: ByteArray, info: ByteArray, length: Int): ByteArray {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(salt, "HmacSHA256"))
        val prk = mac.doFinal(ikm)
        val out = ByteArrayOutputStream()
        var t = ByteArray(0)
        var counter = 1
        while (out.size() < length) {
            mac.init(SecretKeySpec(prk, "HmacSHA256"))
            mac.update(t)
            mac.update(info)
            mac.update(counter.toByte())
            t = mac.doFinal()
            out.write(t)
            counter++
        }
        return out.toByteArray().copyOf(length)
    }
}
