package moe.mja.tobira

import moe.mja.tobira.push.WebPushCrypto
import org.junit.Assert.assertEquals
import org.junit.Assert.assertArrayEquals
import org.junit.Test

class WebPushCryptoTest {
    // Test vector produced with Python http_ece 1.2.3, version="aesgcm".
    private val receiverPublic = "BMDKvsA6U2XHifktkb_ZZpdEmwRXAzGMrojDQBOgthQH6GoQrKhINgPJwn2j5Gbytf-rpOCNsPLWw7AAZN17TLo"
    private val receiverPrivate = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgTwmxOPO9H109Tb0CNyJFZxENd94mKG2GzW4J1MLPJrKhRANCAATAyr7AOlNlx4n5LZG_2WaXRJsEVwMxjK6Iw0AToLYUB-hqEKyoSDYDycJ9o-Rm8rX_q6TgjbDy1sOwAGTde0y6"
    private val authSecret = "AAECAwQFBgcICQoLDA0ODw"
    private val salt = "EBESExQVFhcYGRobHB0eHw"
    private val senderDh = "BCuv0gn0k7f5Q3FXNNVcUUgGlEgkIBnkPQLGjYjMozRlUBS0R35XUK_ICa_tMgGBcSkjiANi5JyObVzkZWfUrkk"
    private val ciphertext =
        "MbZlDhokJaXlDYo40QksZWamcRu7yFEwHmzdxFFGhogCWIqS4SlJhXyNPisM-GjggDdJdN5mgWQ2cCx5s71YSTlmadeEe7u2OiYWOe12uZmLgzn6O44B_Wv1sA-5DyJ0S7Ak5i2QQdnCZVo_jxky_prClHIPcyENVhRYCmRp64s2f36NJeRGHBUZMfLOY7h3qMgzLOT6ujIH35UYIlilWHiZwle3JFMUOpgVg6v51D0PsJyu26Mri-iRUUCSWA_s3ppKg8D0miGh_UnADf1GXiu4FIa0QDC7kGhptj_t5utFVg"
    private val plaintext =
        """{"suuid": "SUUID-1", "cluster": "ap", "puuid": "PUUID-1", "attempted_at": 1700000000000, "riot_id_game_name": "Player", "riot_id_tag_line": "TAG", "geolocation_latitude": -6.2, "geolocation_longitude": 106.8}"""

    @Test
    fun decryptsLegacyAesGcmPushPayload() {
        val keys = WebPushCrypto.Keys(receiverPublic, receiverPrivate, authSecret)
        val out = WebPushCrypto.decrypt(
            keys,
            cryptoKeyHeader = "dh=$senderDh; p256ecdsa=ignored",
            encryptionHeader = "salt=$salt",
            rawData = WebPushCrypto.b64urlDecode(ciphertext),
        )
        assertEquals(plaintext, String(out, Charsets.UTF_8))
    }

    @Test
    fun headerParamHandlesListsQuotesAndOrder() {
        assertEquals("abc", WebPushCrypto.headerParam("p256ecdsa=\"x\"; dh=abc", "dh"))
        assertEquals("s", WebPushCrypto.headerParam("keyid=p256dh; salt=s", "salt"))
        assertEquals(null, WebPushCrypto.headerParam("keyid=p256dh", "dh"))
    }

    @Test
    fun generatedKeysRoundTripShape() {
        val keys = WebPushCrypto.generateKeys()
        assertArrayEquals(
            byteArrayOf(0x04),
            WebPushCrypto.b64urlDecode(keys.publicKey).copyOfRange(0, 1),
        )
        assertEquals(65, WebPushCrypto.b64urlDecode(keys.publicKey).size)
        assertEquals(16, WebPushCrypto.b64urlDecode(keys.authSecret).size)
    }
}
