package moe.mja.tobira

import moe.mja.tobira.core.riot.RiotParsing
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RiotParsingTest {
    @Test
    fun readsCsrfMetaTagInEitherAttributeOrder() {
        val nameFirst = """
            <html><head><meta name="csrf-token" content="abc_DEF-123"></head></html>
        """.trimIndent()
        val contentFirst = """
            <html><head><meta content='xyz-789' name='csrf-token'></head></html>
        """.trimIndent()
        assertEquals("abc_DEF-123", RiotParsing.parseCsrfToken(nameFirst))
        assertEquals("xyz-789", RiotParsing.parseCsrfToken(contentFirst))
        assertNull(RiotParsing.parseCsrfToken("<html><head></head></html>"))
    }

    @Test
    fun extractsRiotErrorCode() {
        assertEquals(
            "invalid_csrf_token",
            RiotParsing.errorCode("""{"httpStatus":403,"errorCode":"invalid_csrf_token"}"""),
        )
        assertNull(RiotParsing.errorCode("""{"httpStatus":403}"""))
        assertNull(RiotParsing.errorCode("not json"))
    }

    @Test
    fun parsesFactorArrayAndWrapper() {
        val array = """
            [
              {"factor":"email","status":"enabled"},
              {"factor":"riotmobile","status":"enabled"},
              {"factor":"thirdparty","status":"disabled"}
            ]
        """.trimIndent()
        val fromArray = RiotParsing.parseFactors(array)!!
        assertTrue(fromArray.emailEnabled)
        assertTrue(fromArray.riotMobileEnabled)
        assertFalse(fromArray.thirdPartyEnabled)

        val wrapper = """
            {"factors":[
              {"factor":"email","status":"enabled"},
              {"factor":"riotmobile","status":"disabled"},
              {"factor":"thirdparty","status":"enabled"}
            ]}
        """.trimIndent()
        val fromWrapper = RiotParsing.parseFactors(wrapper)!!
        assertTrue(fromWrapper.emailEnabled)
        assertFalse(fromWrapper.riotMobileEnabled)
        assertTrue(fromWrapper.thirdPartyEnabled)
        assertNull(RiotParsing.parseFactors("not json"))
    }

    @Test
    fun verifyAcceptsOnlyConfirmedSuccessResponses() {
        assertTrue(RiotParsing.verifyAccepted(200, ""))
        assertTrue(RiotParsing.verifyAccepted(200, """{"verified":true}"""))
        assertTrue(RiotParsing.verifyAccepted(204, ""))
        assertFalse(RiotParsing.verifyAccepted(200, """{"verified":false}"""))
        assertFalse(RiotParsing.verifyAccepted(200, """{"success":false}"""))
        assertFalse(RiotParsing.verifyAccepted(200, """{"error":"bad_code"}"""))
        assertFalse(RiotParsing.verifyAccepted(200, """{"status":"error"}"""))
        assertFalse(RiotParsing.verifyAccepted(400, """{"verified":true}"""))
        assertFalse(RiotParsing.verifyAccepted(409, ""))
    }
}
