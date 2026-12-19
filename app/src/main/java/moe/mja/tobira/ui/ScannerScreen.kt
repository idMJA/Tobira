package moe.mja.tobira.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.Camera
import androidx.camera.core.CameraControl
import androidx.camera.core.CameraSelector
import androidx.camera.core.ExperimentalGetImage
import androidx.camera.core.FocusMeteringAction
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.mlkit.vision.barcode.BarcodeScannerOptions
import com.google.mlkit.vision.barcode.BarcodeScanning
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.common.InputImage
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference
import kotlinx.coroutines.delay
import moe.mja.tobira.i18n.LocalStrings
import moe.mja.tobira.ui.theme.LocalTobiraColors
import moe.mja.tobira.ui.theme.StandardColors
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween

@Composable
fun ScannerScreen(
    title: String,
    hint: String,
    parse: (String) -> Any?,
    onBack: () -> Unit,
    onResult: (Any) -> Unit,
    invalidMessage: ((String) -> String)? = null,
) {
    val context = LocalContext.current
    val s = LocalStrings.current
    val invalidFor: (String) -> String = invalidMessage ?: { s.scannerDefaultInvalid }
    val haptic = LocalHapticFeedback.current
    val session = remember { ScannerCamera() }
    var hasPermission by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
        )
    }
    var invalidHint by remember { mutableStateOf<String?>(null) }
    var torchOn by remember { mutableStateOf(false) }
    var torchControl by remember { mutableStateOf<CameraControl?>(null) }
    var hasFlash by remember { mutableStateOf(false) }

    val permissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted -> hasPermission = granted }

    LaunchedEffect(Unit) {
        if (!hasPermission) permissionLauncher.launch(Manifest.permission.CAMERA)
    }

    LaunchedEffect(invalidHint) {
        if (invalidHint != null) {
            delay(3500)
            invalidHint = null
        }
    }

    LaunchedEffect(torchOn, torchControl) {
        runCatching { torchControl?.enableTorch(torchOn) }
    }

    if (!hasPermission) {
        ScannerPermission(onBack = onBack, onRequest = { permissionLauncher.launch(Manifest.permission.CAMERA) })
        return
    }

    Box(modifier = Modifier.fillMaxSize().background(Color.Black)) {
        CameraPreview(
            modifier = Modifier.fillMaxSize(),
            parse = parse,
            invalidMessage = invalidFor,
            onDecoded = { _, parsed ->
                invalidHint = null
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                onResult(parsed)
            },
            onInvalid = { invalidHint = it },
            onBound = { camera, previewView ->
                session.attach(camera, previewView)
                torchControl = camera.cameraControl
                hasFlash = camera.cameraInfo.hasFlashUnit()
            },
        )
        ScannerOverlay(
            title = title,
            hint = hint,
            invalidHint = invalidHint,
            torchOn = torchOn,
            hasFlash = hasFlash,
            onBack = onBack,
            onToggleTorch = { torchOn = !torchOn },
            onTapFocus = { x, y -> session.focusAt(x, y) },
            onZoom = { factor -> session.zoomBy(factor) },
        )
    }
}

private class ScannerCamera {
    private var camera: Camera? = null
    private var previewView: PreviewView? = null
    private var zoom = 1f

    fun attach(camera: Camera, previewView: PreviewView) {
        this.camera = camera
        this.previewView = previewView
        val state = camera.cameraInfo.zoomState.value
        if (state != null) {
            zoom = minOf(1.6f, state.maxZoomRatio).coerceAtLeast(1f)
            if (zoom > 1f) runCatching { camera.cameraControl.setZoomRatio(zoom) }
        } else {
            runCatching { camera.cameraControl.setLinearZoom(0.1f) }
            zoom = 1.35f
        }
    }

    fun zoomBy(factor: Float) {
        val cam = camera ?: return
        val state = cam.cameraInfo.zoomState.value ?: return
        val current = state.zoomRatio.takeIf { it > 0f } ?: zoom
        zoom = (current * factor).coerceIn(1f, minOf(state.maxZoomRatio, 5f))
        runCatching { cam.cameraControl.setZoomRatio(zoom) }
    }

    fun focusAt(x: Float, y: Float) {
        val cam = camera ?: return
        val view = previewView ?: return
        runCatching {
            val point = view.meteringPointFactory.createPoint(x, y)
            val action = FocusMeteringAction.Builder(
                point,
                FocusMeteringAction.FLAG_AF or FocusMeteringAction.FLAG_AE,
            ).setAutoCancelDuration(3, TimeUnit.SECONDS).build()
            cam.cameraControl.startFocusAndMetering(action)
        }
    }
}

