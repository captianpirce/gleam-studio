package com.gleamstudio.app.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gleamstudio.app.engine.Histogram256
import kotlin.math.max
import kotlin.math.pow

/**
 * 256 级 Lightroom 光学叠加直方图：
 * 点击可在「RGB 叠加」/「仅亮度」/「收起省空间」三档模式间切换。
 */
@Composable
fun HistogramView(hist: Histogram256, dark: Boolean, modifier: Modifier = Modifier) {
    var mode by remember { mutableIntStateOf(0) } // 0 = RGB, 1 = Luma, 2 = Compact
    val wellBg = if (dark) Color(0xFF0F1013) else Color(0xFFF0F1F4)
    val borderCol = if (dark) Color(0x22FFFFFF) else Color(0xFFD4D8DE)
    val gridCol = if (dark) Color(0x14FFFFFF) else Color(0x16000000)

    val cRgb = if (dark) Color(0xFFB0B4BC) else Color(0xFF70757E)
    val cR = if (dark) Color(0xFFE24242) else Color(0xFFDA3838)
    val cG = if (dark) Color(0xFF38BE5C) else Color(0xFF2AA84E)
    val cB = if (dark) Color(0xFF4086F0) else Color(0xFF3276E0)
    val cRg = if (dark) Color(0xFFDABC32) else Color(0xFFD4A41A)
    val cGb = if (dark) Color(0xFF2CB8C6) else Color(0xFF1EA2B2)
    val cRb = if (dark) Color(0xFFC64CBA) else Color(0xFFB846AE)
    val lumaCol = if (dark) Color(0x99FFFFFF) else Color(0x88000000)

    val heightDp = if (mode == 2) 34.dp else 72.dp
    val modeLabel = when (mode) {
        0 -> "RGB"
        1 -> "亮度"
        else -> "精简"
    }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(heightDp)
            .clip(RoundedCornerShape(8.dp))
            .background(wellBg)
            .border(1.dp, borderCol, RoundedCornerShape(8.dp))
            .clickable { mode = (mode + 1) % 3 }
    ) {
        Canvas(modifier = Modifier.matchParentSize()) {
            val w = size.width
            val h = size.height
            val pad = 3f
            val innerW = w - pad * 2f
            val innerH = h - pad * 2f

            for (k in 1..4) {
                val gx = pad + innerW * (k * 0.2f)
                drawLine(gridCol, Offset(gx, pad), Offset(gx, h - pad), strokeWidth = 1f)
            }
            if (mode != 2) {
                drawLine(gridCol, Offset(pad, h * 0.5f), Offset(w - pad, h * 0.5f), strokeWidth = 1f)
            }

            fun smooth(src: IntArray): FloatArray {
                val out = FloatArray(256)
                out[0] = src[0].toFloat()
                out[255] = src[255].toFloat()
                for (i in 1..254) {
                    out[i] = src[i - 1] * 0.25f + src[i] * 0.5f + src[i + 1] * 0.25f
                }
                return out
            }

            val sr = smooth(hist.r)
            val sg = smooth(hist.g)
            val sb = smooth(hist.b)
            val sl = smooth(hist.l)

            var maxV = 0f
            for (i in 3..252) {
                maxV = max(maxV, max(sr[i], max(sg[i], sb[i])))
            }
            if (maxV < 1f) {
                for (i in 0..255) maxV = max(maxV, max(sr[i], max(sg[i], sb[i])))
            }
            if (maxV < 1f) return@Canvas

            val bw = innerW / 256f
            val lumaPath = Path()
            val chs = Array(3) { Pair(0f, 0) }

            for (i in 0..255) {
                fun norm(v: Float) = (v / maxV).coerceIn(0f, 1f).pow(0.75f) * (innerH - 2f)
                val hr = norm(sr[i])
                val hg = norm(sg[i])
                val hb = norm(sb[i])
                val hl = norm(sl[i])

                val x0 = pad + i * bw
                val cw = max(bw, 1f)
                val yL = h - pad - hl
                if (i == 0) lumaPath.moveTo(x0 + cw * 0.5f, yL) else lumaPath.lineTo(x0 + cw * 0.5f, yL)

                if (mode == 1) {
                    if (hl > 0.4f) {
                        drawRect(cRgb.copy(alpha = 0.55f), Offset(x0, h - pad - hl), Size(cw, hl))
                    }
                    continue
                }

                chs[0] = hr to 0
                chs[1] = hg to 1
                chs[2] = hb to 2
                if (chs[0].first > chs[1].first) { val t = chs[0]; chs[0] = chs[1]; chs[1] = t }
                if (chs[1].first > chs[2].first) { val t = chs[1]; chs[1] = chs[2]; chs[2] = t }
                if (chs[0].first > chs[1].first) { val t = chs[0]; chs[0] = chs[1]; chs[1] = t }

                val h0 = chs[0].first
                val h1 = chs[1].first
                val h2 = chs[2].first
                val id1 = chs[1].second
                val id2 = chs[2].second

                if (h0 > 0.4f) drawRect(cRgb, Offset(x0, h - pad - h0), Size(cw, h0))
                if (h1 - h0 > 0.3f) {
                    val pairCol = when (minOf(id1, id2) to maxOf(id1, id2)) {
                        0 to 1 -> cRg
                        1 to 2 -> cGb
                        else -> cRb
                    }
                    drawRect(pairCol, Offset(x0, h - pad - h1), Size(cw, h1 - h0))
                }
                if (h2 - h1 > 0.3f) {
                    val topCol = when (id2) {
                        0 -> cR
                        1 -> cG
                        else -> cB
                    }
                    drawRect(topCol, Offset(x0, h - pad - h2), Size(cw, h2 - h1))
                }
            }
            drawPath(lumaPath, color = lumaCol, style = Stroke(width = 1.2f))

            val total = hist.l.sum().coerceAtLeast(1)
            val thresh = (total * 0.003f).toInt().coerceAtLeast(4)
            val sClip = maxOf(hist.r[0], hist.g[0], hist.b[0]) >= thresh
            val hClip = maxOf(hist.r[255], hist.g[255], hist.b[255]) >= thresh
            val sTri = Path().apply { moveTo(6f, 6f); lineTo(14f, 6f); lineTo(6f, 14f); close() }
            val hTri = Path().apply { moveTo(w - 6f, 6f); lineTo(w - 14f, 6f); lineTo(w - 6f, 14f); close() }
            drawPath(sTri, if (sClip) Color(0xFF4C98FF) else gridCol)
            drawPath(hTri, if (hClip) Color(0xFFF54C44) else gridCol)
        }

        Text(
            modeLabel,
            fontSize = 8.5.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.72f),
            modifier = Modifier
                .align(Alignment.TopEnd)
                .padding(end = 16.dp, top = 2.dp)
        )
    }
}
