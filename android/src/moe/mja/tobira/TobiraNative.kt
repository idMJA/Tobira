package moe.mja.tobira

/** Rust JNI entry points exported by `src/android_host.rs`. */
object TobiraNative {
    @JvmStatic external fun setForeground(foreground: Boolean)

    @JvmStatic external fun onLoginReady(
        requestId: Long,
        accountJar: String,
        sso: String,
        csrf: String,
        userAgent: String,
        replaceExisting: Boolean,
    )

    @JvmStatic external fun onLoginClosed(requestId: Long)

    @JvmStatic external fun onScanned(requestId: Long, raw: String): Boolean

    @JvmStatic external fun onScannerClosed(requestId: Long)

    @JvmStatic external fun decodeQr(
        plane: ByteArray,
        width: Int,
        height: Int,
        rowStride: Int,
        pixelStride: Int,
        rotation: Int,
    ): String?
}
