package com.gleamstudio.app.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp

/**
 * 滑条交互总线：让任意滑条把「正在拖动 / 松手提交」广播给预览渲染层，
 * 从而在拖动中降档（720px、30ms 节流）、松手后补渲染一帧高清（1600px）。
 * 单 Activity 应用，用可观察状态对象即可，无需层层传回调。
 */
object SliderBus {
    var interacting by mutableStateOf(false)
    var commitTick by mutableIntStateOf(0)

    fun start() {
        interacting = true
    }

    fun finish() {
        interacting = false
        commitTick++
    }
}

/**
 * 自绘细轨滑条。
 *
 * 与 Material3 默认 Slider 的区别：
 *  - 轨道只有 2dp（视觉更轻），命中区仍为 44dp，符合移动端触控规范；
 *  - thumb 是 10dp 圆点，按下时放大到 14dp，给出明确反馈；
 *  - 支持点按定位与水平拖动，拖动起止会写 [SliderBus]，供上层做节流与松手补渲。
 */
@Composable
fun GleamSlider(
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    onChange: (Float) -> Unit,
    modifier: Modifier = Modifier,
    onStart: () -> Unit = { SliderBus.start() },
    onFinish: () -> Unit = { SliderBus.finish() },
    accent: Color = GleamAccent,
) {
    val span = (range.endInclusive - range.start).let { if (it > 0f) it else 1f }
    val density = LocalDensity.current
    val trackH = with(density) { 2.dp.toPx() }
    val trackColor = MaterialTheme.colorScheme.outline.copy(alpha = 0.55f)

    var trackWidth by remember { mutableFloatStateOf(1f) }
    var dragging by remember { mutableStateOf(false) }
    val thumbR = with(density) { (if (dragging) 7.dp else 5.dp).toPx() }

    fun valueAt(x: Float): Float {
        val t = (x / trackWidth).coerceIn(0f, 1f)
        return range.start + t * span
    }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(GleamTouch)
            .pointerInput(range.start, range.endInclusive) {
                detectTapGestures { off ->
                    onChange(valueAt(off.x))
                    onStart()
                    onFinish()
                }
            }
            .pointerInput(range.start, range.endInclusive) {
                detectHorizontalDragGestures(
                    onDragStart = { off ->
                        dragging = true
                        onStart()
                        onChange(valueAt(off.x))
                    },
                    onDragEnd = {
                        dragging = false
                        onFinish()
                    },
                    onDragCancel = {
                        dragging = false
                        onFinish()
                    },
                ) { change, _ ->
                    change.consume()
                    onChange(valueAt(change.position.x))
                }
            }
    ) {
        Canvas(modifier = Modifier.fillMaxWidth().height(GleamTouch)) {
            trackWidth = size.width
            val cy = size.height / 2f
            val t = ((value - range.start) / span).coerceIn(0f, 1f)
            val x = t * size.width

            drawRoundRect(
                color = trackColor,
                topLeft = Offset(0f, cy - trackH / 2f),
                size = Size(size.width, trackH),
                cornerRadius = CornerRadius(trackH / 2f, trackH / 2f),
            )
            if (x > 0f) {
                drawRoundRect(
                    color = accent,
                    topLeft = Offset(0f, cy - trackH / 2f),
                    size = Size(x, trackH),
                    cornerRadius = CornerRadius(trackH / 2f, trackH / 2f),
                )
            }
            drawCircle(Color.White.copy(alpha = if (dragging) 0.95f else 0.75f), radius = thumbR + 1.5f, center = Offset(x, cy))
            drawCircle(accent, radius = thumbR, center = Offset(x, cy))
        }
    }
}
