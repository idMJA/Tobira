package moe.mja.tobira

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ImageFormat
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.SurfaceTexture
import android.graphics.Typeface
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.MeteringRectangle
import android.media.Image
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.SystemClock
import android.util.Size
import android.view.GestureDetector
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.Surface
import android.view.TextureView
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.abs
import kotlin.math.min
import kotlin.math.sin

/** Framework-only Camera2 QR scanner dialog for Riot sign-in QRs. */
class TobiraScanner(
    private val activity: Activity,
    val requestId: Long,
    configJson: String,
) {
    private val cfg = JSONObject(configJson)
    private val mainHandler = Handler(Looper.getMainLooper())
    private val closed = AtomicBoolean(false)
    private val handled = AtomicBoolean(false)

    private var dialog: BackDialog? = null
    private var root: FrameLayout? = null
    private var hasPermission: Boolean =
        activity.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
    private var cameraShown = false
    private var cameraPaused = false
    private var permissionRequested = false

    private var textureView: TextureView? = null
    private var overlayView: ScannerOverlayView? = null
    private var invalidView: TextView? = null
    private var hintView: TextView? = null
    private var torchButton: TextView? = null
    private var topBar: View? = null
    private var bottomBar: View? = null
    private var insetTop = 0
    private var insetBottom = 0
    private var lastInvalidAt = 0L
    private var invalidHideRunnable: Runnable? = null

    @Volatile private var cameraDevice: CameraDevice? = null
    @Volatile private var captureSession: CameraCaptureSession? = null
    @Volatile private var imageReader: ImageReader? = null
    @Volatile private var previewSurface: Surface? = null
    @Volatile private var backgroundThread: HandlerThread? = null
    @Volatile private var backgroundHandler: Handler? = null
    @Volatile private var characteristics: CameraCharacteristics? = null
    @Volatile private var hasFlash = false
    @Volatile private var torchOn = false
    @Volatile private var zoomRatio = 1f
    @Volatile private var maxZoom = 1f
    @Volatile private var sensorOrientation = 0
    @Volatile private var activeArray: Rect? = null
    @Volatile private var focusRect: MeteringRectangle? = null

    private fun label(key: String, fallback: String = ""): String {
        val value = cfg.optString(key)
        return if (value.isEmpty()) fallback else value
    }

    fun show() {
        val container = FrameLayout(activity)
        container.setBackgroundColor(Color.BLACK)
        container.layoutParams = ViewGroup.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
        )
        root = container
        applyContentInsets(container) { top, bottom ->
            insetTop = top
            insetBottom = bottom
            applyInsets()
        }
        val dlg = BackDialog(activity)
        dlg.onBack = { handleBack() }
        prepareFullscreenDialog(dlg, Color.BLACK)
        dlg.setContentView(container)
        dlg.setOnShowListener {
            dlg.window?.setLayout(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }
        dialog = dlg
        render()
        dlg.show()
        if (!hasPermission && !permissionRequested) {
            permissionRequested = true
            mainHandler.postDelayed({
                if (!closed.get() && !hasPermission) requestCameraPermission()
            }, 100L)
        }
    }

    fun closeFromRust() {
        dismissInternal(notifyRust = false)
    }

    fun dismissFromHost() {
        dismissInternal(notifyRust = false)
    }

    fun onCameraPermissionResult(granted: Boolean) {
        if (closed.get()) return
        hasPermission = granted
        if (granted) {
            if (!cameraShown) render()
        } else if (cameraShown) {
            render()
        }
    }

    fun onHostPause() {
        if (closed.get()) return
        cameraPaused = true
        cleanupCamera()
    }

    fun onHostResume() {
        if (closed.get()) return
        cameraPaused = false
        if (cameraShown && hasPermission && dialog?.isShowing == true) {
            val tv = textureView
            if (tv != null && tv.isAvailable) {
                val surfaceTexture = tv.surfaceTexture
                if (surfaceTexture != null) openCamera(surfaceTexture)
            }
        }
    }

    private fun render() {
        val container = root ?: return
        container.removeAllViews()
        invalidView = null
        hintView = null
        torchButton = null
        topBar = null
        bottomBar = null
        textureView = null
        overlayView = null
        if (!hasPermission) {
            cameraShown = false
            cleanupCamera()
            renderPermission(container)
        } else {
            cameraShown = true
            renderCamera(container)
        }
        applyInsets()
    }

    private fun applyInsets() {
        val container = root ?: return
        if (cameraShown) {
            container.setPadding(0, 0, 0, 0)
            topBar?.setPadding(activity.dp(16f), activity.dp(10f) + insetTop, activity.dp(16f), activity.dp(10f))
            bottomBar?.setPadding(
                activity.dp(24f),
                activity.dp(22f),
                activity.dp(24f),
                activity.dp(22f) + insetBottom,
            )
        } else {
            container.setPadding(0, insetTop, 0, insetBottom)
        }
    }

    private fun renderPermission(container: FrameLayout) {
        val wrap = FrameLayout(activity)
        container.addView(
            wrap,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        val card = LinearLayout(activity)
        card.orientation = LinearLayout.VERTICAL
        card.gravity = Gravity.CENTER_HORIZONTAL
        card.setPadding(activity.dp(24f), activity.dp(24f), activity.dp(24f), activity.dp(24f))
        card.background = activity.rounded(TColors.surface, 24f, TColors.hairline, 1f)
        val cardParams = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.CENTER,
        )
        cardParams.leftMargin = activity.dp(24f)
        cardParams.rightMargin = activity.dp(24f)
        wrap.addView(card, cardParams)

        val glyph = TextView(activity)
        glyph.text = "◉"
        glyph.textSize = 28f
        glyph.setTextColor(TColors.accent)
        glyph.gravity = Gravity.CENTER
        glyph.background = activity.oval(TColors.accentSoft, 0x59CBA96A, 1f)
        card.addView(glyph, LinearLayout.LayoutParams(activity.dp(58f), activity.dp(58f)))

        val title = activity.label(label("permissionTitle"), 16f, TColors.text, bold = true)
        title.gravity = Gravity.CENTER
        val titleParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
        )
        titleParams.topMargin = activity.dp(16f)
        card.addView(title, titleParams)

        val body = activity.label(label("permissionBody"), 14f, TColors.secondary)
        body.gravity = Gravity.CENTER
        body.setLineSpacing(0f, 1.15f)
        val bodyParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
        )
        bodyParams.topMargin = activity.dp(6f)
        card.addView(body, bodyParams)

        val allow = activity.label(label("allowCamera"), 14f, TColors.onAccent, bold = true)
        allow.gravity = Gravity.CENTER
        allow.setPadding(0, activity.dp(14f), 0, activity.dp(14f))
        allow.background = activity.rounded(TColors.accent, 12f)
        allow.setOnClickListener { requestCameraPermission() }
        val allowParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
        )
        allowParams.topMargin = activity.dp(20f)
        card.addView(allow, allowParams)

        val back = activity.label(label("back"), 13f, TColors.secondary, bold = true)
        back.gravity = Gravity.CENTER
        back.setPadding(activity.dp(12f), activity.dp(12f), activity.dp(12f), activity.dp(8f))
        back.setOnClickListener { handleBack() }
        val backParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
        )
        backParams.topMargin = activity.dp(4f)
        card.addView(back, backParams)

        val footer = activity.madeByFooter()
        val footerParams = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL,
        )
        footerParams.bottomMargin = activity.dp(12f)
        wrap.addView(footer, footerParams)
    }

    private fun glassPill(danger: Boolean = false): android.graphics.drawable.GradientDrawable {
        val bg = if (danger) 0xD93A1713.toInt() else 0xBD131922.toInt()
        val stroke = if (danger) 0x99D96C63.toInt() else 0x4DFFFFFF.toInt()
        return activity.rounded(bg, 18f, stroke, 1f)
    }

    private fun renderCamera(container: FrameLayout) {
        val tv = TextureView(activity)
        textureView = tv
        container.addView(
            tv,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        val overlay = ScannerOverlayView(activity)
        overlayView = overlay
        container.addView(
            overlay,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )

        val detectorsReady = setupGestures(overlay)

        val top = LinearLayout(activity)
        top.orientation = LinearLayout.HORIZONTAL
        top.gravity = Gravity.CENTER_VERTICAL
        topBar = top
        container.addView(
            top,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.TOP,
            ),
        )
        val back = activity.label("←", 22f, Color.WHITE, bold = true)
        back.gravity = Gravity.CENTER
        back.contentDescription = label("back")
        back.background = activity.oval(0xCC131922.toInt(), 0x4DFFFFFF.toInt(), 1f)
        back.setOnClickListener { handleBack() }
        top.addView(back, LinearLayout.LayoutParams(activity.dp(46f), activity.dp(46f)))

        val titleCol = LinearLayout(activity)
        titleCol.orientation = LinearLayout.VERTICAL
        val titleParams = LinearLayout.LayoutParams(
            0,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            1f,
        )
        titleParams.leftMargin = activity.dp(12f)
        titleCol.layoutParams = titleParams
        titleCol.addView(activity.label(label("title"), 16f, Color.WHITE, bold = true))
        val zoomHint = activity.label(label("zoomHint"), 12f, 0xB8FFFFFF.toInt())
        titleCol.addView(zoomHint)
        top.addView(titleCol)

        val bottom = LinearLayout(activity)
        bottom.orientation = LinearLayout.VERTICAL
        bottom.gravity = Gravity.CENTER_HORIZONTAL
        bottomBar = bottom
        container.addView(
            bottom,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM,
            ),
        )

        val invalid = activity.label("", 14f, 0xFFFFC2B8.toInt())
        invalid.gravity = Gravity.CENTER
        invalid.setPadding(activity.dp(16f), activity.dp(11f), activity.dp(16f), activity.dp(11f))
        invalid.background = glassPill(true)
        invalid.visibility = View.GONE
        val invalidParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
        )
        invalidParams.bottomMargin = activity.dp(12f)
        bottom.addView(invalid, invalidParams)
        invalidView = invalid

        val hint = activity.label(label("hint"), 14f, 0xEBFFFFFF.toInt())
        hint.gravity = Gravity.CENTER
        hint.setLineSpacing(0f, 1.1f)
        hint.setPadding(activity.dp(16f), activity.dp(11f), activity.dp(16f), activity.dp(11f))
        hint.background = glassPill()
        bottom.addView(
            hint,
            LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            ),
        )
        hintView = hint

        val torch = activity.label("⚡", 22f, Color.WHITE)
        torch.gravity = Gravity.CENTER
        torch.contentDescription = label("torchOff")
        torch.setOnClickListener { toggleTorch() }
        torch.visibility = if (hasFlash) View.VISIBLE else View.GONE
        val torchParams = LinearLayout.LayoutParams(activity.dp(54f), activity.dp(54f))
        torchParams.topMargin = activity.dp(12f)
        bottom.addView(torch, torchParams)
        torchButton = torch
        updateTorchButton()

        val footer = activity.madeByFooter(dark = true)
        val footerParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
        )
        bottom.addView(footer, footerParams)

        tv.surfaceTextureListener = object : TextureView.SurfaceTextureListener {
            override fun onSurfaceTextureAvailable(
                surfaceTexture: SurfaceTexture,
                width: Int,
                height: Int,
            ) {
                if (!closed.get() && !cameraPaused) openCamera(surfaceTexture)
            }

            override fun onSurfaceTextureSizeChanged(
                surfaceTexture: SurfaceTexture,
                width: Int,
                height: Int,
            ) {}

            override fun onSurfaceTextureDestroyed(surfaceTexture: SurfaceTexture): Boolean {
                cleanupCamera()
                return true
            }

            override fun onSurfaceTextureUpdated(surfaceTexture: SurfaceTexture) {}
        }
        if (tv.isAvailable && !cameraPaused) {
            tv.surfaceTexture?.let { openCamera(it) }
        }
        // Keep reference meaningful if gestures are not configured.
        if (!detectorsReady) {
            overlay.setOnTouchListener { _, _ -> false }
        }
    }

    private fun setupGestures(view: View): Boolean {
        val scaleDetector = ScaleGestureDetector(
            activity,
            object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
                override fun onScale(detector: ScaleGestureDetector): Boolean {
                    if (detector.scaleFactor != 1f) zoomBy(detector.scaleFactor)
                    return true
                }
            },
        )
        val tapDetector = GestureDetector(
            activity,
            object : GestureDetector.SimpleOnGestureListener() {
                override fun onSingleTapUp(e: MotionEvent): Boolean {
                    focusAt(e.x, e.y, view.width, view.height)
                    return true
                }

                override fun onDown(e: MotionEvent): Boolean = true
            },
        )
        view.setOnTouchListener { _, event ->
            scaleDetector.onTouchEvent(event)
            tapDetector.onTouchEvent(event)
            true
        }
        return true
    }

    private fun requestCameraPermission() {
        if (closed.get()) return
        try {
            activity.requestPermissions(arrayOf(Manifest.permission.CAMERA), TobiraUi.REQUEST_CAMERA)
        } catch (_: Throwable) {
        }
    }

    private fun handleBack() {
        if (closed.get()) return
        dismissInternal(notifyRust = true)
    }

    private fun dismissInternal(notifyRust: Boolean) {
        if (!closed.compareAndSet(false, true)) return
        mainHandler.removeCallbacksAndMessages(null)
        invalidHideRunnable?.let { mainHandler.removeCallbacks(it) }
        invalidHideRunnable = null
        cleanupCamera()
        dialog?.dismiss()
        dialog = null
        root = null
        if (notifyRust && !handled.get()) TobiraNative.onScannerClosed(requestId)
        TobiraUi.onScannerClosed(this)
    }

    private fun chooseSize(sizes: Array<Size>, targetW: Int, targetH: Int): Size {
        sizes.firstOrNull { it.width == targetW && it.height == targetH }?.let { return it }
        return sizes.minByOrNull { abs(it.width - targetW) + abs(it.height - targetH) }
            ?: Size(targetW, targetH)
    }

    private fun openCamera(surfaceTexture: SurfaceTexture) {
        if (closed.get() || cameraPaused || cameraDevice != null) return
        try {
            val manager = activity.getSystemService(Context.CAMERA_SERVICE) as CameraManager
            val ids = manager.cameraIdList
            if (ids.isEmpty()) return
            var chosen: String? = null
            for (id in ids) {
                val ch = manager.getCameraCharacteristics(id)
                if (ch.get(CameraCharacteristics.LENS_FACING) ==
                    CameraCharacteristics.LENS_FACING_BACK
                ) {
                    chosen = id
                    break
                }
            }
            if (chosen == null) chosen = ids[0]
            val ch = manager.getCameraCharacteristics(chosen)
            characteristics = ch
            sensorOrientation = ch.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 0
            hasFlash = ch.get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true
            maxZoom = (ch.get(CameraCharacteristics.SCALER_AVAILABLE_MAX_DIGITAL_ZOOM) ?: 1f)
                .coerceAtLeast(1f)
            zoomRatio = min(1.6f, maxZoom).coerceAtLeast(1f)
            activeArray = ch.get(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE)
            mainHandler.post {
                if (closed.get()) return@post
                torchButton?.visibility = if (hasFlash) View.VISIBLE else View.GONE
                updateTorchButton()
            }
            val map = ch.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP) ?: return
            val readerSizes = map.getOutputSizes(ImageFormat.YUV_420_888) ?: return
            val readerSize = chooseSize(readerSizes, 1280, 720)
            val previewSizes =
                map.getOutputSizes(SurfaceTexture::class.java) ?: readerSizes
            val previewSize = previewSizes.firstOrNull {
                it.width == readerSize.width && it.height == readerSize.height
            } ?: chooseSize(previewSizes, readerSize.width, readerSize.height)

            val thread = HandlerThread("tobira-scan")
            thread.start()
            backgroundThread = thread
            val handler = Handler(thread.looper)
            backgroundHandler = handler

            val reader = ImageReader.newInstance(
                readerSize.width,
                readerSize.height,
                ImageFormat.YUV_420_888,
                2,
            )
            imageReader = reader
            reader.setOnImageAvailableListener(
                object : ImageReader.OnImageAvailableListener {
                    override fun onImageAvailable(r: ImageReader) {
                        this@TobiraScanner.onImageAvailable(r)
                    }
                },
                handler,
            )

            surfaceTexture.setDefaultBufferSize(previewSize.width, previewSize.height)
            val surface = Surface(surfaceTexture)
            previewSurface = surface

            manager.openCamera(
                chosen,
                object : CameraDevice.StateCallback() {
                    override fun onOpened(camera: CameraDevice) {
                        if (closed.get() || cameraPaused) {
                            runCatching { camera.close() }
                            return
                        }
                        cameraDevice = camera
                        try {
                            val outputs = ArrayList<Surface>()
                            previewSurface?.let { outputs.add(it) }
                            imageReader?.surface?.let { outputs.add(it) }
                            if (outputs.size < 2) {
                                runCatching { camera.close() }
                                return
                            }
                            @Suppress("DEPRECATION")
                            camera.createCaptureSession(
                                outputs,
                                object : CameraCaptureSession.StateCallback() {
                                    override fun onConfigured(session: CameraCaptureSession) {
                                        if (closed.get() || cameraPaused) {
                                            runCatching { session.close() }
                                            return
                                        }
                                        captureSession = session
                                        try {
                                            session.setRepeatingRequest(
                                                buildCaptureRequest(camera),
                                                null,
                                                backgroundHandler,
                                            )
                                        } catch (_: Throwable) {
                                        }
                                    }

                                    override fun onConfigureFailed(session: CameraCaptureSession) {
                                        runCatching { session.close() }
                                    }
                                },
                                handler,
                            )
                        } catch (_: Throwable) {
                            runCatching { camera.close() }
                        }
                    }

                    override fun onDisconnected(camera: CameraDevice) {
                        runCatching { camera.close() }
                        if (cameraDevice === camera) cameraDevice = null
                    }

                    override fun onError(camera: CameraDevice, error: Int) {
                        runCatching { camera.close() }
                        if (cameraDevice === camera) cameraDevice = null
                    }
                },
                handler,
            )
        } catch (_: Throwable) {
            cleanupCamera()
        }
    }

    private fun cleanupCamera() {
        val reader = imageReader
        imageReader = null
        val session = captureSession
        captureSession = null
        val device = cameraDevice
        cameraDevice = null
        val surface = previewSurface
        previewSurface = null
        val thread = backgroundThread
        backgroundThread = null
        backgroundHandler = null
        runCatching { reader?.setOnImageAvailableListener(null, null) }
        runCatching { session?.close() }
        runCatching { device?.close() }
        runCatching { reader?.close() }
        runCatching { surface?.release() }
        runCatching { thread?.quitSafely() }
    }

    private fun buildCaptureRequest(device: CameraDevice): CaptureRequest {
        val builder = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
        previewSurface?.let { builder.addTarget(it) }
        imageReader?.surface?.let { builder.addTarget(it) }
        builder.set(CaptureRequest.CONTROL_MODE, CaptureRequest.CONTROL_MODE_AUTO)
        builder.set(
            CaptureRequest.CONTROL_AF_MODE,
            CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE,
        )
        if (hasFlash) {
            builder.set(
                CaptureRequest.FLASH_MODE,
                if (torchOn) CaptureRequest.FLASH_MODE_TORCH else CaptureRequest.FLASH_MODE_OFF,
            )
        }
        val crop = cropRegion()
        if (crop != null) builder.set(CaptureRequest.SCALER_CROP_REGION, crop)
        focusRect?.let { rect ->
            builder.set(CaptureRequest.CONTROL_AF_REGIONS, arrayOf(rect))
            builder.set(CaptureRequest.CONTROL_AE_REGIONS, arrayOf(rect))
        }
        return builder.build()
    }

    private fun cropRegion(): Rect? {
        val active = activeArray ?: return null
        if (zoomRatio <= 1.001f) return Rect(active)
        val cropW = (active.width() / zoomRatio).toInt().coerceAtLeast(1)
        val cropH = (active.height() / zoomRatio).toInt().coerceAtLeast(1)
        val left = (active.centerX() - cropW / 2).coerceIn(active.left, active.right - cropW)
        val top = (active.centerY() - cropH / 2).coerceIn(active.top, active.bottom - cropH)
        return Rect(left, top, left + cropW, top + cropH)
    }

    private fun updateRepeating() {
        val session = captureSession ?: return
        val device = cameraDevice ?: return
        try {
            session.setRepeatingRequest(buildCaptureRequest(device), null, backgroundHandler)
        } catch (_: Throwable) {
        }
    }

    private fun onImageAvailable(reader: ImageReader) {
        val image: Image = try {
            reader.acquireLatestImage()
        } catch (_: Throwable) {
            null
        } ?: return
        try {
            if (closed.get() || handled.get() || cameraPaused) return
            val width = image.width
            val height = image.height
            if (width <= 0 || height <= 0) return
            val plane = image.planes[0]
            val buffer = plane.buffer
            val rowStride = plane.rowStride
            val pixelStride = plane.pixelStride
            if (rowStride <= 0 || pixelStride <= 0) return
            val needed = (height - 1).toLong() * rowStride +
                (width - 1).toLong() * pixelStride + 1L
            if (needed <= 0L || needed > 64L * 1024L * 1024L) return
            val len = needed.toInt()
            val dup = buffer.duplicate()
            dup.rewind()
            if (dup.remaining() < len) return
            val bytes = ByteArray(len)
            dup.get(bytes, 0, len)
            val rotation = rotationDegrees()
            val raw = TobiraNative.decodeQr(
                bytes,
                width,
                height,
                rowStride,
                pixelStride,
                rotation,
            ) ?: return
            mainHandler.post {
                if (!closed.get() && !handled.get()) handleRaw(raw)
            }
        } catch (_: Throwable) {
        } finally {
            runCatching { image.close() }
        }
    }

    private fun rotationDegrees(): Int {
        val displayRotation = try {
            @Suppress("DEPRECATION")
            activity.windowManager.defaultDisplay.rotation
        } catch (_: Throwable) {
            Surface.ROTATION_0
        }
        val device = when (displayRotation) {
            Surface.ROTATION_90 -> 90
            Surface.ROTATION_180 -> 180
            Surface.ROTATION_270 -> 270
            else -> 0
        }
        val facing = characteristics?.get(CameraCharacteristics.LENS_FACING)
        return if (facing == CameraCharacteristics.LENS_FACING_FRONT) {
            (sensorOrientation + device) % 360
        } else {
            (sensorOrientation - device + 360) % 360
        }
    }

    private fun handleRaw(raw: String) {
        if (closed.get() || handled.get()) return
        if (TobiraNative.onScanned(requestId, raw)) {
            handled.set(true)
            textureView?.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            dismissInternal(notifyRust = false)
        } else {
            val now = SystemClock.elapsedRealtime()
            if (now - lastInvalidAt > 1200L) {
                lastInvalidAt = now
                showInvalid(label("invalid", label("defaultInvalid")))
            }
        }
    }

    private fun showInvalid(message: String) {
        val view = invalidView ?: return
        if (message.isEmpty()) return
        view.text = message
        view.visibility = View.VISIBLE
        view.alpha = 0f
        view.animate().cancel()
        view.animate().alpha(1f).setDuration(160L).start()
        invalidHideRunnable?.let { mainHandler.removeCallbacks(it) }
        val hide = Runnable {
            val target = invalidView ?: return@Runnable
            target.animate().cancel()
            target.animate().alpha(0f).setDuration(180L).withEndAction {
                target.visibility = View.GONE
            }.start()
        }
        invalidHideRunnable = hide
        mainHandler.postDelayed(hide, 3500L)
    }

    private fun toggleTorch() {
        if (!hasFlash || closed.get()) return
        torchOn = !torchOn
        updateTorchButton()
        backgroundHandler?.post { updateRepeating() }
    }

    private fun updateTorchButton() {
        val button = torchButton ?: return
        button.text = "⚡"
        button.contentDescription = label(if (torchOn) "torchOn" else "torchOff")
        button.background = if (torchOn) {
            activity.oval(TColors.accent)
        } else {
            activity.oval(0xCC131922.toInt(), 0x4DFFFFFF.toInt(), 1f)
        }
        button.setTextColor(if (torchOn) TColors.onAccent else Color.WHITE)
    }

    private fun zoomBy(factor: Float) {
        if (factor <= 0f) return
        zoomRatio = (zoomRatio * factor).coerceIn(1f, min(maxZoom, 5f))
        backgroundHandler?.post { updateRepeating() }
    }

    private fun focusAt(x: Float, y: Float, viewW: Int, viewH: Int) {
        if (viewW <= 0 || viewH <= 0) return
        val active = activeArray ?: return
        val u = (x / viewW).coerceIn(0f, 1f)
        val v = (y / viewH).coerceIn(0f, 1f)
        val sx: Float
        val sy: Float
        when (sensorOrientation) {
            90 -> {
                sx = v
                sy = 1f - u
            }
            180 -> {
                sx = 1f - u
                sy = 1f - v
            }
            270 -> {
                sx = 1f - v
                sy = u
            }
            else -> {
                sx = u
                sy = v
            }
        }
        val halfW = (active.width() * 0.08f).toInt().coerceAtLeast(1)
        val halfH = (active.height() * 0.08f).toInt().coerceAtLeast(1)
        val cx = (active.left + sx * active.width()).toInt()
        val cy = (active.top + sy * active.height()).toInt()
        val left = (cx - halfW).coerceIn(active.left, active.right - 1)
        val top = (cy - halfH).coerceIn(active.top, active.bottom - 1)
        val right = (cx + halfW).coerceIn(left + 1, active.right)
        val bottom = (cy + halfH).coerceIn(top + 1, active.bottom)
        val rect = MeteringRectangle(left, top, right - left, bottom - top, 1000)
        focusRect = rect
        backgroundHandler?.post {
            val session = captureSession ?: return@post
            val device = cameraDevice ?: return@post
            updateRepeating()
            try {
                val builder = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
                previewSurface?.let { builder.addTarget(it) }
                imageReader?.surface?.let { builder.addTarget(it) }
                builder.set(CaptureRequest.CONTROL_MODE, CaptureRequest.CONTROL_MODE_AUTO)
                builder.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_AUTO)
                builder.set(CaptureRequest.CONTROL_AF_REGIONS, arrayOf(rect))
                builder.set(CaptureRequest.CONTROL_AE_REGIONS, arrayOf(rect))
                builder.set(CaptureRequest.CONTROL_AF_TRIGGER, CaptureRequest.CONTROL_AF_TRIGGER_START)
                session.capture(builder.build(), null, backgroundHandler)
            } catch (_: Throwable) {
            }
        }
    }
}

