package moe.mja.tobira

import moe.mja.tobira.i18n.AppLang
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AppLangTest {
    @Test
    fun fromStoredAcceptsLocaleCodesEnumNamesAndLegacyShortCodes() {
        assertEquals(AppLang.EN_US, AppLang.fromStored("en_US"))
        assertEquals(AppLang.EN_US, AppLang.fromStored("EN_US"))
        assertEquals(AppLang.EN_US, AppLang.fromStored("EN"))
        assertEquals(AppLang.ID_ID, AppLang.fromStored("id_ID"))
        assertEquals(AppLang.ID_ID, AppLang.fromStored("ID_ID"))
        assertEquals(AppLang.ID_ID, AppLang.fromStored("ID"))
        assertNull(AppLang.fromStored(null))
        assertNull(AppLang.fromStored(""))
        assertNull(AppLang.fromStored("fr_FR"))
    }
}
