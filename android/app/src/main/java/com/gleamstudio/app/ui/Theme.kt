package com.gleamstudio.app.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

val GleamAccent = Color(0xFFEC5E00)

/** 卡片 / 面板圆角 */
val GleamRadius = 12.dp

/** 最小触控热区（移动端规范 44dp；所有可点元素的有效区域不得小于它） */
val GleamTouch = 44.dp

private val GleamDarkColors = darkColorScheme(
    primary = GleamAccent,
    onPrimary = Color.White,
    background = Color(0xFF111113),
    surface = Color(0xFF18181B),
    surfaceVariant = Color(0xFF222226),
    onBackground = Color(0xFFF4F4F6),
    onSurface = Color(0xFFF4F4F6),
    onSurfaceVariant = Color(0xFFB0B4BC),
    outline = Color(0xFF34353C)
)

private val GleamLightColors = lightColorScheme(
    primary = GleamAccent,
    onPrimary = Color.White,
    background = Color(0xFFEAECEF),
    surface = Color(0xFFF7F8FA),
    surfaceVariant = Color(0xFFFFFFFF),
    onBackground = Color(0xFF18191C),
    onSurface = Color(0xFF18191C),
    onSurfaceVariant = Color(0xFF4E525A),
    outline = Color(0xFFD4D8DE)
)

@Composable
fun GleamStudioTheme(darkTheme: Boolean, content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = if (darkTheme) GleamDarkColors else GleamLightColors,
        content = content
    )
}
