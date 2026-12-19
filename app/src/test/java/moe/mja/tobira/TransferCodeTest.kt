package moe.mja.tobira

import moe.mja.tobira.core.totp.TransferCode
import moe.mja.tobira.core.vault.Account
import moe.mja.tobira.core.vault.RiotSession
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TransferCodeTest {
    // Fixed test vector for the TOBIRA1- format (unpadded urlsafe base64 of zlib-compressed JSON).
    private val transferCode =
        "TOBIRA1-eNqrVspLzE1VslLyTczMU9JRKk5NTQHyvJyCwyONXQJcPQK8jQMiAkjlA00qKC3NBBkFpnUNjYxNgIJFmfklnilQ65QNQRYW5ytZVQMpsOLEpGSgWHIOmJOSmqZUq6OUmJycWlwckp-dmgcULMnP1q2orFICiZdklgGdXlJUmloLAC9dPPE"

    @Test
    fun decodesTransferCode() {
        val decoded = TransferCode.decode(transferCode)
        assertNotNull(decoded)
        assertEquals("Main", decoded!!.name)
        assertEquals("JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP", decoded.secret)
        assertEquals("puuid-1234", decoded.puuid)
        assertEquals("Main#1", decoded.riotId)
        assertEquals(mapOf("ssid" to "abc", "clid" to "def"), decoded.sso)
        assertEquals("tok-xyz", decoded.accessToken)
        assertEquals(true, decoded.active)
    }

    @Test
    fun encodesTransferCodeRoundTrip() {
        val account = Account(
            id = "1",
            label = "Main",
            secret = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
            puuid = "puuid-1",
            riotId = "Main#1",
            riotMobileActive = true,
        )
        val session = RiotSession(
            accountId = "1",
            sso = mapOf("ssid" to "s1", "clid" to "c1"),
            puuid = "puuid-1",
            riotId = "Main#1",
            accessToken = "access-1",
        )
        val code = TransferCode.encode(account, session)
        assertTrue(code.startsWith("TOBIRA1-"))
        val decoded = TransferCode.decode(code)
        assertNotNull(decoded)
        assertEquals("Main", decoded!!.name)
        assertEquals(account.secret, decoded.secret)
        assertEquals("puuid-1", decoded.puuid)
        assertEquals("Main#1", decoded.riotId)
        assertEquals(mapOf("ssid" to "s1", "clid" to "c1"), decoded.sso)
        assertEquals("access-1", decoded.accessToken)
        assertEquals(true, decoded.active)
    }

    @Test
    fun rejectsInvalidTransferCodes() {
        assertNull(TransferCode.decode("TOBIRA1-"))
        assertNull(TransferCode.decode("TOBIRA1-!!!"))
        assertNull(TransferCode.decode("not-a-transfer-code"))
        assertNull(TransferCode.decode("OTHER1-" + transferCode.substringAfter('-')))
    }
}
