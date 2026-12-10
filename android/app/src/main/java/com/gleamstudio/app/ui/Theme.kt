package com.gleamstudio.app.ui

import android.app.Activity
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat

val GleamAccent = Color(0xFFEC5E00)

/** 卡片 / 面板圆角 */
val GleamRadius = 12.dp

/** 最小触控热区（移动端规范 44dp；所有可点元素的有效区域不得小于它） */
val GleamTouch = 44.dp

private val GleamDarkColors = darkColorScheme(
    primary = GleamAccent,
    onPrimary = Color.White,
    primaryContainer = Color(0xFF3A1F0D),
    onPrimaryContainer = Color(0xFFFFD8C2),
    secondary = GleamAccent,
    onSecondary = Color.White,
    secondaryContainer = Color(0x2EEC5E00),
    onSecondaryContainer = GleamAccent,
    tertiary = Color(0xFF8C929C),
    background = Color(0xFF111113),
    surface = Color(0xFF18181B),
    surfaceVariant = Color(0xFF222226),
    surfaceContainerLowest = Color(0xFF0E0E10),
    surfaceContainerLow = Color(0xFF151518),
    surfaceContainer = Color(0xFF18181B),
    surfaceContainerHigh = Color(0xFF222226),
    surfaceContainerHighest = Color(0xFF2A2B30),
    onBackground = Color(0xFFF4F4F6),
    onSurface = Color(0xFFF4F4F6),
    onSurfaceVariant = Color(0xFFB0B4BC),
    outline = Color(0xFF34353C),
    outlineVariant = Color(0xFF26272D)
)

private val GleamLightColors = lightColorScheme(
    primary = GleamAccent,
    onPrimary = Color.White,
    primaryContainer = Color(0xFFFFE5D4),
    onPrimaryContainer = Color(0xFF5A2200),
    secondary = GleamAccent,
    onSecondary = Color.White,
    secondaryContainer = Color(0x24EC5E00),
    onSecondaryContainer = GleamAccent,
    tertiary = Color(0xFF5A606A),
    background = Color(0xFFEAECEF),
    surface = Color(0xFFF7F8FA),
    surfaceVariant = Color(0xFFFFFFFF),
    surfaceContainerLowest = Color(0xFFFFFFFF),
    surfaceContainerLow = Color(0xFFF7F8FA),
    surfaceContainer = Color(0xFFF1F3F6),
    surfaceContainerHigh = Color(0xFFE8EBF0),
    surfaceContainerHighest = Color(0xFFDFE3EA),
    onBackground = Color(0xFF18191C),
    onSurface = Color(0xFF18191C),
    onSurfaceVariant = Color(0xFF4E525A),
    outline = Color(0xFFD4D8DE),
    outlineVariant = Color(0xFFE2E5EB)
)

@Composable
fun GleamStudioTheme(darkTheme: Boolean, content: @Composable () -> Unit) {
    val view = LocalView.current
    if (!view.isInEditMode) {
        SideEffect {
            val window = (view.context as? Activity)?.window ?: return@SideEffect
            val controller = WindowCompat.getInsetsController(window, view)
            controller.isAppearanceLightStatusBars = !darkTheme
            controller.isAppearanceLightNavigationBars = !darkTheme
        }
    }
    MaterialTheme(
        colorScheme = if (darkTheme) GleamDarkColors else GleamLightColors,
        content = content
    )
}
