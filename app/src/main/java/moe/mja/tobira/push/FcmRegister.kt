package moe.mja.tobira.push

import android.util.Base64
import android.util.Log
import moe.mja.tobira.core.riot.RiotConfig
import moe.mja.tobira.i18n.LanguageStore
import moe.mja.tobira.core.vault.FcmCredentials
import okhttp3.FormBody
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import okhttp3.Dns
import java.net.InetAddress
import java.net.UnknownHostException
import java.security.SecureRandom
import java.util.UUID
import java.util.concurrent.TimeUnit

/** Registers this device as a Firebase client of Riot's Firebase project (checkin, GCM, FIS, FCM). */
object FcmRegister {
    private const val TAG = "TobiraFcm"
    private const val CHECKIN_URL = "https://android.clients.google.com/checkin"
    private const val GCM_REGISTER_URL = "https://android.clients.google.com/c2dm/register3"
    private const val FIS_URL = "https://firebaseinstallations.googleapis.com/v1/"
    private const val FCM_REGISTRATION_URL = "https://fcmregistrations.googleapis.com/v1/"
    private val PROTO = "application/x-protobuf".toMediaType()
    private val JSON = "application/json; charset=utf-8".toMediaType()

    private val dohClient = OkHttpClient.Builder()
        .connectTimeout(8, TimeUnit.SECONDS)
        .readTimeout(8, TimeUnit.SECONDS)
        .build()

    // Some DNS filters (NextDNS privacy blocklists, ad blockers) answer Firebase hosts with
    // 127.0.0.1/0.0.0.0. Fall back to DNS-over-HTTPS when system resolution is unusable so push
    // registration still works on those devices.
    private val dohDns = object : Dns {
        override fun lookup(hostname: String): List<InetAddress> {
            val system = runCatching { Dns.SYSTEM.lookup(hostname) }.getOrDefault(emptyList())
            if (system.any { !it.isLoopbackAddress && !it.isAnyLocalAddress }) return system
            val resolved = resolveViaDoh(hostname)
            if (resolved.isNotEmpty()) {
                Log.i(TAG, "resolve $hostname via DoH -> ${resolved.joinToString { it.hostAddress ?: "?" }}")
                return resolved
            }
            if (system.isNotEmpty()) return system
            throw UnknownHostException(LanguageStore.current().dnsResolveFailed(hostname))
        }
    }

    private fun resolveViaDoh(hostname: String): List<InetAddress> {
        val urls = listOf(
            "https://cloudflare-dns.com/dns-query?name=$hostname&type=A",
            "https://1.1.1.1/dns-query?name=$hostname&type=A",
            "https://dns.google/resolve?name=$hostname&type=A",
        )
        for (url in urls) {
            val addrs = runCatching {
                val req = Request.Builder()
                    .url(url)
                    .header("accept", "application/dns-json")
                    .build()
                dohClient.newCall(req).execute().use { resp ->
                    if (!resp.isSuccessful) return@use emptyList()
                    val answers = JSONObject(resp.body?.string().orEmpty()).optJSONArray("Answer") ?: return@use emptyList()
                    val out = ArrayList<InetAddress>()
                    for (i in 0 until answers.length()) {
                        val a = answers.optJSONObject(i) ?: continue
                        if (a.optInt("type", 0) != 1) continue
                        val ip = a.optString("data").trim()
                        if (ip.isEmpty()) continue
                        runCatching { InetAddress.getByName(ip) }.getOrNull()?.let { out.add(it) }
                    }
                    out
                }
            }.getOrDefault(emptyList())
            if (addrs.isNotEmpty()) return addrs
        }
        return emptyList()
    }

    private val client = OkHttpClient.Builder()
        .dns(dohDns)
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .writeTimeout(20, TimeUnit.SECONDS)
        .build()

    private fun baseRequest(url: String): Request.Builder =
        Request.Builder()
            .url(url)
            .header("X-Android-Package", RiotConfig.ANDROID_PACKAGE)
            .header("X-Android-Cert", RiotConfig.ANDROID_CERT_SHA1)

    private fun b64(bytes: ByteArray): String = Base64.encodeToString(bytes, Base64.NO_WRAP)

    private fun u64(value: Long): ULong = value.toULong()

    private fun checkinPayload(androidId: Long?, securityToken: Long?): ByteArray {
        val chrome = ProtoWriter()
            .varint(1, 3) // PLATFORM_LINUX
            .string(2, RiotConfig.CHROME_VERSION)
            .varint(3, 1) // CHANNEL_STABLE
        val checkin = ProtoWriter()
            .varint(12, 3) // DEVICE_CHROME_BROWSER
            .message(13, chrome)
        val payload = ProtoWriter()
            .message(4, checkin)
            .varint(22, 0) // user_serial_number
            .varint(14, 3) // version
        if (androidId != null && securityToken != null) {
            payload.varint(2, androidId)
            payload.fixed64(13, securityToken)
        }
        return payload.toByteArray()
    }

    private fun checkin(androidId: Long? = null, securityToken: Long? = null): Pair<Long, Long>? {
        var id = androidId
        var token = securityToken
        repeat(3) {
            try {
                val req = baseRequest(CHECKIN_URL)
                    .header("Content-Type", "application/x-protobuf")
                    .post(checkinPayload(id, token).toRequestBody(PROTO))
                    .build()
                client.newCall(req).execute().use { resp ->
                    if (resp.isSuccessful) {
                        val fields = ProtoReader.parse(resp.body?.bytes() ?: ByteArray(0))
                        val newId = fields.firstOrNull { it.number == 7 }?.intValue
                        val newToken = fields.firstOrNull { it.number == 8 }?.intValue
                        if (newId != null && newToken != null) return newId to newToken
                    } else {
                        Log.w(TAG, "checkin HTTP ${resp.code}")
                    }
                }
            } catch (e: Exception) {
                Log.w(TAG, "checkin failed: ${e.message}")
            }
            // retry without the stored ids
            id = null
            token = null
            Thread.sleep(1000)
        }
        return null
    }