/** Draws the scrim, viewfinder frame, animated scan line and corner brackets. */
private class ScannerOverlayView(context: Context) : View(context) {
    private val density = resources.displayMetrics.density
    private val startedAt = SystemClock.uptimeMillis()
    private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val path = Path()
    private val framePath = Path()
    private val frameRect = RectF()

    private fun dp(value: Float): Float = value * density

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return
        val elapsed = SystemClock.uptimeMillis() - startedAt
        val scan = (elapsed % 2200L) / 2200f
        val pulsePhase = (elapsed % 2600L) / 1300f
        val triangle = if (pulsePhase <= 1f) pulsePhase else 2f - pulsePhase
        val pulse = 0.72f + 0.28f * triangle

        val frame = min(
            min(w - dp(56f), dp(312f)),
            h * 0.46f,
        ).coerceAtLeast(dp(160f))
        val left = (w - frame) / 2f
        val top = h * 0.45f - frame / 2f
        val radius = dp(28f)
        val right = left + frame
        val bottom = top + frame

        // Soft top and bottom scrims keep the glass chrome readable over the camera feed.
        fillPaint.shader = LinearGradient(
            0f,
            0f,
            0f,
            dp(150f),
            Color.argb(140, 0, 0, 0),
            Color.TRANSPARENT,
            Shader.TileMode.CLAMP,
        )
        canvas.drawRect(0f, 0f, w, dp(150f), fillPaint)
        fillPaint.shader = LinearGradient(
            0f,
            h - dp(190f),
            0f,
            h,
            Color.TRANSPARENT,
            Color.argb(158, 0, 0, 0),
            Shader.TileMode.CLAMP,
        )
        canvas.drawRect(0f, h - dp(190f), w, h, fillPaint)
        fillPaint.shader = null