@Composable
private fun ScannerPermission(onBack: () -> Unit, onRequest: () -> Unit) {
    val s = LocalStrings.current
    Box(modifier = Modifier.fillMaxSize()) {
        AmbientBackdrop()
        Column(
            modifier = Modifier
                .align(Alignment.Center)
                .fillMaxWidth()
                .padding(horizontal = 24.dp)
                .cardSurface(RoundedCornerShape(24.dp))
                .padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Box(
                modifier = Modifier
                    .size(58.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.primary.copy(alpha = 0.14f))
                    .border(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.35f), CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                CameraGlyph(color = MaterialTheme.colorScheme.primary, modifier = Modifier.size(28.dp))
            }
            Spacer(Modifier.height(16.dp))
            Text(s.scannerPermissionTitle, style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.height(6.dp))
            Text(
                s.scannerPermissionBody,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(20.dp))
            PrimaryActionButton(
                text = s.scannerAllowCamera,
                onClick = onRequest,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(4.dp))
            TextButton(onClick = onBack) { Text(s.back) }
        }
        MadeByFooter(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .windowInsetsPadding(WindowInsets.navigationBars)
                .padding(bottom = 12.dp),
        )
    }
}

@Composable
private fun ScannerOverlay(
    title: String,
    hint: String,
    invalidHint: String?,
    torchOn: Boolean,
    hasFlash: Boolean,
    onBack: () -> Unit,
    onToggleTorch: () -> Unit,
    onTapFocus: (Float, Float) -> Unit,
    onZoom: (Float) -> Unit,
) {
    val s = LocalStrings.current
    val colors = LocalTobiraColors.current
    val currentTapFocus by rememberUpdatedState(onTapFocus)
    val currentZoom by rememberUpdatedState(onZoom)
    val transition = rememberInfiniteTransition(label = "scanner")
    val scan by transition.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 2200, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "scanLine",
    )
    val pulse by transition.animateFloat(
        initialValue = 0.72f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1300, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "pulse",
    )

    Box(
        modifier = Modifier
            .fillMaxSize()
            .pointerInput(Unit) {
                detectTapGestures { offset -> currentTapFocus(offset.x, offset.y) }
            }
            .pointerInput(Unit) {
                detectTransformGestures { _, _, zoomChange, _ ->
                    if (zoomChange != 1f) currentZoom(zoomChange)
                }
            },
    ) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val framePx = minOf(
                size.width - 56.dp.toPx(),
                312.dp.toPx(),
                size.height * 0.46f,
            ).coerceAtLeast(160.dp.toPx())
            val left = (size.width - framePx) / 2f
            val top = size.height * 0.45f - framePx / 2f
            val radius = 28.dp.toPx()
            val frameRect = RoundRect(
                left = left,
                top = top,
                right = left + framePx,
                bottom = top + framePx,
                cornerRadius = CornerRadius(radius, radius),
            )
            val framePath = Path().apply { addRoundRect(frameRect) }

            // Soft top and bottom scrims keep the glass chrome readable over any camera feed.
            drawRect(
                Brush.verticalGradient(
                    colors = listOf(Color.Black.copy(alpha = 0.55f), Color.Transparent),
                    startY = 0f,
                    endY = 150.dp.toPx(),
                )
            )
            drawRect(
                Brush.verticalGradient(
                    colors = listOf(Color.Transparent, Color.Black.copy(alpha = 0.62f)),
                    startY = size.height - 190.dp.toPx(),
                    endY = size.height,
                )
            )

            val scrim = Path().apply {
                fillType = PathFillType.EvenOdd
                addRect(Rect(0f, 0f, size.width, size.height))
                addRoundRect(frameRect)
            }
            drawPath(scrim, Color(0x9E05070A))

            drawRoundRect(
                color = Color.White.copy(alpha = 0.16f),
                topLeft = Offset(left, top),
                size = Size(framePx, framePx),
                cornerRadius = CornerRadius(radius, radius),
                style = Stroke(width = 1.dp.toPx()),
            )
            drawRoundRect(
                brush = Brush.linearGradient(
                    colors = listOf(Color.White.copy(alpha = 0.28f), Color.Transparent),
                    start = Offset(left, top),
                    end = Offset(left + framePx * 0.6f, top + framePx * 0.6f),
                ),
                topLeft = Offset(left, top),
                size = Size(framePx, framePx),
                cornerRadius = CornerRadius(radius, radius),
                style = Stroke(width = 1.5.dp.toPx()),
            )

            val arm = framePx * 0.17f
            val strokeWidth = 4.dp.toPx()
            val right = left + framePx
            val bottom = top + framePx
            fun bracket(cx: Float, cy: Float, sx: Float, sy: Float) = Path().apply {
                moveTo(cx + sx * arm, cy)
                lineTo(cx + sx * radius, cy)
                quadraticTo(cx, cy, cx, cy + sy * radius)
                lineTo(cx, cy + sy * arm)
            }
            val brackets = listOf(
                bracket(left, top, 1f, 1f),
                bracket(right, top, -1f, 1f),
                bracket(left, bottom, 1f, -1f),
                bracket(right, bottom, -1f, -1f),
            )
            brackets.forEach { path ->
                drawPath(
                    path = path,
                    color = colors.accent.copy(alpha = 0.20f * pulse),
                    style = Stroke(width = strokeWidth * 3f, cap = StrokeCap.Round, join = StrokeJoin.Round),
                )
            }
            val bracketBrush = Brush.linearGradient(
                colors = listOf(Color(0xFFFFE3B0), colors.accent),
                start = Offset(left, top),
                end = Offset(right, bottom),
            )
            brackets.forEach { path ->
                drawPath(
                    path = path,
                    brush = bracketBrush,
                    alpha = pulse,
                    style = Stroke(width = strokeWidth, cap = StrokeCap.Round, join = StrokeJoin.Round),
                )
            }

            clipPath(framePath) {
                val inset = 4.dp.toPx()
                val y = top + inset + scan * (framePx - 2 * inset)
                val band = 26.dp.toPx()
                drawRect(
                    brush = Brush.verticalGradient(
                        colors = listOf(Color.Transparent, colors.accent.copy(alpha = 0.26f), Color.Transparent),
                        startY = y - band,
                        endY = y + band,
                    ),
                    topLeft = Offset(left, y - band),
                    size = Size(framePx, band * 2),
                )
                drawRect(
                    brush = Brush.horizontalGradient(
                        colors = listOf(
                            Color.Transparent,
                            Color(0xFFFFE6BA),
                            Color(0xFFFFF4E0),
                            Color(0xFFFFE6BA),
                            Color.Transparent,
                        ),
                        startX = left,
                        endX = right,
                    ),
                    topLeft = Offset(left, y - 1.25.dp.toPx()),
                    size = Size(framePx, 2.5.dp.toPx()),
                )
            }
        }

        Row(
            modifier = Modifier
                .align(Alignment.TopStart)
                .windowInsetsPadding(WindowInsets.statusBars)
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(46.dp)
                    .darkGlass(CircleShape)
                    .clickable(onClick = onBack),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    Icons.AutoMirrored.Filled.ArrowBack,
                    contentDescription = s.back,
                    tint = Color.White,
                )
            }
            Spacer(Modifier.width(12.dp))
            Column {
                Text(title, style = MaterialTheme.typography.titleMedium, color = Color.White)
                Text(
                    s.scannerZoomHint,
                    style = MaterialTheme.typography.labelSmall,
                    color = Color.White.copy(alpha = 0.72f),
                )
            }
        }

        Column(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .windowInsetsPadding(WindowInsets.navigationBars)
                .padding(horizontal = 24.dp, vertical = 22.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            AnimatedVisibility(
                visible = invalidHint != null,
                enter = fadeIn() + slideInVertically { it / 3 },
                exit = fadeOut() + slideOutVertically { it / 3 },
            ) {
                Text(
                    invalidHint.orEmpty(),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Color(0xFFFFC2B8),
                    textAlign = TextAlign.Center,
                    modifier = Modifier
                        .darkGlass(RoundedCornerShape(18.dp), danger = true)
                        .padding(horizontal = 16.dp, vertical = 11.dp),
                )
            }
            Text(
                hint,
                style = MaterialTheme.typography.bodyMedium,
                color = Color.White.copy(alpha = 0.92f),
                textAlign = TextAlign.Center,
                modifier = Modifier
                    .darkGlass(RoundedCornerShape(18.dp))
                    .padding(horizontal = 16.dp, vertical = 11.dp),
            )
            if (hasFlash) {
                Box(
                    modifier = Modifier
                        .size(54.dp)
                        .then(if (torchOn) Modifier.torchOnGlass(CircleShape) else Modifier.darkGlass(CircleShape))
                        .clickable(
                            onClickLabel = if (torchOn) s.scannerTorchOn else s.scannerTorchOff,
                            onClick = onToggleTorch,
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    BoltGlyph(
                        color = if (torchOn) colors.onAccent else Color.White,
                        modifier = Modifier.size(24.dp),
                    )
                }
            }
            MadeByFooter(
                textColor = Color.White.copy(alpha = 0.62f),
                brandColor = colors.accent,
            )
        }
    }
}

