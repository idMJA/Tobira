package moe.mja.tobira.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider

@Composable
fun TobiraTheme(
    oled: Boolean = false,
    content: @Composable () -> Unit,
) {
    val colors = if (oled) OledColors else StandardColors
    val scheme = darkColorScheme(
        primary = colors.accent,
        onPrimary = colors.onAccent,
        primaryContainer = colors.accentSoft,
        onPrimaryContainer = colors.accent,
        secondary = colors.accent,
        onSecondary = colors.onAccent,
        secondaryContainer = colors.raised,
        onSecondaryContainer = colors.text,
        tertiary = colors.success,
        onTertiary = colors.onAccent,
        background = colors.canvas,
        onBackground = colors.text,
        surface = colors.surface,
        onSurface = colors.text,
        surfaceVariant = colors.raised,
        onSurfaceVariant = colors.secondary,
        surfaceTint = colors.surface,
        surfaceContainerLowest = colors.canvas,
        surfaceContainerLow = colors.surface,
        surfaceContainer = colors.surface,
        surfaceContainerHigh = colors.raised,
        surfaceContainerHighest = colors.raised,
        outline = colors.hairline,
        outlineVariant = colors.hairline,
        error = colors.danger,
        onError = colors.onDanger,
        errorContainer = colors.dangerSoft,
        onErrorContainer = colors.danger,
        scrim = colors.scrim,
    )
    CompositionLocalProvider(LocalTobiraColors provides colors) {
        MaterialTheme(
            colorScheme = scheme,
            typography = TobiraTypography,
            content = content,
        )
    }
}