        frameRect.set(left, top, right, bottom)
        framePath.reset()
        framePath.addRoundRect(frameRect, radius, radius, Path.Direction.CW)
        path.reset()
        path.fillType = Path.FillType.EVEN_ODD
        path.addRect(0f, 0f, w, h, Path.Direction.CW)
        path.addRoundRect(frameRect, radius, radius, Path.Direction.CW)
        fillPaint.color = 0x9E05070A.toInt()
        canvas.drawPath(path, fillPaint)

        strokePaint.color = 0x29FFFFFF
        strokePaint.strokeWidth = dp(1f)
        canvas.drawRoundRect(frameRect, radius, radius, strokePaint)
        strokePaint.color = 0x47FFFFFF
        strokePaint.strokeWidth = dp(1.5f)
        canvas.drawRoundRect(frameRect, radius, radius, strokePaint)

        val arm = frame * 0.17f
        val corners = arrayOf(
            floatArrayOf(left, top, 1f, 1f),
            floatArrayOf(right, top, -1f, 1f),
            floatArrayOf(left, bottom, 1f, -1f),
            floatArrayOf(right, bottom, -1f, -1f),
        )
        for (c in corners) {
            val cx = c[0]
            val cy = c[1]
            val sx = c[2]
            val sy = c[3]
            path.reset()
            path.moveTo(cx + sx * arm, cy)
            path.lineTo(cx + sx * radius, cy)
            path.quadTo(cx, cy, cx, cy + sy * radius)
            path.lineTo(cx, cy + sy * arm)
            strokePaint.shader = null
            strokePaint.color = Color.argb((0.20f * pulse * 255f).toInt(), 203, 169, 106)
            strokePaint.strokeWidth = dp(12f)
            canvas.drawPath(path, strokePaint)
            strokePaint.shader = LinearGradient(
                left,
                top,
                right,
                bottom,
                0xFFFFE3B0.toInt(),
                0xFFCBA96A.toInt(),
                Shader.TileMode.CLAMP,
            )
            strokePaint.color = Color.argb((pulse * 255f).toInt(), 255, 255, 255)
            strokePaint.strokeWidth = dp(4f)
            canvas.drawPath(path, strokePaint)
            strokePaint.shader = null
        }