private fun Modifier.darkGlass(
    shape: Shape = RoundedCornerShape(18.dp),
    danger: Boolean = false,
): Modifier {
    val fill = if (danger) {
        Brush.verticalGradient(listOf(Color(0xD93A1713), Color(0xBF28100D)))
    } else {
        Brush.verticalGradient(listOf(Color(0xBD131922), Color(0x9910141A)))
    }
    val edge = if (danger) {
        Brush.linearGradient(listOf(StandardColors.danger.copy(alpha = 0.6f), StandardColors.danger.copy(alpha = 0.12f)))
    } else {
        Brush.linearGradient(listOf(Color.White.copy(alpha = 0.30f), Color.White.copy(alpha = 0.05f)))
    }
    return this
        .shadow(10.dp, shape, clip = false, ambientColor = Color.Black.copy(alpha = 0.4f), spotColor = Color.Black.copy(alpha = 0.5f))
        .clip(shape)
        .background(fill)
        .border(1.dp, edge, shape)
}

private fun Modifier.torchOnGlass(shape: Shape): Modifier = this
    .shadow(12.dp, shape, clip = false, ambientColor = StandardColors.accent.copy(alpha = 0.5f), spotColor = StandardColors.accent.copy(alpha = 0.6f))
    .clip(shape)
    .background(Brush.linearGradient(listOf(Color(0xFFD9BC85), StandardColors.accent)))
    .border(1.dp, Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.6f), Color.Transparent)), shape)

