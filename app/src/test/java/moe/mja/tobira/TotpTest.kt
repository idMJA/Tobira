package moe.mja.tobira

import moe.mja.tobira.core.totp.Base32
import moe.mja.tobira.core.totp.QrPayloads
import moe.mja.tobira.core.totp.Totp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TotpTest {
    private val sha1Secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"
    private val sha256Secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA"
    private val riotSeed = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP"

    @Test
    fun base32DecodesRfcSecret() {
        assertEquals("12345678901234567890", String(Base32.decode(sha1Secret)))
    }

    @Test
    fun base32AcceptsSpacesHyphensAndPadding() {
        val expected = "Hello!".toByteArray() + byteArrayOf(0xDE.toByte(), 0xAD.toByte(), 0xBE.toByte(), 0xEF.toByte())
        assertTrue(expected.contentEquals(Base32.decode("JBSWY3DP-EHPK3PXP")))
        assertTrue(Base32.isValid("jbsw y3dp ehpk 3pxp"))
        assertTrue(!Base32.isValid("not-base32-1"))
    }

    @Test
    fun rfc6238VectorsSha256() {
        val key = Base32.decode(sha256Secret)
        assertEquals("46119246", Totp.hotp(key, 59 / 30, 8))
        assertEquals("68084774", Totp.hotp(key, 1111111109 / 30, 8))
        assertEquals("91819424", Totp.hotp(key, 1234567890 / 30, 8))
    }

    @Test
    fun riotUsesSha256SixDigits() {
        assertEquals("344551", Totp.code("JBSWY3DPEHPK3PXP", 59))
        assertEquals("023015", Totp.code("JBSWY3DPEHPK3PXP", 0))
        assertEquals("730792", Totp.code("JBSWY3DPEHPK3PXP", 60))
        assertEquals("344 551", Totp.formatCode("344551"))
    }

    @Test
    fun riotMobileSeedIsSixtyFourCharsSha256() {
        assertEquals(64, riotSeed.length)
        assertEquals("629769", Totp.code(riotSeed, 59))
        assertEquals("542462", Totp.code(riotSeed, 1700000000))
    }

    @Test
    fun countdownMath() {
        assertEquals(1, Totp.secondsRemaining(59))
        assertEquals(30, Totp.secondsRemaining(60))
        assertEquals(20, Totp.secondsRemaining(70))
    }

    @Test
    fun parsesRiotMobileEnrolmentUrl() {
        val payload = QrPayloads.parseSeed(
            "https://qrlogin.riotgames.com/riotmobile/?seed=jbsw-y3dp-ehpk-3pxp"
        )
        assertNotNull(payload)
        assertEquals("JBSWY3DPEHPK3PXP", payload!!.secret)
        assertNull(payload.label)
        assertNotNull(
            QrPayloads.parseSeed("https://stage.qrlogin.riotgames.com/riotmobile?seed=JBSWY3DPEHPK3PXP")
        )
    }

    @Test
    fun acceptsBareRiotMobileSeed() {
        val payload = QrPayloads.parseSeed("jbsw y3dp ehpk 3pxp")
        assertNotNull(payload)
        assertEquals("JBSWY3DPEHPK3PXP", payload!!.secret)
    }

    @Test
    fun rejectsAuthenticatorAppQr() {
        val otpauth = "otpauth://totp/Riot%20Games:Player?secret=JBSWY3DPEHPK3PXP&issuer=Riot%20Games&algorithm=SHA256&digits=6&period=30"
        assertTrue(QrPayloads.isAuthenticatorQr(otpauth))
        assertNull(QrPayloads.parseSeed(otpauth))
        assertNull(QrPayloads.parseSeed("otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP"))
    }

    @Test
    fun rejectsNonRiotQrPayloads() {
        assertNull(QrPayloads.parseSeed("https://account.riotgames.com/mfa/seed?seed=JBSWY3DPEHPK3PXP"))
        assertNull(QrPayloads.parseSeed("https://example.com/riotmobile/?seed=JBSWY3DPEHPK3PXP"))
        assertNull(QrPayloads.parseSeed("https://qrlogin.riotgames.com/riotmobile/?locationId=abc"))
        assertNull(QrPayloads.parseSeed("https://qrlogin.riotgames.com/riotmobile/?friendCode=abc"))
        assertNull(QrPayloads.parseSeed("hello"))
        assertFalse(QrPayloads.isAuthenticatorQr("https://qrlogin.riotgames.com/riotmobile/?seed=JBSWY3DPEHPK3PXP"))
    }

    @Test
    fun parsesSignInPayloads() {
        assertEquals(
            "abc-123" to "ap",
            QrPayloads.parseSignIn("https://qrlogin.riotgames.com/?suuid=abc-123&cluster=ap"),
        )
        assertEquals("abc-123" to "eu", QrPayloads.parseSignIn("abc-123:eu"))
        assertNull(QrPayloads.parseSignIn("https://example.com/"))
        assertNull(QrPayloads.parseSignIn("plain-text"))
    }
}
