package moe.mja.tobira.push

import moe.mja.tobira.i18n.LanguageStore
import java.io.ByteArrayOutputStream
import java.io.InputStream

/** Minimal protobuf wire-format writer/reader, enough for the MCS and checkin messages we use. */
class ProtoWriter {
    private val out = ByteArrayOutputStream()

    private fun writeVarint(value: Long) {
        var x = value
        while (true) {
            if ((x and 0x7FL.inv()) == 0L) {
                out.write(x.toInt())
                return
            }
            out.write(((x and 0x7F) or 0x80).toInt())
            x = x ushr 7
        }
    }

    private fun tag(field: Int, wire: Int) = writeVarint(((field shl 3) or wire).toLong())

    fun varint(field: Int, value: Long): ProtoWriter {
        if (value != 0L) {
            tag(field, 0)
            writeVarint(value)
        }
        return this
    }

    fun bool(field: Int, value: Boolean): ProtoWriter = if (value) varint(field, 1L) else this

    fun bytes(field: Int, value: ByteArray): ProtoWriter {
        tag(field, 2)
        writeVarint(value.size.toLong())
        out.write(value)
        return this
    }

    fun string(field: Int, value: String): ProtoWriter = bytes(field, value.toByteArray(Charsets.UTF_8))

    fun fixed64(field: Int, value: Long): ProtoWriter {
        tag(field, 1)
        for (i in 0 until 8) out.write(((value ushr (i * 8)) and 0xFF).toInt())
        return this
    }

    fun message(field: Int, value: ProtoWriter): ProtoWriter = bytes(field, value.toByteArray())

    fun toByteArray(): ByteArray = out.toByteArray()
}

data class ProtoField(val number: Int, val wire: Int, val intValue: Long, val bytes: ByteArray?) {
    fun str(): String = String(bytes ?: ByteArray(0), Charsets.UTF_8)
}

class ProtoReader(private val data: ByteArray, private var pos: Int = 0, private val end: Int = data.size) {
    private fun readVarint(): Long {
        var result = 0L
        var shift = 0
        while (true) {
            require(pos < end) { "truncated protobuf" }
            val b = data[pos++].toInt() and 0xFF
            result = result or ((b and 0x7F).toLong() shl shift)
            if (b and 0x80 == 0) return result
            shift += 7
            require(shift < 64) { "varint too long" }
        }
    }

    private fun readFixed64(): Long {
        var r = 0L
        for (i in 0 until 8) {
            require(pos < end) { "truncated protobuf" }
            r = r or ((data[pos++].toLong() and 0xFF) shl (8 * i))
        }
        return r
    }

    fun readAll(): List<ProtoField> {
        val fields = ArrayList<ProtoField>()
        while (pos < end) {
            val key = readVarint()
            val number = (key ushr 3).toInt()
            when ((key and 7L).toInt()) {
                0 -> fields.add(ProtoField(number, 0, readVarint(), null))
                1 -> fields.add(ProtoField(number, 1, readFixed64(), null))
                2 -> {
                    val len = readVarint().toInt()
                    require(len >= 0 && pos + len <= end) { "truncated protobuf" }
                    val b = data.copyOfRange(pos, pos + len)
                    pos += len
                    fields.add(ProtoField(number, 2, 0, b))
                }
                5 -> {
                    require(pos + 4 <= end) { "truncated protobuf" }
                    pos += 4
                    fields.add(ProtoField(number, 5, 0, null))
                }
                else -> error("unsupported wire type $((key and 7L).toInt())")
            }
        }
        return fields
    }

    companion object {
        fun parse(bytes: ByteArray): List<ProtoField> = ProtoReader(bytes).readAll()
    }
}

/** Framing shared by MCS messages: tag byte, varint length, payload. The first packet also carries the version byte. */
class McsFrameReader(private val input: InputStream) {
    private var firstPacket = true
    /** True while a frame is partially consumed; a read timeout then means the stream is no longer usable. */
    var inFrame = false
        private set

    private fun readByte(): Int {
        val b = input.read()
        if (b < 0) throw java.io.EOFException(LanguageStore.current().mcsConnectionClosed)
        return b
    }

    private fun readVarint(): Int {
        var result = 0
        var shift = 0
        while (true) {
            val b = readByte()
            result = result or ((b and 0x7F) shl shift)
            if (b and 0x80 == 0) return result
            shift += 7
            require(shift < 35) { "MCS varint too long" }
        }
    }

    private fun readExact(n: Int): ByteArray {
        val buf = ByteArray(n)
        var off = 0
        while (off < n) {
            val r = input.read(buf, off, n - off)
            if (r < 0) throw java.io.EOFException(LanguageStore.current().mcsConnectionClosed)
            off += r
        }
        return buf
    }

    fun next(): Pair<Int, ByteArray> {
        val tag: Int
        if (firstPacket) {
            val version = readByte()
            require(version >= 38) { "unsupported MCS version: $version" }
            tag = readByte()
            firstPacket = false
        } else {
            tag = readByte()
        }
        // Waiting for the next frame's tag byte is normal idle time; only a timeout after the
        // frame has started means the stream is corrupted.
        inFrame = true
        val size = readVarint()
        val payload = readExact(size)
        inFrame = false
        return tag to payload
    }
}

fun frameMcsMessage(tag: Int, payload: ByteArray, includeVersion: Boolean): ByteArray {
    val out = ByteArrayOutputStream()
    if (includeVersion) out.write(41)
    out.write(tag)
    var size = payload.size
    while (true) {
        if ((size and 0x7F.inv()) == 0) {
            out.write(size)
            break
        }
        out.write((size and 0x7F) or 0x80)
        size = size ushr 7
    }
    out.write(payload)
    return out.toByteArray()
}
