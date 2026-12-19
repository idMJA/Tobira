package moe.mja.tobira

import moe.mja.tobira.core.backup.BackupContent
import moe.mja.tobira.core.backup.BackupCrypto
import moe.mja.tobira.core.backup.BackupPayload
import moe.mja.tobira.core.backup.BackupPrefs
import moe.mja.tobira.core.vault.Account
import moe.mja.tobira.core.vault.FcmCredentials
import moe.mja.tobira.core.vault.RiotSession
import moe.mja.tobira.core.vault.VaultData
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BackupCodecTest {
    private val iterations = 10_000

    private fun sampleVault() = VaultData(
        accounts = listOf(
            Account(
                id = "a1",
                label = "Main",
                secret = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
                puuid = "puuid-1",
                riotId = "Main#1",
                riotMobileActive = true,
            ),
            Account(
                id = "a2",
                label = "Alt",
                secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ",
                riotMobileActive = false,
            ),
        ),
        sessions = mapOf(
            "a1" to RiotSession(
                accountId = "a1",
                sso = mapOf("ssid" to "s1", "clid" to "c1"),
                puuid = "puuid-1",
                riotId = "Main#1",
                accessToken = "access-a1",
                tokenExpiresAt = 123456L,
                pushToken = "fcm-a1",
            ),
            "orphan" to RiotSession(
                accountId = "orphan",
                sso = mapOf("ssid" to "x"),
            ),
        ),
        fcm = FcmCredentials(
            publicKey = "pub",
            privateKey = "priv",
            authSecret = "auth",
            appId = "app",
            androidId = "android",
            securityToken = "sec",
            gcmToken = "gcm",
            fcmToken = "fcm",
        ),
        persistentIds = listOf("p1", "p2"),
        pushEnabled = false,
    )

    @Test
    fun envelopeRoundTripAndWrongPassword() {
        val plain = "hello tobira backup".toByteArray()
        val sealed = BackupCrypto.sealNew(plain, "correct horse", iterations)
        assertTrue(sealed.text.contains("TOBIRA-BACKUP1"))
        assertNotEquals("correct horse", String(sealed.rawKey))

        val opened = BackupCrypto.openWithPassword(sealed.text, "correct horse")
        assertNotNull(opened)
        assertEquals("hello tobira backup", String(opened!!.plain))
        assertTrue(opened.salt.contentEquals(sealed.salt))
        assertEquals(iterations, opened.iterations)

        assertNull(BackupCrypto.openWithPassword(sealed.text, "wrong horse"))
        assertNull(BackupCrypto.openWithKey(sealed.text, ByteArray(32)))
    }

    @Test
    fun tamperedEnvelopeIsRejected() {
        val sealed = BackupCrypto.sealNew("payload".toByteArray(), "password-1", iterations)
        val obj = JSONObject(sealed.text)
        val data = java.util.Base64.getDecoder().decode(obj.getString("data"))
        data[0] = (data[0].toInt() xor 0x01).toByte()
        obj.put("data", java.util.Base64.getEncoder().encodeToString(data))
        assertNull(BackupCrypto.openWithPassword(obj.toString(), "password-1"))

        assertNull(BackupCrypto.parse("{\"format\":\"OTHER\",\"kdf\":\"pbkdf2-sha256\"}"))
        assertNull(BackupCrypto.openWithPassword("not json", "password-1"))
        assertNull(BackupCrypto.parse("{\"format\":\"TOBIRA-BACKUP1\",\"kdf\":\"pbkdf2-sha256\",\"iterations\":100}"))
    }

    @Test
    fun savedKeyRequiresMatchingSalt() {
        val sealed = BackupCrypto.sealNew("data".toByteArray(), "password-1", iterations)
        assertEquals("data", String(BackupCrypto.openWithSavedKey(sealed.text, sealed.rawKey, sealed.salt)!!))
        assertNull(BackupCrypto.openWithSavedKey(sealed.text, sealed.rawKey, ByteArray(16)))
        assertNull(BackupCrypto.openWithSavedKey(sealed.text, sealed.rawKey, sealed.salt.copyOf().also { it[0] = (it[0].toInt() xor 1).toByte() }))
    }

    @Test
    fun keyCheckVerifiesPassword() {
        val salt = BackupCrypto.randomBytes(BackupCrypto.SALT_BYTES)
        val raw = BackupCrypto.deriveKey("password-1", salt, iterations)
        val check = BackupCrypto.makeKeyCheck(raw, salt, iterations)
        assertNotNull(BackupCrypto.verifyKeyCheck("password-1", check))
        assertNull(BackupCrypto.verifyKeyCheck("password-2", check))
    }

    @Test
    fun payloadRoundTripExcludesDeviceBoundMaterial() {
        val vault = sampleVault()
        val content = BackupPayload.content(
            vault,
            BackupPrefs(lang = "ID", oledBlack = true),
        )
        val text = BackupPayload.encode(content, createdAt = 42L)
        assertFalse(text.contains("access-a1"))
        assertFalse(text.contains("fcm-a1"))
        assertFalse(text.contains("\"p1\""))
        assertFalse(text.contains("\"p2\""))
        assertFalse(text.contains("\"fcm\""))
        assertFalse(text.contains("priv"))

        val decoded = BackupPayload.decode(text)
        assertNotNull(decoded)
        assertEquals(42L, decoded!!.createdAt)
        assertEquals(2, decoded.content.vault.accounts.size)
        assertEquals(1, decoded.content.vault.sessions.size)
        val session = decoded.content.vault.sessions["a1"]!!
        assertEquals(mapOf("ssid" to "s1", "clid" to "c1"), session.sso)
        assertNull(session.accessToken)
        assertNull(session.pushToken)
        assertEquals(0L, session.tokenExpiresAt)
        assertNull(decoded.content.vault.fcm)
        assertTrue(decoded.content.vault.persistentIds.isEmpty())
        assertFalse(decoded.content.vault.pushEnabled)
        assertEquals(BackupPrefs("ID", true), decoded.content.prefs)

        val preview = BackupPayload.preview(decoded.content, decoded.createdAt)
        assertEquals(2, preview.accountCount)
        assertEquals(1, preview.linkedCount)
        assertEquals(listOf("Main", "Alt"), preview.labels)
        assertEquals(42L, preview.createdAt)
    }

    @Test
    fun contentHashIsStableAcrossKeyOrder() {
        val content = BackupPayload.content(
            sampleVault(),
            BackupPrefs(lang = "EN", oledBlack = false),
        )
        val hash = BackupPayload.contentHash(content)

        val reversedSessions = VaultData(
            accounts = sampleVault().accounts,
            sessions = linkedMapOf(
                "a1" to sampleVault().sessions["a1"]!!.copy(sso = linkedMapOf("clid" to "c1", "ssid" to "s1")),
            ),
            pushEnabled = false,
        )
        val same = BackupPayload.content(reversedSessions, BackupPrefs(lang = "EN", oledBlack = false))
        assertEquals(hash, BackupPayload.contentHash(same))

        val changedPrefs = BackupPayload.content(sampleVault(), BackupPrefs(lang = "ID", oledBlack = false))
        assertNotEquals(hash, BackupPayload.contentHash(changedPrefs))

        val changedAccount = BackupPayload.content(
            sampleVault().copy(accounts = sampleVault().accounts.map { it.copy(label = "Renamed") }),
            BackupPrefs(lang = "EN", oledBlack = false),
        )
        assertNotEquals(hash, BackupPayload.contentHash(changedAccount))
    }

    @Test
    fun mergeKeepsLocalWinsAndAddsRemoteOnly() {
        val local = BackupPayload.content(
            VaultData(
                accounts = listOf(Account(id = "a1", label = "Local Main", secret = "S1")),
                sessions = mapOf("a1" to RiotSession(accountId = "a1", sso = mapOf("k" to "local"))),
                pushEnabled = true,
            ),
            BackupPrefs(lang = "EN", oledBlack = false),
        )
        val remote = BackupPayload.content(
            VaultData(
                accounts = listOf(
                    Account(id = "a1", label = "Remote Main", secret = "S2"),
                    Account(id = "a2", label = "Remote Alt", secret = "S3"),
                ),
                sessions = mapOf(
                    "a1" to RiotSession(accountId = "a1", sso = mapOf("k" to "remote")),
                    "a2" to RiotSession(accountId = "a2", sso = mapOf("k" to "remote2")),
                ),
                pushEnabled = false,
            ),
            BackupPrefs(lang = "ID", oledBlack = true),
        )
        val merged = BackupPayload.merge(local, remote)
        assertEquals(listOf("a1", "a2"), merged.vault.accounts.map { it.id })
        assertEquals("Local Main", merged.vault.accounts.first().label)
        assertEquals("local", merged.vault.sessions["a1"]!!.sso["k"])
        assertEquals("remote2", merged.vault.sessions["a2"]!!.sso["k"])
        assertTrue(merged.vault.pushEnabled)
        assertEquals(BackupPrefs("EN", false), merged.prefs)
    }

    @Test
    fun mergeDedupesSameRiotAccountWithDifferentIds() {
        val local = BackupPayload.content(
            VaultData(
                accounts = listOf(
                    Account(id = "l1", label = "Local", secret = "SL", puuid = "p1", riotId = "R#1"),
                ),
                sessions = mapOf("l1" to RiotSession(accountId = "l1", sso = mapOf("ssid" to "local"))),
                pushEnabled = true,
            ),
            BackupPrefs(lang = "EN", oledBlack = false),
        )
        val remote = BackupContent(
            vault = VaultData(
                accounts = listOf(
                    Account(id = "r1", label = "Remote", secret = "SR", puuid = "p1", riotId = "R#1", riotMobileActive = true),
                    Account(id = "r2", label = "Other", secret = "S2", puuid = "p2", riotId = "O#2"),
                ),
                sessions = mapOf(
                    "r1" to RiotSession(accountId = "r1", sso = mapOf("ssid" to "remote")),
                    "r2" to RiotSession(accountId = "r2", sso = mapOf("ssid" to "remote2")),
                ),
                pushEnabled = false,
            ),
            prefs = BackupPrefs(lang = "ID", oledBlack = true),
        )
        val merged = BackupPayload.merge(local, remote)
        assertEquals(listOf("l1", "r2"), merged.vault.accounts.map { it.id })
        val kept = merged.vault.accounts.first()
        assertEquals("Local", kept.label)
        assertEquals("SL", kept.secret)
        assertTrue(kept.riotMobileActive)
        assertEquals("local", merged.vault.sessions["l1"]!!.sso["ssid"])
        assertEquals("remote2", merged.vault.sessions["r2"]!!.sso["ssid"])
        assertEquals(BackupPrefs("EN", false), merged.prefs)
    }

    @Test
    fun mergeAdoptsRemoteSessionWhenLocalDuplicateHasNoSession() {
        val local = BackupPayload.content(
            VaultData(
                accounts = listOf(Account(id = "l1", label = "Local", secret = "SL", puuid = "p1")),
                pushEnabled = true,
            ),
            BackupPrefs("EN", false),
        )
        val remote = BackupContent(
            vault = VaultData(
                accounts = listOf(Account(id = "r1", label = "Remote", secret = "SR", puuid = "p1")),
                sessions = mapOf("r1" to RiotSession(accountId = "r1", sso = mapOf("ssid" to "remote"))),
                pushEnabled = true,
            ),
            prefs = BackupPrefs("EN", false),
        )
        val merged = BackupPayload.merge(local, remote)
        assertEquals(1, merged.vault.accounts.size)
        val kept = merged.vault.accounts.first()
        assertEquals("r1", kept.id)
        assertEquals("remote", merged.vault.sessions[kept.id]!!.sso["ssid"])
    }

    @Test
    fun summarizeCountsNewAndDuplicateBackupAccounts() {
        val local = BackupPayload.content(
            VaultData(
                accounts = listOf(Account(id = "l1", label = "Local", secret = "SL", puuid = "p1")),
                pushEnabled = true,
            ),
            BackupPrefs("EN", false),
        )
        val backup = BackupContent(
            vault = VaultData(
                accounts = listOf(
                    Account(id = "b1", label = "Dup", secret = "SB", puuid = "p1"),
                    Account(id = "b2", label = "New", secret = "S2", puuid = "p2"),
                    Account(id = "b3", label = "New2", secret = "S3", puuid = "p3"),
                ),
                sessions = mapOf(
                    "b1" to RiotSession(accountId = "b1", sso = mapOf("ssid" to "s1")),
                    "b2" to RiotSession(accountId = "b2", sso = mapOf("ssid" to "s2")),
                ),
                pushEnabled = true,
            ),
            prefs = BackupPrefs("EN", false),
        )
        val summary = BackupPayload.summarize(local, backup, createdAt = 77L)
        assertEquals(3, summary.backupAccounts)
        assertEquals(2, summary.backupLinked)
        assertEquals(1, summary.localAccounts)
        assertEquals(2, summary.newAccounts)
        assertEquals(1, summary.duplicates)
        assertEquals(listOf("Dup", "New", "New2"), summary.labels)
        assertEquals(77L, summary.createdAt)
    }

    @Test
    fun replaceCollapsesDuplicatesInsideBackup() {
        val backup = BackupContent(
            vault = VaultData(
                accounts = listOf(
                    Account(id = "b1", label = "One", secret = "S1", puuid = "p1"),
                    Account(id = "b2", label = "Two", secret = "S2", puuid = "p1"),
                ),
                sessions = mapOf(
                    "b2" to RiotSession(accountId = "b2", sso = mapOf("ssid" to "s2")),
                ),
                pushEnabled = false,
            ),
            prefs = BackupPrefs("ID", true),
        )
        val replaced = BackupPayload.replace(backup)
        assertEquals(1, replaced.vault.accounts.size)
        assertEquals("b2", replaced.vault.accounts.first().id)
        assertEquals("s2", replaced.vault.sessions["b2"]!!.sso["ssid"])
        assertEquals(BackupPrefs("ID", true), replaced.prefs)
    }

    @Test
    fun decodedPayloadFromBackupRoundTripThroughEnvelope() {
        val content = BackupPayload.content(
            sampleVault(),
            BackupPrefs(lang = "EN", oledBlack = true),
        )
        val plain = BackupPayload.encode(content, createdAt = 99L).toByteArray()
        val sealed = BackupCrypto.sealNew(plain, "my backup password", iterations)
        val opened = BackupCrypto.openWithPassword(sealed.text, "my backup password")
        assertNotNull(opened)
        val decoded = BackupPayload.decode(String(opened!!.plain))
        assertNotNull(decoded)
        assertEquals(99L, decoded!!.createdAt)
        assertEquals(BackupPayload.contentHash(content), BackupPayload.contentHash(decoded.content))
        assertNull(BackupPayload.decode("{}"))
        assertNull(BackupPayload.decode("garbage"))
    }
}