@androidx.annotation.OptIn(ExperimentalGetImage::class)
@Composable
private fun CameraPreview(
    modifier: Modifier = Modifier,
    parse: (String) -> Any?,
    invalidMessage: (String) -> String,
    onDecoded: (String, Any) -> Unit,
    onInvalid: (String) -> Unit,
    onBound: (Camera, PreviewView) -> Unit,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val previewView = remember {
        PreviewView(context).apply {
            scaleType = PreviewView.ScaleType.FILL_CENTER
        }
    }
    val analysisExecutor = remember { Executors.newSingleThreadExecutor() }
    val mainExecutor = remember { ContextCompat.getMainExecutor(context) }
    val handled = remember { AtomicBoolean(false) }
    val lastInvalidAt = remember { AtomicLong(0L) }
    val boundCamera = remember { AtomicReference<Camera?>(null) }
    val scanner = remember {
        BarcodeScanning.getClient(
            BarcodeScannerOptions.Builder()
                .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
                .build()
        )
    }

    DisposableEffect(Unit) {
        onDispose {
            runCatching { boundCamera.get()?.cameraControl?.enableTorch(false) }
            runCatching { boundCamera.get()?.cameraControl?.cancelFocusAndMetering() }
            runCatching { scanner.close() }
            runCatching { ProcessCameraProvider.getInstance(context).get().unbindAll() }
            analysisExecutor.shutdown()
        }
    }

    AndroidView(
        factory = { previewView },
        modifier = modifier,
        update = { view ->
            if (view.tag != null) return@AndroidView
            view.tag = "binding"
            val future = ProcessCameraProvider.getInstance(context)
            future.addListener({
                try {
                    val provider = future.get()
                    val preview = Preview.Builder().build().also { it.surfaceProvider = view.surfaceProvider }
                    val resolution = ResolutionSelector.Builder()
                        .setResolutionStrategy(
                            ResolutionStrategy(
                                android.util.Size(1280, 720),
                                ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER,
                            )
                        )
                        .build()
                    val analysis = ImageAnalysis.Builder()
                        .setResolutionSelector(resolution)
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .build()
                    analysis.setAnalyzer(analysisExecutor) { proxy ->
                        if (handled.get()) {
                            proxy.close()
                            return@setAnalyzer
                        }
                        val media = proxy.image
                        if (media == null) {
                            proxy.close()
                            return@setAnalyzer
                        }
                        val input = InputImage.fromMediaImage(media, proxy.imageInfo.rotationDegrees)
                        scanner.process(input)
                            .addOnSuccessListener(mainExecutor) { barcodes ->
                                if (handled.get()) return@addOnSuccessListener
                                val raw = barcodes.firstNotNullOfOrNull { it.rawValue } ?: return@addOnSuccessListener
                                val parsed = parse(raw)
                                if (parsed == null) {
                                    val now = System.currentTimeMillis()
                                    if (now - lastInvalidAt.get() > 1200) {
                                        lastInvalidAt.set(now)
                                        onInvalid(invalidMessage(raw))
                                    }
                                } else if (handled.compareAndSet(false, true)) {
                                    onDecoded(raw, parsed)
                                }
                            }
                            .addOnCompleteListener(mainExecutor) { proxy.close() }
                    }
                    provider.unbindAll()
                    val camera = provider.bindToLifecycle(
                        lifecycleOwner,
                        CameraSelector.DEFAULT_BACK_CAMERA,
                        preview,
                        analysis,
                    )
                    boundCamera.set(camera)
                    onBound(camera, view)
                } catch (_: Exception) {
                }
            }, mainExecutor)
        },
    )
}
