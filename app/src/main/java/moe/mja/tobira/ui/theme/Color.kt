package moe.mja.tobira.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color

@Immutable
data class TobiraColors(
    val canvas: Color,
    val surface: Color,
    val raised: Color,
    val hairline: Color,
    val text: Color,
    val secondary: Color,
    val muted: Color,
    val accent: Color,
    val accentPressed: Color,
    val onAccent: Color,
    val accentSoft: Color,
    val success: Color,
    val danger: Color,
    val onDanger: Color,
    val dangerSoft: Color,
    val scrim: Color,
    val swipeTray: Color,
)

// Midnight Ink + Muted Brass. Brass stays the only accent hue; red is reserved for destructive actions.
val StandardColors = TobiraColors(
    canvas = Color(0xFF0B1017),
    surface = Color(0xFF121923),
    raised = Color(0xFF1A2330),
    hairline = Color(0xFF263140),
    text = Color(0xFFF1EFE9),
    secondary = Color(0xFF9BA7B4),
    muted = Color(0xFF6F7B89),
    accent = Color(0xFFCBA96A),
    accentPressed = Color(0xFFB08F54),
    onAccent = Color(0xFF1A1408),
    accentSoft = Color(0x24CBA96A),
    success = Color(0xFF69B18D),
    danger = Color(0xFFD96C63),
    onDanger = Color(0xFF1A1408),
    dangerSoft = Color(0x1FD96C63),
    scrim = Color(0xCC06090D),
    swipeTray = Color(0xFF2B2418),
)

// True-black OLED variant with slightly lifted surfaces and brighter secondary text so contrast holds.
val OledColors = TobiraColors(
    canvas = Color(0xFF000000),
    surface = Color(0xFF070A0E),
    raised = Color(0xFF11161D),
    hairline = Color(0xFF212A36),
    text = Color(0xFFF1EFE9),
    secondary = Color(0xFFA7B1BD),
    muted = Color(0xFF76828F),
    accent = Color(0xFFCBA96A),
    accentPressed = Color(0xFFB08F54),
    onAccent = Color(0xFF1A1408),
    accentSoft = Color(0x29CBA96A),
    success = Color(0xFF74BD98),
    danger = Color(0xFFE27A70),
    onDanger = Color(0xFF1A1408),
    dangerSoft = Color(0x24E27A70),
    scrim = Color(0xCC000000),
    swipeTray = Color(0xFF221D13),
)

val LocalTobiraColors = staticCompositionLocalOf { StandardColors }