        canvas.save()
        canvas.clipPath(framePath)
        val inset = dp(4f)
        val y = top + inset + scan * (frame - 2f * inset)
        val band = dp(26f)
        fillPaint.shader = LinearGradient(
            0f,
            y - band,
            0f,
            y + band,
            intArrayOf(
                Color.TRANSPARENT,
                Color.argb(66, 203, 169, 106),
                Color.TRANSPARENT,
            ),
            floatArrayOf(0f, 0.5f, 1f),
            Shader.TileMode.CLAMP,
        )
        canvas.drawRect(left, y - band, right, y + band, fillPaint)
        fillPaint.shader = null
        fillPaint.shader = LinearGradient(
            left,
            0f,
            right,
            0f,
            intArrayOf(
                Color.TRANSPARENT,
                0xFFFFE6BA.toInt(),
                0xFFFFF4E0.toInt(),
                0xFFFFE6BA.toInt(),
                Color.TRANSPARENT,
            ),
            floatArrayOf(0f, 0.25f, 0.5f, 0.75f, 1f),
            Shader.TileMode.CLAMP,
        )
        canvas.drawRect(left, y - dp(1.25f), right, y + dp(1.25f), fillPaint)
        fillPaint.shader = null
        canvas.restore()

        postInvalidateOnAnimation()
    }
}
