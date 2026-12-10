package com.gleamstudio.app.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.abs

/**
 * 滑条交互总线：
 * - 广播「正在拖动 / 松手提交」给预览渲染层，用于拖动降档 + 松手补渲；
 * - 广播当前拖动项的 HUD 文案给画布浮层，避免手指遮挡滑条时看不清数值。
 */
object SliderBus {
    var interacting by mutableStateOf(false)
    var commitTick by mutableIntStateOf(0)
    var hudText by mutableStateOf<String?>(null)
    var hapticsEnabled by mutableStateOf(true)
    var onCommitStart: (() -> Unit)? = null

    fun start(hud: String? = null) {
        if (!interacting) onCommitStart?.invoke()
        interacting = true
        if (hud != null) hudText = hud
    }

    fun updateHud(hud: String?) {
        if (interacting) hudText = hud
    }

    fun finish() {
        interacting = false
        hudText = null
        commitTick++
    }
}

/**
 * 自绘细轨暗房滑条：
 * - 支持双向中点 0 填充（range 跨 0 时，进度条从中点向左右延伸，并在 0 点绘制刻度与过零轻震动磁吸）；
 * - 支持双击滑条或点击右侧数值一键复位到 defaultValue；
 * - 轨道 2dp、命中区 44dp、按下时圆点放大至 14dp。
 */
@Composable
fun GleamSlider(
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    onChange: (Float) -> Unit,
    modifier: Modifier = Modifier,
    defaultValue: Float = if (range.start < 0f && range.endInclusive > 0f) 0f else range.start,
    onStart: () -> Unit = { SliderBus.start() },
    onFinish: () -> Unit = { SliderBus.finish() },
    onDraggingChange: (Boolean) -> Unit = {},
    accent: Color = GleamAccent,
) {
    val span = (range.endInclusive - range.start).let { if (it > 0f) it else 1f }
    val isBipolar = range.start < 0f && range.endInclusive > 0f
    val density = LocalDensity.current
    val haptic = LocalHapticFeedback.current
    val trackH = with(density) { 2.dp.toPx() }
    val trackColor = MaterialTheme.colorScheme.outline.copy(alpha = 0.55f)
    val zeroTickColor = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.55f)

    var trackWidth by remember { mutableFloatStateOf(1f) }
    var dragging by remember { mutableStateOf(false) }
    var wasAtZero by remember { mutableStateOf(abs(value) < span * 0.015f) }
    val thumbR = with(density) { (if (dragging) 7.dp else 5.dp).toPx() }

    val latestOnChange by rememberUpdatedState(onChange)
    val latestOnStart by rememberUpdatedState(onStart)
    val latestOnFinish by rememberUpdatedState(onFinish)
    val latestOnDragging by rememberUpdatedState(onDraggingChange)
    val latestDefault by rememberUpdatedState(defaultValue)

    fun valueAt(x: Float, snapZero: Boolean): Float {
        val t = (x / trackWidth).coerceIn(0f, 1f)
        var v = range.start + t * span
        if (snapZero && isBipolar && abs(v) <= span * 0.022f) {
            v = 0f
            if (!wasAtZero && SliderBus.hapticsEnabled) {
                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            }
            wasAtZero = true
        } else {
            wasAtZero = false
        }
        return v
    }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(GleamTouch)
            .pointerInput(range.start, range.endInclusive) {
                detectTapGestures(
                    onDoubleTap = {
                        latestOnChange(latestDefault)
                        if (SliderBus.hapticsEnabled) {
                            haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                        }
                        latestOnStart()
                        latestOnFinish()
                    },
                    onTap = { off ->
                        latestOnChange(valueAt(off.x, snapZero = true))
                        latestOnStart()
                        latestOnFinish()
                    }
                )
            }
            .pointerInput(range.start, range.endInclusive) {
                detectHorizontalDragGestures(
                    onDragStart = { off ->
                        dragging = true
                        latestOnDragging(true)
                        latestOnStart()
                        latestOnChange(valueAt(off.x, snapZero = true))
                    },
                    onDragEnd = {
                        dragging = false
                        latestOnDragging(false)
                        latestOnFinish()
                    },
                    onDragCancel = {
                        dragging = false
                        latestOnDragging(false)
                        latestOnFinish()
                    },
                ) { change, _ ->
                    change.consume()
                    latestOnChange(valueAt(change.position.x, snapZero = true))
                }
            }
    ) {
        Canvas(modifier = Modifier.fillMaxWidth().height(GleamTouch)) {
            trackWidth = size.width.coerceAtLeast(1f)
            val cy = size.height / 2f
            val t = ((value - range.start) / span).coerceIn(0f, 1f)
            val x = t * size.width

            drawRoundRect(
                color = trackColor,
                topLeft = Offset(0f, cy - trackH / 2f),
                size = Size(size.width, trackH),
                cornerRadius = CornerRadius(trackH / 2f, trackH / 2f),
            )

            if (isBipolar) {
                val zeroX = ((0f - range.start) / span).coerceIn(0f, 1f) * size.width
                val left = minOf(zeroX, x)
                val w = abs(x - zeroX)
                if (w > 0.5f) {
                    drawRoundRect(
                        color = accent,
                        topLeft = Offset(left, cy - trackH / 2f),
                        size = Size(w, trackH),
                        cornerRadius = CornerRadius(trackH / 2f, trackH / 2f),
                    )
                }
                // 中点 0 刻度线
                drawLine(
                    color = zeroTickColor,
                    start = Offset(zeroX, cy - 4.dp.toPx()),
                    end = Offset(zeroX, cy + 4.dp.toPx()),
                    strokeWidth = 1.dp.toPx()
                )
            } else if (x > 0f) {
                drawRoundRect(
                    color = accent,
                    topLeft = Offset(0f, cy - trackH / 2f),
                    size = Size(x, trackH),
                    cornerRadius = CornerRadius(trackH / 2f, trackH / 2f),
                )
            }

            drawCircle(
                Color.White.copy(alpha = if (dragging) 0.95f else 0.78f),
                radius = thumbR + 1.5f,
                center = Offset(x, cy)
            )
            drawCircle(accent, radius = thumbR, center = Offset(x, cy))
        }
    }
}

