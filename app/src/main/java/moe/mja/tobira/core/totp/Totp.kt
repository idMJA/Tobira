package moe.mja.tobira.core.totp

import java.io.ByteArrayOutputStream
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

object Base32 {
    private const val ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"

    fun decode(input: String): ByteArray {
        val s = input.trim().replace(" ", "").replace("-", "").trimEnd('=').uppercase()
        require(s.isNotEmpty()) { "empty secret" }
        val out = ByteArrayOutputStream()
        var buffer = 0
        var bits = 0
        for (c in s) {
            val v = ALPHABET.indexOf(c)
            require(v >= 0) { "invalid base32 character: $c" }
            buffer = (buffer shl 5) or v
            bits += 5
            if (bits >= 8) {
                bits -= 8
                out.write((buffer shr bits) and 0xFF)
            }
        }
        return out.toByteArray()
    }

    fun isValid(input: String): Boolean = try {
        decode(input).isNotEmpty()
    } catch (e: IllegalArgumentException) {
        false
    }

    fun clean(input: String): String =
        input.trim().replace(" ", "").replace("-", "").trimEnd('=').uppercase()
}

/** Riot Mobile TOTP: HMAC-SHA256, 6 digits, 30 second period. No other variants are supported. */
object Totp {
    const val PERIOD = 30
    const val DIGITS = 6

    fun code(secretBase32: String, epochSeconds: Long): String {
        val counter = Math.floorDiv(epochSeconds, PERIOD.toLong())
        return hotp(Base32.decode(secretBase32), counter, DIGITS)
    }

    fun hotp(key: ByteArray, counter: Long, digits: Int = DIGITS): String {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(key, "HmacSHA256"))
        val msg = ByteArray(8)
        for (i in 0 until 8) {
            msg[7 - i] = ((counter ushr (i * 8)) and 0xFF).toByte()
        }
        val hash = mac.doFinal(msg)
        val offset = hash[hash.size - 1].toInt() and 0x0F
        val binary = ((hash[offset].toInt() and 0x7F) shl 24) or
            ((hash[offset + 1].toInt() and 0xFF) shl 16) or
            ((hash[offset + 2].toInt() and 0xFF) shl 8) or
            (hash[offset + 3].toInt() and 0xFF)
        var mod = 1
        repeat(digits) { mod *= 10 }
        return (binary % mod).toString().padStart(digits, '0')
    }

    fun secondsRemaining(epochSeconds: Long): Int {
        val rem = (epochSeconds % PERIOD).toInt()
        return if (rem == 0) PERIOD else PERIOD - rem
    }

    fun formatCode(code: String): String =
        if (code.length == 6) "${code.substring(0, 3)} ${code.substring(3)}" else code
}
