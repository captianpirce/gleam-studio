package com.gleamstudio.app.ui

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateRotation
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AddPhotoAlternate
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.DeleteOutline
import androidx.compose.material.icons.filled.FolderOpen
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.RotateRight
import androidx.compose.material.icons.filled.SwapHoriz
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gleamstudio.app.engine.CollageSticker
import com.gleamstudio.app.engine.CollageText
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * 画布上参与命中测试与 60/120fps 实时交互的图层抽象。
 */
data class CanvasLayerBox(
    val id: Long,
    val x: Float,
    val y: Float,
    val halfW: Float,
    val halfH: Float,
    val rotationDeg: Float,
    val isText: Boolean,
    val previewLabel: String
)

private data class FitMetrics(
    val ox: Float,
    val oy: Float,
    val dw: Float,
    val dh: Float
)

private fun computeFit(boxW: Float, boxH: Float, bmpW: Int, bmpH: Int, padPx: Float): FitMetrics? {
    val availW = boxW - padPx * 2f
    val availH = boxH - padPx * 2f
    if (availW <= 1f || availH <= 1f || bmpW <= 0 || bmpH <= 0) return null
    val k = minOf(availW / bmpW, availH / bmpH)
    val dw = bmpW * k
    val dh = bmpH * k
    return FitMetrics(
        ox = (boxW - dw) / 2f,
        oy = (boxH - dh) / 2f,
        dw = dw,
        dh = dh
    )
}

/**
 * 扣除拼图外边距（outerPad%）与格间距（gutter%）后的精确归一化矩形，
 * 避免选中格橙色边框错位压到白色外边距上。
 */
private fun insetSlotRect(rc: List<Float>, outerPadPct: Float, gutterPct: Float): List<Float> {
    if (rc.size < 4) return rc
    val pad = (outerPadPct / 100f).coerceIn(0f, 0.2f)
    val halfGutter = (gutterPct / 200f).coerceIn(0f, 0.05f)
    val innerScale = (1f - pad * 2f).coerceAtLeast(0.1f)
    val x0 = pad + rc[0] * innerScale + if (rc[0] > 0.005f) halfGutter else 0f
    val y0 = pad + rc[1] * innerScale + if (rc[1] > 0.005f) halfGutter else 0f
    val x1 = pad + (rc[0] + rc[2]) * innerScale - if (rc[0] + rc[2] < 0.995f) halfGutter else 0f
    val y1 = pad + (rc[1] + rc[3]) * innerScale - if (rc[1] + rc[3] < 0.995f) halfGutter else 0f
    return listOf(x0, y0, (x1 - x0).coerceAtLeast(0.01f), (y1 - y0).coerceAtLeast(0.01f))
}

