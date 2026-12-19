package moe.mja.tobira.push

import android.util.Log
import moe.mja.tobira.core.riot.RiotConfig
import moe.mja.tobira.core.vault.FcmCredentials
import moe.mja.tobira.i18n.LanguageStore
import org.json.JSONObject
import java.io.IOException
import java.net.InetSocketAddress
import java.net.SocketTimeoutException
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory

/**
 * Persistent MCS connection to mtalk.google.com, mirroring firebase-messaging's FcmPushClient.
 * Blocking; run it on a background thread.
 */
class FcmPushClient(
    private val creds: FcmCredentials,
    initialPersistentIds: List<String>,
    private val onPush: (data: Map<String, String>, persistentId: String) -> Unit,
    private val onState: (String) -> Unit,
    private val onPersistentIds: (List<String>) -> Unit,
) {
    @Volatile
    private var stopped = false
    @Volatile
    private var socket: SSLSocket? = null
    private val persistentIds = ArrayDeque(initialPersistentIds)

    fun stop() {
        stopped = true
        runCatching { socket?.close() }
    }

    fun run() {
        var backoffMs = 2_000L
        while (!stopped) {
            try {
                connectAndListen()
                backoffMs = 2_000L
            } catch (e: Exception) {
                if (stopped) break
                Log.w(TAG, "MCS connection lost: ${e.message}")
                onState("reconnecting")
            } finally {
                runCatching { socket?.close() }
                socket = null
            }
            if (stopped) break
            try {
                Thread.sleep(backoffMs)
            } catch (e: InterruptedException) {
                break
            }
            backoffMs = (backoffMs * 2).coerceAtMost(30_000L)
        }
    }

    private fun connectAndListen() {
        var lastError: Exception? = null
        for (portText in RiotConfig.MCS_PORTS.split(",")) {
            val port = portText.trim().toIntOrNull() ?: continue
            try {
                val candidate = SSLSocketFactory.getDefault().createSocket() as SSLSocket
                // Publish before connecting so stop() can close it and interrupt a pending connect.
                socket = candidate
                candidate.connect(InetSocketAddress(RiotConfig.MCS_HOST, port), 15_000)
                if (stopped) throw IOException(LanguageStore.current().mcsConnectionClosed)
                // Block until the next message or the heartbeat deadline instead of waking
                // twice a second on a 500 ms timeout.
                candidate.soTimeout = HEARTBEAT_INTERVAL_MS
                candidate.startHandshake()
                if (stopped) throw IOException(LanguageStore.current().mcsConnectionClosed)
                lastError = null
                break
            } catch (e: Exception) {
                lastError = e
                runCatching { socket?.close() }
                socket = null
                if (stopped) return
            }
        }
        val sock = socket ?: throw (lastError ?: IOException(LanguageStore.current().mcsUnreachable))
        onState("connecting")

        val input = sock.getInputStream()
        val output = sock.getOutputStream()
        val reader = McsFrameReader(input)

        var firstOutgoing = true
        fun send(tag: Int, payload: ByteArray) {
            output.write(frameMcsMessage(tag, payload, firstOutgoing))
            output.flush()
            firstOutgoing = false
        }

        val login = ProtoWriter()
            .string(1, RiotConfig.CHROME_VERSION)
            .string(2, "mcs.android.com")
            .string(3, creds.androidId)
            .string(4, creds.androidId)
            .string(5, creds.securityToken)
            .string(6, "android-${java.lang.Long.toHexString(creds.androidId.toULong().toLong())}")
            .message(8, ProtoWriter().string(1, "new_vc").string(2, "1"))
        for (pid in persistentIds) login.string(10, pid)
        login.message(13, ProtoWriter().string(1, "").bool(2, true).varint(3, HEARTBEAT_INTERVAL_MS.toLong()))
            .bool(14, true)
            .varint(16, 2) // ANDROID_ID
            .varint(17, 1)
        send(TAG_LOGIN_REQUEST, login.toByteArray())

        var inputStreamId = 0
        var lastReportedStreamId = -1
        var heartbeatSentAt = 0L
        var loggedIn = false

        while (!stopped) {
            try {
                val (tag, payload) = reader.next()
                if (heartbeatSentAt != 0L) {
                    heartbeatSentAt = 0L
                    sock.soTimeout = HEARTBEAT_INTERVAL_MS
                }
                when (tag) {
                    TAG_HEARTBEAT_PING -> {
                        inputStreamId++
                        val ack = ProtoWriter()
                        if (lastReportedStreamId != inputStreamId) {
                            ack.varint(2, inputStreamId.toLong())
                            lastReportedStreamId = inputStreamId
                        }
                        send(TAG_HEARTBEAT_ACK, ack.toByteArray())
                    }
                    TAG_HEARTBEAT_ACK -> inputStreamId++
                    TAG_LOGIN_RESPONSE -> {
                        inputStreamId++
                        val fields = ProtoReader.parse(payload)
                        if (fields.any { it.number == 3 }) throw IOException(LanguageStore.current().mcsLoginRejected)
                        loggedIn = true
                        persistentIds.clear()
                        onPersistentIds(emptyList())
                        onState("connected")
                        Log.i(TAG, "MCS login ok")
                    }
                    TAG_CLOSE -> throw IOException(LanguageStore.current().mcsClosed)
                    TAG_IQ_STANZA -> inputStreamId++
                    TAG_DATA_MESSAGE -> {
                        inputStreamId++
                        if (loggedIn) handleDataMessage(payload, ::send)
                    }
                    else -> inputStreamId++
                }
            } catch (e: SocketTimeoutException) {
                if (reader.inFrame) throw IOException(LanguageStore.current().mcsFrameTimeout)
                if (heartbeatSentAt != 0L) {
                    throw IOException(LanguageStore.current().mcsHeartbeatTimeout)
                }
                val ping = ProtoWriter()
                if (lastReportedStreamId != inputStreamId) {
                    ping.varint(2, inputStreamId.toLong())
                    lastReportedStreamId = inputStreamId
                }
                send(TAG_HEARTBEAT_PING, ping.toByteArray())
                heartbeatSentAt = System.currentTimeMillis()
                sock.soTimeout = HEARTBEAT_ACK_TIMEOUT_MS
            }
        }
    }

    private fun handleDataMessage(payload: ByteArray, send: (Int, ByteArray) -> Unit) {
        val fields = ProtoReader.parse(payload)
        var persistentId = ""
        var rawData = ByteArray(0)
        val appData = HashMap<String, String>()
        for (f in fields) {
            when (f.number) {
                7 -> {
                    var key = ""
                    var value = ""
                    for (x in ProtoReader.parse(f.bytes ?: continue)) {
                        if (x.number == 1) key = x.str()
                        if (x.number == 2) value = x.str()
                    }
                    if (key.isNotEmpty()) appData[key] = value
                }
                9 -> persistentId = f.str()
                21 -> rawData = f.bytes ?: ByteArray(0)
            }
        }

        if (persistentId.isNotEmpty()) {
            val ack = ProtoWriter()
                .varint(2, 1) // IqType.SET
                .string(3, "")
                .message(7, ProtoWriter().varint(1, 12).bytes(2, ProtoWriter().string(1, persistentId).toByteArray()))
            send(TAG_IQ_STANZA, ack.toByteArray())
            persistentIds.add(persistentId)
            while (persistentIds.size > 256) persistentIds.removeFirst()
            onPersistentIds(persistentIds.toList())
        }

        if (appData["message_type"] == "deleted_messages") return
        if (rawData.isEmpty()) return
        val cryptoKey = appData["crypto-key"] ?: return
        val encryption = appData["encryption"] ?: return
        val subtype = appData["subtype"]
        if (subtype != null && subtype != creds.appId) {
            Log.w(TAG, "push subtype does not match registration")
        }

        val keys = WebPushCrypto.Keys(creds.publicKey, creds.privateKey, creds.authSecret)
        val plain = try {
            WebPushCrypto.decrypt(keys, cryptoKey, encryption, rawData)
        } catch (e: Exception) {
            Log.e(TAG, "failed to decrypt push", e)
            return
        }
        val json = try {
            JSONObject(String(plain, Charsets.UTF_8))
        } catch (e: Exception) {
            null
        }
        val dataObj = json?.optJSONObject("data") ?: json
        val data = HashMap<String, String>()
        if (dataObj != null) {
            for (k in dataObj.keys()) {
                if (dataObj.isNull(k)) continue
                val v = dataObj.opt(k) ?: continue
                if (v is JSONObject || v is org.json.JSONArray) continue
                data[k] = v.toString()
            }
        }
        if (data.isNotEmpty()) {
            Log.i(TAG, "push received: keys=${data.keys.sorted()}")
            onPush(data, persistentId)
        }
    }

    companion object {
        private const val TAG = "TobiraPushClient"
        // Match the standard FCM/GCM keepalive cadence (5 minutes) instead of waking the radio
        // every few seconds.
        private const val HEARTBEAT_INTERVAL_MS = 300_000
        private const val HEARTBEAT_ACK_TIMEOUT_MS = 90_000
        private const val TAG_HEARTBEAT_PING = 0
        private const val TAG_HEARTBEAT_ACK = 1
        private const val TAG_LOGIN_REQUEST = 2
        private const val TAG_LOGIN_RESPONSE = 3
        private const val TAG_CLOSE = 4
        private const val TAG_IQ_STANZA = 7
        private const val TAG_DATA_MESSAGE = 8
    }
}