    private fun gcmRegister(androidId: Long, securityToken: Long): Triple<String, String, Long>? {
        val appId = "wp:${RiotConfig.ANDROID_PACKAGE}#${UUID.randomUUID()}"
        val aid = u64(androidId).toString()
        val sec = u64(securityToken).toString()
        repeat(2) {
            try {
                val form = FormBody.Builder()
                    .add("app", RiotConfig.BROWSER_PACKAGE)
                    .add("X-subtype", appId)
                    .add("device", aid)
                    .add("sender", RiotConfig.GCM_SERVER_KEY_B64)
                    .build()
                val req = baseRequest(GCM_REGISTER_URL)
                    .header("Authorization", "AidLogin $aid:$sec")
                    .post(form)
                    .build()
                client.newCall(req).execute().use { resp ->
                    val text = resp.body?.string().orEmpty()
                    if (text.contains("Error")) {
                        Log.w(TAG, "gcm register rejected: $text")
                    } else if (text.contains("=")) {
                        val token = text.substringAfter("=").trim()
                        if (token.isNotEmpty()) return Triple(token, appId, securityToken)
                    }
                }
            } catch (e: Exception) {
                Log.w(TAG, "gcm register failed: ${e.message}")
            }
            Thread.sleep(1000)
        }
        return null
    }

    private fun fcmInstall(): Triple<String, String, String>? {
        val fidBytes = ByteArray(17).also { SecureRandom().nextBytes(it) }
        fidBytes[0] = (0x70 + (fidBytes[0].toInt() and 0xFF) % 0x10).toByte()
        val fid = b64(fidBytes)
        val heartbeat = b64(JSONObject().put("heartbeats", JSONArray()).put("version", 2).toString().toByteArray())
        val body = JSONObject()
            .put("appId", RiotConfig.FIREBASE_APP_ID)
            .put("authVersion", RiotConfig.AUTH_VERSION)
            .put("fid", fid)
            .put("sdkVersion", RiotConfig.SDK_VERSION)
            .toString()
        val req = baseRequest("${FIS_URL}projects/${RiotConfig.FIREBASE_PROJECT_ID}/installations")
            .header("x-firebase-client", heartbeat)
            .header("x-goog-api-key", RiotConfig.FIREBASE_API_KEY)
            .post(body.toRequestBody(JSON))
            .build()
        client.newCall(req).execute().use { resp ->
            val text = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) {
                Log.w(TAG, "FIS install HTTP ${resp.code}: $text")
                return null
            }
            val o = JSONObject(text)
            val authToken = o.optJSONObject("authToken")?.optString("token") ?: return null
            val refreshToken = o.optString("refreshToken")
            val newFid = o.optString("fid").ifEmpty { fid }
            return Triple(authToken, refreshToken, newFid)
        }
    }

    private fun fcmRegister(
        gcmToken: String,
        installationToken: String,
        keys: WebPushCrypto.Keys,
    ): String? {
        val web = JSONObject()
            .put("applicationPubKey", JSONObject.NULL)
            .put("auth", keys.authSecret)
            .put("endpoint", "https://fcm.googleapis.com/fcm/send/$gcmToken")
            .put("p256dh", keys.publicKey)
        val body = JSONObject().put("web", web).toString()
        val req = baseRequest("${FCM_REGISTRATION_URL}projects/${RiotConfig.FIREBASE_PROJECT_ID}/registrations")
            .header("x-goog-api-key", RiotConfig.FIREBASE_API_KEY)
            .header("x-goog-firebase-installations-auth", installationToken)
            .post(body.toRequestBody(JSON))
            .build()
        client.newCall(req).execute().use { resp ->
            val text = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) {
                Log.w(TAG, "FCM register HTTP ${resp.code}: $text")
                return null
            }
            return JSONObject(text).optString("token").ifEmpty { gcmToken }
        }
    }

    /** Full first-time registration. Blocking; call from an IO thread. */
    fun register(): FcmCredentials {
        val (androidId, securityToken) = checkin() ?: error(LanguageStore.current().checkinFailed)
        val (gcmToken, appId) = gcmRegister(androidId, securityToken) ?: error(LanguageStore.current().gcmRegisterFailed)
        val keys = WebPushCrypto.generateKeys()
        val (installationToken, _, _) = fcmInstall() ?: error(LanguageStore.current().fcmInstallFailed)
        val fcmToken = fcmRegister(gcmToken, installationToken, keys) ?: error(LanguageStore.current().fcmRegisterFailed)
        val creds = FcmCredentials(
            publicKey = keys.publicKey,
            privateKey = keys.privateKey,
            authSecret = keys.authSecret,
            appId = appId,
            androidId = u64(androidId).toString(),
            securityToken = u64(securityToken).toString(),
            gcmToken = gcmToken,
            fcmToken = fcmToken,
        )
        Log.i(TAG, "FCM registered: android_id=${creds.androidId} token=${creds.fcmToken.take(12)}...")
        return creds
    }
}
