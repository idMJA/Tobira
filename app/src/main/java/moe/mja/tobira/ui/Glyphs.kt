package moe.mja.tobira.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import moe.mja.tobira.R
import androidx.compose.ui.unit.dp

@Composable
fun QrGlyph(color: Color, modifier: Modifier = Modifier) {
    Canvas(modifier = modifier) {
        val unit = size.minDimension / 24f
        fun finder(x: Float, y: Float) {
            drawRoundRect(
                color = color,
                topLeft = Offset(x * unit, y * unit),
                size = Size(8f * unit, 8f * unit),
                cornerRadius = CornerRadius(1.4f * unit),
                style = Stroke(width = 1.9f * unit),
            )
            drawRoundRect(
                color = color,
                topLeft = Offset((x + 2.9f) * unit, (y + 2.9f) * unit),
                size = Size(2.2f * unit, 2.2f * unit),
                cornerRadius = CornerRadius(0.6f * unit),
            )
        }
        finder(1f, 1f)
        finder(15f, 1f)
        finder(1f, 15f)
        val modules = listOf(
            11.5f to 2.5f, 14.5f to 2f, 14.5f to 5f, 18f to 2f, 20.5f to 4f, 18.5f to 5.5f,
            11.5f to 5.5f, 12.5f to 8.5f, 16f to 9f, 19.5f to 9f, 21.5f to 9f,
            12f to 12f, 15f to 12.5f, 18f to 13.5f, 20.5f to 13f, 13.5f to 15.5f,
            17f to 16.5f, 21f to 17f, 11.5f to 18f, 14.5f to 19.5f, 18.5f to 20.5f,
            12f to 21.5f, 21.5f to 21f, 16f to 22f, 5f to 11.5f, 8.5f to 12f, 2.5f to 11.5f,
        )
        modules.forEach { (x, y) ->
            drawRoundRect(
                color = color,
                topLeft = Offset(x * unit, y * unit),
                size = Size(2.1f * unit, 2.1f * unit),
                cornerRadius = CornerRadius(0.6f * unit),
            )
        }
    }
}

@Composable
fun BoltGlyph(color: Color, modifier: Modifier = Modifier) {
    Canvas(modifier = modifier) {
        val unit = size.minDimension / 24f
        val path = Path().apply {
            moveTo(13.2f * unit, 1.8f * unit)
            lineTo(4.2f * unit, 13.6f * unit)
            lineTo(10.8f * unit, 13.6f * unit)
            lineTo(9.8f * unit, 22.2f * unit)
            lineTo(19.4f * unit, 9.8f * unit)
            lineTo(12.6f * unit, 9.8f * unit)
            close()
        }
        drawPath(path, color = color)
    }
}

@Composable
fun CameraGlyph(color: Color, modifier: Modifier = Modifier) {
    Canvas(modifier = modifier) {
        val unit = size.minDimension / 24f
        val stroke = 1.8f * unit
        val body = Path().apply {
            moveTo(3f * unit, 8.2f * unit)
            lineTo(7.2f * unit, 8.2f * unit)
            lineTo(8.8f * unit, 5.6f * unit)
            lineTo(15.2f * unit, 5.6f * unit)
            lineTo(16.8f * unit, 8.2f * unit)
            lineTo(21f * unit, 8.2f * unit)
        }
        drawPath(body, color = color, style = Stroke(width = stroke, cap = StrokeCap.Round))
        drawRoundRect(
            color = color,
            topLeft = Offset(3f * unit, 8.2f * unit),
            size = Size(18f * unit, 12.4f * unit),
            cornerRadius = CornerRadius(2.8f * unit),
            style = Stroke(width = stroke),
        )
        drawCircle(
            color = color,
            radius = 3.7f * unit,
            center = Offset(12f * unit, 14.4f * unit),
            style = Stroke(width = stroke),
        )
    }
}

/**
 * Tobira brand mark: golden torii keyhole emblem, sized by [modifier] (square).
 */
@Composable
fun TobiraMark(modifier: Modifier = Modifier) {
    Image(
        painter = painterResource(R.drawable.tobira_mark),
        contentDescription = null,
        modifier = modifier,
    )
}

@Composable
fun BrandLockup(size: Dp = 30.dp) {
    TobiraMark(modifier = Modifier.size(size))
}
