package moe.mja.tobira.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import moe.mja.tobira.ui.theme.LocalTobiraColors

/** Flat canvas behind every screen; OLED switches it to true black via the theme. */
@Composable
fun AmbientBackdrop() {
    val colors = LocalTobiraColors.current
    Box(modifier = Modifier.fillMaxSize().background(colors.canvas))
}

@Composable
fun PrimaryActionButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    compact: Boolean = false,
) {
    val colors = LocalTobiraColors.current
    Button(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier.height(if (compact) 42.dp else 50.dp),
        shape = RoundedCornerShape(if (compact) 12.dp else 14.dp),
        colors = ButtonDefaults.buttonColors(
            containerColor = colors.accent,
            contentColor = colors.onAccent,
            disabledContainerColor = colors.raised,
            disabledContentColor = colors.muted,
        ),
        contentPadding = PaddingValues(horizontal = if (compact) 14.dp else 20.dp),
    ) {
        Text(
            text,
            style = if (compact) MaterialTheme.typography.labelMedium else MaterialTheme.typography.labelLarge,
            fontWeight = FontWeight.SemiBold,
        )
    }
}

@Composable
fun SecondaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    danger: Boolean = false,
    compact: Boolean = false,
) {
    val colors = LocalTobiraColors.current
    val tint = if (danger) colors.danger else colors.text
    OutlinedButton(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier.height(if (compact) 42.dp else 50.dp),
        shape = RoundedCornerShape(if (compact) 12.dp else 14.dp),
        border = BorderStroke(1.dp, if (danger) colors.dangerSoft else colors.hairline),
        colors = ButtonDefaults.outlinedButtonColors(
            containerColor = colors.surface,
            contentColor = tint,
            disabledContainerColor = colors.surface,
            disabledContentColor = colors.muted,
        ),
        contentPadding = PaddingValues(horizontal = if (compact) 14.dp else 20.dp),
    ) {
        Text(
            text,
            style = if (compact) MaterialTheme.typography.labelMedium else MaterialTheme.typography.labelLarge,
            fontWeight = FontWeight.Medium,
        )
    }
}

@Composable
fun Modifier.cardSurface(shape: Shape = RoundedCornerShape(16.dp)): Modifier {
    val colors = LocalTobiraColors.current
    return this.clip(shape).background(colors.surface).border(1.dp, colors.hairline, shape)
}

/** Small brand signature shown at the bottom of every screen. */
@Composable
fun MadeByFooter(
    modifier: Modifier = Modifier,
    textColor: Color = LocalTobiraColors.current.muted,
    brandColor: Color = LocalTobiraColors.current.accent,
) {
    Text(
        text = buildAnnotatedString {
            append("made by ")
            withStyle(SpanStyle(color = brandColor, fontWeight = FontWeight.Medium)) {
                append("mja.moe")
            }
        },
        style = MaterialTheme.typography.labelSmall.copy(letterSpacing = 0.3.sp),
        color = textColor,
        textAlign = TextAlign.Center,
        modifier = modifier.fillMaxWidth(),
    )
}