@Composable
fun ZoomableCanvas(
    bitmap: Bitmap?,
    resetKey: Any? = null,
    originalBitmap: Bitmap? = null,
    badge: String?,
    busy: Boolean,
    isCollage: Boolean,
    onPickPhoto: () -> Unit,
    onPickRaw: () -> Unit = {},
    rects: List<List<Float>>? = null,
    slotFilled: List<Boolean> = emptyList(),
    collagePadPct: Float = 2.4f,
    collageGutterPct: Float = 1.6f,
    collageRadiusPct: Float = 2.0f,
    selSlot: Int? = null,
    swapFromSlot: Int? = null,
    onPickSlot: (Int?) -> Unit = {},
    onPickEmptySlot: (Int) -> Unit = {},
    onSlotGesture: (Int, Float, Float, Float) -> Unit = { _, _, _, _ -> },
    onSlotAction: (Int, Int) -> Unit = { _, _ -> }, // 0=旋转 1=互换 2=替换照片 3=复位构图 4=清空
    layerMode: Boolean = false,
    colTexts: List<CollageText> = emptyList(),
    colStickers: List<CollageSticker> = emptyList(),
    selLayerId: Long? = null,
    onLayerPick: (Long?) -> Unit = {},
    onCommitLayerTransform: (Long, Float, Float, Float, Float) -> Unit = { _, _, _, _, _ -> },
    onDeleteLayer: (Long) -> Unit = {},
    onDoubleTapText: (Long) -> Unit = {},
    onToggleImmersive: () -> Unit = {},
    modifier: Modifier = Modifier
) {
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    LaunchedEffect(resetKey) {
        scale = 1f
        offset = Offset.Zero
    }
    var boxSize by remember { mutableStateOf(IntSize.Zero) }
    var holdingOriginal by remember { mutableStateOf(false) }

    // 60/120fps 纯前端图层拖动/缩放/旋转临时增量（拖动期间完全不触发 Rust/JNI）
    var activeLayerId by remember { mutableStateOf<Long?>(null) }
    var dragDxNorm by remember { mutableFloatStateOf(0f) }
    var dragDyNorm by remember { mutableFloatStateOf(0f) }
    var dragScaleMul by remember { mutableFloatStateOf(1f) }
    var dragRotDelta by remember { mutableFloatStateOf(0f) }
    var snapGuideX by remember { mutableStateOf(false) }
    var snapGuideY by remember { mutableStateOf(false) }

    val density = LocalDensity.current
    val haptic = LocalHapticFeedback.current
    val padPx = with(density) { 12.dp.toPx() }

    val layers: List<CanvasLayerBox> = remember(colTexts, colStickers) {
        colTexts.map { t ->
            val estChars = t.text.lines().maxOfOrNull { it.length }?.coerceIn(2, 16) ?: 4
            val estLines = t.text.lines().size.coerceIn(1, 5)
            val hw = (t.fontSize * estChars * 0.56f).coerceIn(0.10f, 0.45f)
            val hh = (t.fontSize * estLines * t.lineHeight * 0.65f).coerceIn(0.05f, 0.28f)
            CanvasLayerBox(
                id = t.id, x = t.x, y = t.y, halfW = hw, halfH = hh,
                rotationDeg = t.rotationDeg, isText = true,
                previewLabel = t.text.ifBlank { "文字" }.take(16)
            )
        } + colStickers.map { s ->
            val hs = (s.size * 0.55f).coerceIn(0.07f, 0.35f)
            CanvasLayerBox(
                id = s.id, x = s.x, y = s.y, halfW = hs, halfH = hs,
                rotationDeg = s.rotationDeg, isText = false,
                previewLabel = "贴纸"
            )
        }
    }

    // 使用 rememberUpdatedState，彻底根治 pointerInput 因列表变化中途重启的致命 Bug
    val uBitmap by rememberUpdatedState(bitmap)
    val uRects by rememberUpdatedState(rects)
    val uSlotFilled by rememberUpdatedState(slotFilled)
    val uPadPct by rememberUpdatedState(collagePadPct)
    val uGutterPct by rememberUpdatedState(collageGutterPct)
    val uLayerMode by rememberUpdatedState(layerMode)
    val uLayers by rememberUpdatedState(layers)
    val uIsCollage by rememberUpdatedState(isCollage)
    val uHasOriginal by rememberUpdatedState(originalBitmap != null)
    val uOnPickSlot by rememberUpdatedState(onPickSlot)
    val uOnPickEmptySlot by rememberUpdatedState(onPickEmptySlot)
    val uOnSlotGesture by rememberUpdatedState(onSlotGesture)
    val uOnLayerPick by rememberUpdatedState(onLayerPick)
    val uOnCommitLayer by rememberUpdatedState(onCommitLayerTransform)
    val uOnDoubleTapText by rememberUpdatedState(onDoubleTapText)
    val uOnToggleImmersive by rememberUpdatedState(onToggleImmersive)

    val displayedBitmap = if (holdingOriginal && originalBitmap != null) originalBitmap else bitmap

    Box(
        modifier = modifier
            .onSizeChanged { boxSize = it }
            .background(MaterialTheme.colorScheme.background)
            // 统一手势层：不以可变列表为 key，绝不在拖动中途取消协程
            .pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val bm = uBitmap ?: return@awaitEachGesture
                    val fit = computeFit(size.width.toFloat(), size.height.toFloat(), bm.width, bm.height, padPx)
                        ?: return@awaitEachGesture

                    val hitSlopPx = 28.dp.toPx()
                    val hitLayer: CanvasLayerBox? = if (uLayerMode && scale <= 1.01f) {
                        val pt = down.position
                        uLayers.reversed().firstOrNull { l ->
                            val cx = fit.ox + l.x * fit.dw
                            val cy = fit.oy + l.y * fit.dh
                            val hw = maxOf(l.halfW * fit.dw, 36.dp.toPx()) + hitSlopPx
                            val hh = maxOf(l.halfH * fit.dh, 24.dp.toPx()) + hitSlopPx
                            abs(pt.x - cx) <= hw && abs(pt.y - cy) <= hh
                        }
                    } else null

                    var draggingLayer = false
                    var draggingSlot = false
                    var snappedX = false
                    var snappedY = false
                    var cumDx = 0f
                    var cumDy = 0f
                    var cumScale = 1f
                    var cumRot = 0f

                    if (hitLayer != null) {
                        uOnLayerPick(hitLayer.id)
                    }

                    do {
                        val event = awaitPointerEvent()
                        val pressed = event.changes.filter { it.pressed }
                        if (pressed.isEmpty()) break

                        val pan = event.calculatePan()
                        val zoom = event.calculateZoom()
                        val rot = event.calculateRotation()
                        val centroid = event.calculateCentroid(useCurrent = true)
                        val moved = pan.getDistance() > 0.5f || abs(zoom - 1f) > 0.002f || abs(rot) > 0.2f

                        if (hitLayer != null) {
                            if (moved) {
                                if (!draggingLayer) {
                                    draggingLayer = true
                                    activeLayerId = hitLayer.id
                                }
                                cumDx += pan.x / fit.dw
                                cumDy += pan.y / fit.dh
                                cumScale = (cumScale * zoom).coerceIn(0.35f, 3.0f)
                                cumRot += rot

                                var tx = (hitLayer.x + cumDx).coerceIn(0.02f, 0.98f)
                                var ty = (hitLayer.y + cumDy).coerceIn(0.02f, 0.98f)

                                // 居中磁吸（±1.5% 阈值）+ 轻震动
                                val nowSnapX = abs(tx - 0.5f) <= 0.015f
                                val nowSnapY = abs(ty - 0.5f) <= 0.015f
                                if (nowSnapX) {
                                    tx = 0.5f
                                    if (!snappedX && SliderBus.hapticsEnabled) {
                                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    }
                                }
                                if (nowSnapY) {
                                    ty = 0.5f
                                    if (!snappedY && SliderBus.hapticsEnabled) {
                                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    }
                                }
                                snappedX = nowSnapX
                                snappedY = nowSnapY
                                snapGuideX = nowSnapX
                                snapGuideY = nowSnapY

                                dragDxNorm = tx - hitLayer.x
                                dragDyNorm = ty - hitLayer.y
                                dragScaleMul = cumScale
                                dragRotDelta = cumRot

                                event.changes.forEach { if (it.positionChanged()) it.consume() }
                            }
                        } else if (moved) {
                            // 拼图非文字模式且未放大时：手势落在已填格子内 → 调节该格构图
                            val r = uRects
                            var handledBySlot = false
                            if (!uLayerMode && scale <= 1.01f && r != null) {
                                val nx = (centroid.x - fit.ox) / fit.dw
                                val ny = (centroid.y - fit.oy) / fit.dh
                                val hitIdx = r.indexOfFirst { rawRc ->
                                    val rc = insetSlotRect(rawRc, uPadPct, uGutterPct)
                                    rc.size >= 4 && nx >= rc[0] && nx <= rc[0] + rc[2] &&
                                        ny >= rc[1] && ny <= rc[1] + rc[3]
                                }
                                if (hitIdx >= 0 && uSlotFilled.getOrNull(hitIdx) == true) {
                                    val rc = insetSlotRect(r[hitIdx], uPadPct, uGutterPct)
                                    val cw = (rc[2] * fit.dw).coerceAtLeast(1f)
                                    val ch = (rc[3] * fit.dh).coerceAtLeast(1f)
                                    if (!draggingSlot) {
                                        draggingSlot = true
                                        SliderBus.start()
                                    }
                                    uOnSlotGesture(hitIdx, pan.x / cw * 2f, pan.y / ch * 2f, zoom)
                                    handledBySlot = true
                                }
                            }
                            if (!handledBySlot) {
                                val newScale = (scale * zoom).coerceIn(1f, 5f)
                                scale = newScale
                                offset = if (newScale > 1.01f) offset + pan else Offset.Zero
                            }
                            if (pressed.size > 1 || scale > 1.01f || handledBySlot) {
                                event.changes.forEach { if (it.positionChanged()) it.consume() }
                            }
                        }
                    } while (true)

                    if (draggingSlot) {
                        SliderBus.finish()
                    }
                    if (draggingLayer && hitLayer != null) {
                        val finalX = (hitLayer.x + dragDxNorm).coerceIn(0.02f, 0.98f)
                        val finalY = (hitLayer.y + dragDyNorm).coerceIn(0.02f, 0.98f)
                        val finalScale = dragScaleMul
                        val finalRot = dragRotDelta
                        activeLayerId = null
                        dragDxNorm = 0f
                        dragDyNorm = 0f
                        dragScaleMul = 1f
                        dragRotDelta = 0f
                        snapGuideX = false
                        snapGuideY = false
                        uOnCommitLayer(hitLayer.id, finalX, finalY, finalScale, finalRot)
                    }
                }
            }
            .pointerInput(Unit) {
                detectTapGestures(
                    onDoubleTap = { pos ->
                        val bm = uBitmap ?: return@detectTapGestures
                        val fit = computeFit(size.width.toFloat(), size.height.toFloat(), bm.width, bm.height, padPx)
                        // 文字模式下双击文字图层 → 弹出快速文本编辑栏
                        if (uLayerMode && fit != null && scale <= 1.01f) {
                            val hitText = uLayers.reversed().firstOrNull { l ->
                                if (!l.isText) return@firstOrNull false
                                val cx = fit.ox + l.x * fit.dw
                                val cy = fit.oy + l.y * fit.dh
                                val hw = maxOf(l.halfW * fit.dw, 44.dp.toPx())
                                val hh = maxOf(l.halfH * fit.dh, 32.dp.toPx())
                                abs(pos.x - cx) <= hw && abs(pos.y - cy) <= hh
                            }
                            if (hitText != null) {
                                uOnLayerPick(hitText.id)
                                uOnDoubleTapText(hitText.id)
                                return@detectTapGestures
                            }
                        }
                        // 双击画布：1x <-> 2.5x 快捷缩放
                        if (scale > 1.15f) {
                            scale = 1f
                            offset = Offset.Zero
                        } else {
                            scale = 2.5f
                            offset = Offset.Zero
                        }
                    },
                    onPress = {
                        if (!uIsCollage && uHasOriginal) {
                            // 长按 220ms 后切换为原图对比，松手即恢复
                            coroutineScope {
                                var released = false
                                val timer = launch {
                                    delay(viewConfiguration.longPressTimeoutMillis)
                                    if (!released) holdingOriginal = true
                                }
                                tryAwaitRelease()
                                released = true
                                timer.cancel()
                                holdingOriginal = false
                            }
                        } else {
                            tryAwaitRelease()
                        }
                    },
                    onTap = { pos ->
                        val bm = uBitmap ?: return@detectTapGestures
                        val fit = computeFit(size.width.toFloat(), size.height.toFloat(), bm.width, bm.height, padPx)
                            ?: return@detectTapGestures
                        if (uIsCollage) {
                            if (uLayerMode) {
                                val hit = uLayers.reversed().firstOrNull { l ->
                                    val cx = fit.ox + l.x * fit.dw
                                    val cy = fit.oy + l.y * fit.dh
                                    val hw = maxOf(l.halfW * fit.dw, 38.dp.toPx()) + 16.dp.toPx()
                                    val hh = maxOf(l.halfH * fit.dh, 26.dp.toPx()) + 16.dp.toPx()
                                    abs(pos.x - cx) <= hw && abs(pos.y - cy) <= hh
                                }
                                uOnLayerPick(hit?.id)
                                return@detectTapGestures
                            }
                            if (scale > 1.01f) return@detectTapGestures
                            val r = uRects ?: return@detectTapGestures
                            val nx = (pos.x - fit.ox) / fit.dw
                            val ny = (pos.y - fit.oy) / fit.dh
                            val hitIdx = r.indexOfFirst { rawRc ->
                                val rc = insetSlotRect(rawRc, uPadPct, uGutterPct)
                                rc.size >= 4 && nx >= rc[0] && nx <= rc[0] + rc[2] &&
                                    ny >= rc[1] && ny <= rc[1] + rc[3]
                            }
                            if (hitIdx >= 0) {
                                if (uSlotFilled.getOrNull(hitIdx) == true) {
                                    uOnPickSlot(hitIdx)
                                } else {
                                    uOnPickEmptySlot(hitIdx)
                                }
                            } else {
                                uOnPickSlot(null)
                            }
                        } else if (scale <= 1.01f) {
                            // 相框 / 修图模式单击画布 → 切换沉浸全屏预览
                            uOnToggleImmersive()
                        }
                    }
                )
            },
        contentAlignment = Alignment.Center
    ) {
        if (displayedBitmap != null) {
            Image(
                bitmap = displayedBitmap.asImageBitmap(),
                contentDescription = "预览",
                contentScale = ContentScale.Fit,
                modifier = Modifier
                    .fillMaxSize()
                    .padding(12.dp)
                    .graphicsLayer(
                        scaleX = scale,
                        scaleY = scale,
                        translationX = offset.x,
                        translationY = offset.y
                    )
            )
        } else {
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                modifier = Modifier
                    .clip(RoundedCornerShape(16.dp))
                    .background(MaterialTheme.colorScheme.surface)
                    .clickable { onPickPhoto() }
                    .padding(horizontal = 26.dp, vertical = 22.dp)
            ) {
                Icon(
                    Icons.Default.AddPhotoAlternate,
                    contentDescription = null,
                    tint = GleamAccent,
                    modifier = Modifier.size(34.dp)
                )
                Spacer(Modifier.height(8.dp))
                Text(
                    if (isCollage) "点击从相册多选照片" else "点击从相册选择照片",
                    fontSize = 13.5.sp,
                    fontWeight = FontWeight.Medium,
                    color = MaterialTheme.colorScheme.onSurface
                )
                if (!isCollage) {
                    Spacer(Modifier.height(10.dp))
                    OutlinedButton(
                        onClick = onPickRaw,
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Icon(Icons.Default.FolderOpen, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.size(6.dp))
                        Text("打开 RAW / 相机原片", fontSize = 12.sp)
                    }
                }
            }
        }

        // 拼图选中格精确内缩圆角橙框 + 磁吸参考线 + 文字/贴纸选框
        val bm = bitmap
        val fit = if (bm != null && boxSize.width > 0) {
            computeFit(boxSize.width.toFloat(), boxSize.height.toFloat(), bm.width, bm.height, padPx)
        } else null

        if (fit != null) {
            Canvas(
                modifier = Modifier
                    .matchParentSize()
                    .graphicsLayer(
                        scaleX = scale,
                        scaleY = scale,
                        translationX = offset.x,
                        translationY = offset.y
                    )
            ) {
                // 1) 选中拼图格子橙框（精确扣除外边距与格间距）
                if (!layerMode && rects != null && selSlot != null) {
                    val rawRc = rects.getOrNull(selSlot)
                    if (rawRc != null && rawRc.size >= 4) {
                        val rc = insetSlotRect(rawRc, collagePadPct, collageGutterPct)
                        val rPx = (collageRadiusPct / 100f) * minOf(fit.dw, fit.dh) * 0.5f
                        drawRoundRect(
                            color = GleamAccent,
                            topLeft = Offset(fit.ox + rc[0] * fit.dw, fit.oy + rc[1] * fit.dh),
                            size = Size(rc[2] * fit.dw, rc[3] * fit.dh),
                            cornerRadius = CornerRadius(rPx, rPx),
                            style = Stroke(width = 2.dp.toPx())
                        )
                    }
                }

                // 2) 居中磁吸参考线
                if (snapGuideX) {
                    val cx = fit.ox + fit.dw * 0.5f
                    drawLine(
                        color = GleamAccent.copy(alpha = 0.85f),
                        start = Offset(cx, fit.oy),
                        end = Offset(cx, fit.oy + fit.dh),
                        strokeWidth = 1.dp.toPx(),
                        pathEffect = PathEffect.dashPathEffect(floatArrayOf(10f, 8f))
                    )
                }
                if (snapGuideY) {
                    val cy = fit.oy + fit.dh * 0.5f
                    drawLine(
                        color = GleamAccent.copy(alpha = 0.85f),
                        start = Offset(fit.ox, cy),
                        end = Offset(fit.ox + fit.dw, cy),
                        strokeWidth = 1.dp.toPx(),
                        pathEffect = PathEffect.dashPathEffect(floatArrayOf(10f, 8f))
                    )
                }

                // 3) 选中文字 / 贴纸图层的虚线选框（拖动时 60/120fps 丝滑跟随）
                val curLayer = layers.firstOrNull { it.id == (activeLayerId ?: selLayerId) }
                if (layerMode && curLayer != null) {
                    val isDraggingThis = activeLayerId == curLayer.id
                    val lx = curLayer.x + if (isDraggingThis) dragDxNorm else 0f
                    val ly = curLayer.y + if (isDraggingThis) dragDyNorm else 0f
                    val lScale = if (isDraggingThis) dragScaleMul else 1f
                    val cx = fit.ox + lx * fit.dw
                    val cy = fit.oy + ly * fit.dh
                    val hw = maxOf(curLayer.halfW * fit.dw * lScale, 38.dp.toPx())
                    val hh = maxOf(curLayer.halfH * fit.dh * lScale, 20.dp.toPx())
                    drawRoundRect(
                        color = GleamAccent,
                        topLeft = Offset(cx - hw, cy - hh),
                        size = Size(hw * 2f, hh * 2f),
                        cornerRadius = CornerRadius(6.dp.toPx(), 6.dp.toPx()),
                        style = Stroke(
                            width = 1.5.dp.toPx(),
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(12f, 8f))
                        )
                    )
                }
            }

            // 选中文字/贴纸图层：拖动中显示轻量实时文字幽灵 + 静止时显示右上角 44dp 删除角标
            val curLayer = layers.firstOrNull { it.id == (activeLayerId ?: selLayerId) }
            if (layerMode && curLayer != null && scale <= 1.01f) {
                val isDraggingThis = activeLayerId == curLayer.id
                val lx = curLayer.x + if (isDraggingThis) dragDxNorm else 0f
                val ly = curLayer.y + if (isDraggingThis) dragDyNorm else 0f
                val lScale = if (isDraggingThis) dragScaleMul else 1f
                val lRot = curLayer.rotationDeg + if (isDraggingThis) dragRotDelta else 0f
                val cx = fit.ox + lx * fit.dw
                val cy = fit.oy + ly * fit.dh
                val hw = maxOf(curLayer.halfW * fit.dw * lScale, with(density) { 38.dp.toPx() })
                val hh = maxOf(curLayer.halfH * fit.dh * lScale, with(density) { 20.dp.toPx() })

                if (isDraggingThis) {
                    // 拖动期间 60/120fps 纯前端实时跟随预览芯片
                    Box(
                        modifier = Modifier
                            .align(Alignment.TopStart)
                            .offset { IntOffset((cx - hw).roundToInt(), (cy - hh).roundToInt()) }
                            .graphicsLayer(rotationZ = lRot)
                            .clip(RoundedCornerShape(6.dp))
                            .background(Color(0xBB111113))
                            .padding(horizontal = 8.dp, vertical = 4.dp)
                    ) {
                        Text(
                            curLayer.previewLabel,
                            fontSize = 12.sp,
                            color = Color.White,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1
                        )
                    }
                } else {
                    // 右上角 44dp 删除热区
                    val delOffsetPx = with(density) { 22.dp.toPx() }
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .align(Alignment.TopStart)
                            .offset {
                                IntOffset(
                                    (cx + hw - delOffsetPx).roundToInt(),
                                    (cy - hh - delOffsetPx).roundToInt()
                                )
                            }
                            .size(GleamTouch)
                            .clickable { onDeleteLayer(curLayer.id) }
                    ) {
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .size(22.dp)
                                .clip(CircleShape)
                                .background(GleamAccent)
                        ) {
                            Icon(
                                Icons.Default.Close,
                                contentDescription = "删除图层",
                                tint = Color.White,
                                modifier = Modifier.size(14.dp)
                            )
                        }
                    }
                }
            }
        }

        // 右上角状态徽标（原图 / RAW / 缩放倍数）
        val effectiveBadge = when {
            holdingOriginal -> "原图"
            scale > 1.05f -> String.format("%.1f×", scale)
            else -> badge
        }
        if (effectiveBadge != null) {
            Text(
                effectiveBadge,
                fontSize = 10.5.sp,
                fontWeight = FontWeight.Medium,
                color = Color.White,
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(10.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .background(if (holdingOriginal) GleamAccent else Color(0xBB111113))
                    .padding(horizontal = 8.dp, vertical = 3.dp)
            )
        }

        // 左上角模式提示或加载指示器
        if (busy) {
            CircularProgressIndicator(
                color = GleamAccent,
                strokeWidth = 2.5.dp,
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(12.dp)
                    .size(20.dp)
            )
        } else if (isCollage && layerMode && layers.isNotEmpty()) {
            Text(
                "拖动/双指缩放旋转 · 双击改字",
                fontSize = 10.sp,
                color = Color.White.copy(alpha = 0.88f),
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(10.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .background(Color(0x99111113))
                    .padding(horizontal = 8.dp, vertical = 3.dp)
            )
        }

        // 拼图互换模式提示条
        if (swapFromSlot != null) {
            Text(
                "已选第 ${swapFromSlot + 1} 格 · 请点击另一格完成互换",
                fontSize = 11.sp,
                fontWeight = FontWeight.Medium,
                color = Color.White,
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .padding(top = 10.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(GleamAccent)
                    .padding(horizontal = 12.dp, vertical = 5.dp)
            )
        } else if (!layerMode && selSlot != null && slotFilled.getOrNull(selSlot) == true) {
            // 升级版 44dp 选中格浮条（图标 + 短标签）
            Row(
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .padding(top = 8.dp)
                    .clip(RoundedCornerShape(22.dp))
                    .background(Color(0xDD18181B))
                    .padding(horizontal = 6.dp, vertical = 2.dp),
                horizontalArrangement = Arrangement.spacedBy(2.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                SlotActionBtn(Icons.Default.AddPhotoAlternate, "换图") { onSlotAction(selSlot, 2) }
                SlotActionBtn(Icons.Default.RotateRight, "旋转") { onSlotAction(selSlot, 0) }
                SlotActionBtn(Icons.Default.SwapHoriz, "互换") { onSlotAction(selSlot, 1) }
                SlotActionBtn(Icons.Default.Refresh, "复位") { onSlotAction(selSlot, 3) }
                SlotActionBtn(Icons.Default.DeleteOutline, "清空") { onSlotAction(selSlot, 4) }
            }
        }

        // 拖动任意滑条时的画布底部实时 HUD 胶囊
        val hud = SliderBus.hudText
        if (hud != null) {
            Text(
                hud,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                color = Color.White,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = 14.dp)
                    .clip(RoundedCornerShape(18.dp))
                    .background(Color(0xCC111113))
                    .padding(horizontal = 14.dp, vertical = 6.dp)
            )
        }
    }
}

@Composable
private fun SlotActionBtn(icon: ImageVector, label: String, onClick: () -> Unit) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
        modifier = Modifier
            .size(width = 46.dp, height = 42.dp)
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClick = onClick)
    ) {
        Icon(icon, contentDescription = label, tint = Color.White, modifier = Modifier.size(16.dp))
        Text(label, fontSize = 9.sp, color = Color.White.copy(alpha = 0.9f))
    }
}