/**
 * 带标签 + 独立高亮数值 + 点击数值/双击滑条复位的参数滑条行。
 */
@Composable
fun ParamSlider(
    label: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    fmt: String,
    defaultValue: Float = if (range.start < 0f && range.endInclusive > 0f) 0f else range.start,
    onValueChange: (Float) -> Unit
) {
    var localDragging by remember { mutableStateOf(false) }
    val haptic = LocalHapticFeedback.current
    val formatted = String.format(fmt, value)

    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
        Text(
            label,
            fontSize = 11.5.sp,
            fontWeight = if (localDragging) FontWeight.SemiBold else FontWeight.Normal,
            color = if (localDragging) GleamAccent else MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(58.dp)
        )
        GleamSlider(
            value = value,
            range = range,
            defaultValue = defaultValue,
            onChange = { v ->
                onValueChange(v)
                SliderBus.updateHud("$label  ${String.format(fmt, v)}")
            },
            onStart = { SliderBus.start("$label  $formatted") },
            onFinish = { SliderBus.finish() },
            onDraggingChange = { localDragging = it },
            modifier = Modifier.weight(1f)
        )
        Text(
            formatted,
            fontSize = 10.5.sp,
            fontWeight = if (localDragging) FontWeight.SemiBold else FontWeight.Normal,
            textAlign = TextAlign.End,
            color = if (localDragging) GleamAccent else MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier
                .width(52.dp)
                .clickable {
                    onValueChange(defaultValue)
                    if (SliderBus.hapticsEnabled) {
                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    }
                    SliderBus.start()
                    SliderBus.finish()
                }
        )
    }
}
