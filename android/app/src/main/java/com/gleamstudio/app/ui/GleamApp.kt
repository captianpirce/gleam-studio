package com.gleamstudio.app.ui

import android.graphics.Bitmap
import android.widget.Toast
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gleamstudio.app.engine.*
import com.gleamstudio.app.storage.MediaBridge
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

enum class WorkMode(val label: String) {
    FRAME("相框"),
    DEVELOP("修图"),
    COLLAGE("拼图")
}

@Composable
fun GleamApp(
    selectedPhoto: File?,
    collagePhotos: List<File>,
    onPickPhoto: () -> Unit,
    onPickCollage: () -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    var darkTheme by remember { mutableStateOf(true) }
    var mode by remember { mutableStateOf(WorkMode.FRAME) }
    var busy by remember { mutableStateOf(false) }

    // 引擎数据
    var templates by remember { mutableStateOf<List<FrameTemplate>>(emptyList()) }
    var presets by remember { mutableStateOf<List<DevelopPreset>>(emptyList()) }

    // 相框状态
    var curTplId by remember { mutableStateOf("classic") }
    var frameBar by remember { mutableFloatStateOf(10f) }
    var frameRatio by remember { mutableFloatStateOf(2f) }
    var frameRadius by remember { mutableFloatStateOf(0f) }
    var frameColor by remember { mutableStateOf(Triple(255, 255, 255)) }
    var frameBmp by remember { mutableStateOf<Bitmap?>(null) }

    // 拼图状态
    var colLayouts by remember { mutableStateOf<List<CollageLayout>>(emptyList()) }
    var colLayoutId by remember { mutableStateOf("c4-grid") }
    var colAspect by remember { mutableStateOf("square1x1") }
    var colPad by remember { mutableFloatStateOf(2.4f) }
    var colGutter by remember { mutableFloatStateOf(1.6f) }
    var colRadius by remember { mutableFloatStateOf(2.0f) }
    var colColor by remember { mutableStateOf(Triple(255, 255, 255)) }
    var colSlots by remember { mutableStateOf<List<CollageSlot>>(emptyList()) }
    var colSubTab by remember { mutableIntStateOf(0) } // 0=版式 1=文字 2=贴纸
    var colTexts by remember { mutableStateOf<List<CollageText>>(emptyList()) }
    var colStickers by remember { mutableStateOf<List<CollageSticker>>(emptyList()) }
    var colSel by remember { mutableStateOf<Long?>(null) }
    var colSelSlot by remember { mutableStateOf<Int?>(null) }
    val textPresets = remember { runCatching { CollageEngine.textPresets() }.getOrDefault(emptyList()) }
    val stickerItems = remember { runCatching { CollageEngine.stickerList() }.getOrDefault(emptyList()) }
    var colBmp by remember { mutableStateOf<Bitmap?>(null) }

    // 修图状态
    var recipe by remember { mutableStateOf(EditRecipe()) }
    var devBmp by remember { mutableStateOf<Bitmap?>(null) }
    var hist by remember { mutableStateOf(Histogram256()) }
    var isRaw14Bit by remember { mutableStateOf(false) }
    var devSubTab by remember { mutableIntStateOf(0) } // 0=调色, 1=细节降噪

    // 初始化模板与预设列表
    LaunchedEffect(Unit) {
        withContext(Dispatchers.IO) {
            templates = GleamEngine.listFrameTemplates()
            presets = GleamEngine.listDevelopPresets()
            colLayouts = try {
                CollageEngine.listLayouts()
            } catch (e: Throwable) {
                android.util.Log.e("GleamApp", "listLayouts failed: " + e, e)
                emptyList()
            }
        }
    }

    fun buildCollageParams(): CollageParams {
        val n = colLayouts.firstOrNull { it.id == colLayoutId }?.slots ?: 1
        val paths = List(n) { i -> collagePhotos.getOrNull(i)?.absolutePath }
        val sl = List(n) { i -> colSlots.getOrNull(i) ?: CollageSlot() }
        return CollageParams(
            layoutId = colLayoutId,
            aspect = colAspect,
            outerPad = colPad,
            gutter = colGutter,
            radius = colRadius,
                color = colColor,
            texts = colTexts,
            stickers = colStickers,
            paths = paths,
            slots = sl
        )
    }

    fun buildFrameParamsJson(): String = JSONObject().apply {
        put("bar", frameBar.toDouble())
        put("ratio", frameRatio.toDouble())
        put("radius", frameRadius.toDouble())
        put("color", JSONArray(listOf(frameColor.first, frameColor.second, frameColor.third)))
    }.toString()

    // 拼图：拖动中 30ms 节流 720px，松手补一帧 1280px
    LaunchedEffect(colLayoutId, colAspect, colPad, colGutter, colRadius, colColor, collagePhotos, colTexts, colStickers, SliderBus.commitTick) {
        if (mode != WorkMode.COLLAGE) return@LaunchedEffect
        if (collagePhotos.isEmpty()) {
            colBmp = null
            return@LaunchedEffect
        }
        if (SliderBus.interacting) delay(30)
        val side = if (SliderBus.interacting) 720 else 1280
        val p = buildCollageParams()
        withContext(Dispatchers.IO) { colBmp = CollageEngine.renderPreview(p, side) }
    }

    // 切换照片时刷新预览
    LaunchedEffect(selectedPhoto, mode) {
        val f = selectedPhoto ?: return@LaunchedEffect
        busy = true
        withContext(Dispatchers.IO) {
            when (mode) {
                WorkMode.FRAME -> {
                    frameBmp = GleamEngine.renderFramePreview(f.absolutePath, curTplId, buildFrameParamsJson(), 1280)
                }
                WorkMode.DEVELOP -> {
                    val info = GleamEngine.openDevelop(f.absolutePath, 1280)
                    if (info.ok) {
                        isRaw14Bit = info.isRaw14Bit
                        recipe = info.recipe
                        val res = GleamEngine.renderDevelopPreview(info.recipe)
                        devBmp = res.bitmap
                        hist = res.histogram
                    }
                }
                WorkMode.COLLAGE -> Unit
            }
        }
        busy = false
    }

    // 相框参数变化自动重绘：拖动中 30ms 节流 + 720px，松手再补一帧 1600px 高清
    LaunchedEffect(curTplId, frameBar, frameRatio, frameRadius, frameColor, SliderBus.commitTick) {
        val f = selectedPhoto ?: return@LaunchedEffect
        if (mode != WorkMode.FRAME) return@LaunchedEffect
        if (SliderBus.interacting) delay(30)
        val side = if (SliderBus.interacting) 720 else 1600
        withContext(Dispatchers.IO) {
            frameBmp = GleamEngine.renderFramePreview(f.absolutePath, curTplId, buildFrameParamsJson(), side)
        }
    }

    // 修图参数变化自动重绘：拖动中 30ms 节流，松手补渲一帧
    LaunchedEffect(recipe, SliderBus.commitTick) {
        if (selectedPhoto == null || mode != WorkMode.DEVELOP) return@LaunchedEffect
        if (SliderBus.interacting) delay(30)
        withContext(Dispatchers.IO) {
            val res = GleamEngine.renderDevelopPreview(recipe)
            devBmp = res.bitmap
            hist = res.histogram
        }
    }

    fun doExport() {
        // 拼图工作台只选了多图列表而没有「单张照片」，用第一张命名
        val f = selectedPhoto ?: collagePhotos.firstOrNull() ?: return
        scope.launch {
            busy = true
            val outTmp = File(context.cacheDir, "export_${System.currentTimeMillis()}.jpg")
            val (ok, err) = withContext(Dispatchers.IO) {
                when (mode) {
                    WorkMode.FRAME -> GleamEngine.exportFrame(f.absolutePath, outTmp.absolutePath, curTplId, buildFrameParamsJson())
                    WorkMode.DEVELOP -> GleamEngine.exportDevelop(f.absolutePath, outTmp.absolutePath, recipe)
                    WorkMode.COLLAGE -> CollageEngine.export(buildCollageParams(), outTmp.absolutePath, 95, 0)
                }
            }
            val saved = if (ok) {
                val tag = when (mode) {
                    WorkMode.FRAME -> "frame"
                    WorkMode.DEVELOP -> "dev"
                    WorkMode.COLLAGE -> "collage"
                }
                withContext(Dispatchers.IO) {
                    MediaBridge.saveToGallery(context, outTmp, "${f.nameWithoutExtension}_gleam_${tag}.jpg")
                }
            } else false
            outTmp.delete()
            busy = false
            Toast.makeText(
                context,
                if (saved) "已保存到相册 DCIM/拾光室" else "导出失败: $err",
                Toast.LENGTH_SHORT
            ).show()
        }
    }

    GleamStudioTheme(darkTheme = darkTheme) {
        Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            // 手机 (<600dp) / 平板与折叠屏展开 (>=600dp) 自适应布局
            BoxWithConstraints(modifier = Modifier.fillMaxSize().safeDrawingPadding()) {
                val isTablet = maxWidth >= 600.dp
                val previewBmp = when (mode) {
                    WorkMode.FRAME -> frameBmp
                    WorkMode.DEVELOP -> devBmp
                    WorkMode.COLLAGE -> colBmp
                }

                if (isTablet) {
                    // ======== 平板 / 折叠屏横屏三区布局：左导航轨 + 中大画布 + 右 320dp 参数栏 ========
                    Row(modifier = Modifier.fillMaxSize()) {
                        NavigationRail(
                            containerColor = MaterialTheme.colorScheme.surface,
                            header = {
                                Text(
                                    "拾光室",
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 14.sp,
                                    color = GleamAccent,
                                    modifier = Modifier.padding(vertical = 8.dp)
                                )
                            }
                        ) {
                            WorkMode.entries.forEach { m ->
                                NavigationRailItem(
                                    selected = mode == m,
                                    onClick = { mode = m },
                                    icon = {
                                        Icon(
                                            when (m) {
                                                WorkMode.FRAME -> Icons.Default.CropOriginal
                                                WorkMode.DEVELOP -> Icons.Default.Tune
                                                WorkMode.COLLAGE -> Icons.Default.GridView
                                            },
                                            contentDescription = m.label
                                        )
                                    },
                                    label = { Text(m.label, fontSize = 11.sp) }
                                )
                            }
                            Spacer(Modifier.weight(1f))
                            IconButton(onClick = if (mode == WorkMode.COLLAGE) onPickCollage else onPickPhoto) {
                                Icon(Icons.Default.PhotoLibrary, contentDescription = "选图")
                            }
                            IconButton(onClick = { darkTheme = !darkTheme }) {
                                Icon(
                                    if (darkTheme) Icons.Default.LightMode else Icons.Default.DarkMode,
                                    contentDescription = "切换日夜模式"
                                )
                            }
                        }

                        // 中央可缩放画布
                        ZoomableCanvas(
                            bitmap = previewBmp,
                            busy = busy,
                            badge = if (mode == WorkMode.DEVELOP && isRaw14Bit) "RAW 14-bit" else null,
                            rects = if (mode == WorkMode.COLLAGE) colLayouts.firstOrNull { it.id == colLayoutId }?.rects else null,
                            selSlot = if (mode == WorkMode.COLLAGE) colSelSlot else null,
                            onPickSlot = { colSelSlot = it },
                            onSlotGesture = { i, dx, dy, z ->
                                val n = colLayouts.firstOrNull { it.id == colLayoutId }?.slots ?: colSlots.size
                                if (i < n) {
                                    val cur = colSlots.getOrNull(i) ?: CollageSlot()
                                    val nl = MutableList(n) { j -> colSlots.getOrNull(j) ?: CollageSlot() }
                                    nl[i] = cur.copy(
                                        panX = (cur.panX + dx).coerceIn(-1f, 1f),
                                        panY = (cur.panY + dy).coerceIn(-1f, 1f),
                                        zoom = (cur.zoom * z).coerceIn(1f, 4f)
                                    )
                                    colSlots = nl
                                    colSelSlot = i
                                }
                            },
                            onPickPhoto = if (mode == WorkMode.COLLAGE) onPickCollage else onPickPhoto,
                            modifier = Modifier.weight(1f).fillMaxHeight()
                        )

                        // 右侧 320dp 参数栏 + 底部固定导出
                        Column(
                            modifier = Modifier
                                .width(320.dp)
                                .fillMaxHeight()
                                .background(MaterialTheme.colorScheme.surface)
                                .padding(12.dp)
                        ) {
                            ControlPanelBody(
                                mode = mode,
                                dark = darkTheme,
                                templates = templates,
                                curTplId = curTplId,
                                onSelectTpl = { t ->
                                    curTplId = t.id
                                    frameBar = t.bar
                                    frameRatio = t.ratio
                                    frameRadius = t.radius
                                    frameColor = t.color
                                },
                                frameBar = frameBar, onBarChange = { frameBar = it },
                                frameRatio = frameRatio, onRatioChange = { frameRatio = it },
                                frameRadius = frameRadius, onRadiusChange = { frameRadius = it },
                                frameColor = frameColor, onColorChange = { frameColor = it },
                                hist = hist,
                                presets = presets,
                                recipe = recipe,
                                onRecipeChange = { recipe = it },
                                devSubTab = devSubTab,
                                onDevSubTab = { devSubTab = it },
                                collageLayouts = colLayouts,
                                colLayoutId = colLayoutId,
                                onSelectLayout = { id ->
                                    colLayoutId = id
                                    colSlots = emptyList()
                                },
                                colAspect = colAspect, onAspect = { colAspect = it },
                                colPad = colPad, onColPad = { colPad = it },
                                colGutter = colGutter, onColGutter = { colGutter = it },
                                colRadius = colRadius, onColRadius = { colRadius = it },
                                colColor = colColor, onColColor = { colColor = it },
                                colCount = collagePhotos.size,
                    colSubTab = colSubTab,
                    onColSubTab = { colSubTab = it },
                    colTexts = colTexts,
                    onColTexts = { colTexts = it },
                    colStickers = colStickers,
                    colSel = colSel,
                    onColSel = { colSel = it },
                    textPresets = textPresets,
                    stickerItems = stickerItems,
                    collageSlots = colSlots,
                    onCollageSlots = { colSlots = it },
                    colSelSlot = colSelSlot,
                    onColSelSlot = { colSelSlot = it },
                    onAddSticker = { item ->
                        val p2 = CollageEngine.stickerPng(item.ch, File(context.cacheDir, "stickers"))
                        if (p2 != null) {
                            val st = CollageSticker(path = p2)
                            colStickers = colStickers + st
                            colSel = st.id
                        }
                    },
                                onPickCollage = onPickCollage,
                                modifier = Modifier.weight(1f)
                            )
                            Spacer(Modifier.height(8.dp))
                            Button(
                                onClick = { doExport() },
                                enabled = (if (mode == WorkMode.COLLAGE) collagePhotos.isNotEmpty() else selectedPhoto != null) && !busy,
                                shape = RoundedCornerShape(12.dp),
                                modifier = Modifier.fillMaxWidth().height(44.dp)
                            ) {
                                Text("导出到相册", fontWeight = FontWeight.SemiBold)
                            }
                        }
                    }
                } else {
                    // ======== 手机竖屏布局：顶精简栏 + 上 55% 画布 + 下 45% 抽屉参数 + 底部模式切换 ========
                    Column(modifier = Modifier.fillMaxSize()) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(MaterialTheme.colorScheme.surface)
                                .padding(horizontal = 12.dp, vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text("拾光室", fontWeight = FontWeight.Bold, fontSize = 16.sp, color = GleamAccent)
                            Spacer(Modifier.width(8.dp))
                            OutlinedButton(
                                onClick = if (mode == WorkMode.COLLAGE) onPickCollage else onPickPhoto,
                                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                                modifier = Modifier.height(GleamTouch)
                            ) {
                                Text("选照片", fontSize = 12.sp)
                            }
                            Spacer(Modifier.weight(1f))
                            IconButton(onClick = { darkTheme = !darkTheme }, modifier = Modifier.size(GleamTouch)) {
                                Icon(
                                    if (darkTheme) Icons.Default.LightMode else Icons.Default.DarkMode,
                                    contentDescription = "主题"
                                )
                            }
                            Button(
                                onClick = { doExport() },
                                enabled = (if (mode == WorkMode.COLLAGE) collagePhotos.isNotEmpty() else selectedPhoto != null) && !busy,
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 4.dp),
                                shape = RoundedCornerShape(16.dp),
                                modifier = Modifier.height(GleamTouch)
                            ) {
                                Text("导出", fontSize = 12.sp)
                            }
                        }

                        ZoomableCanvas(
                            bitmap = previewBmp,
                            busy = busy,
                            badge = if (mode == WorkMode.DEVELOP && isRaw14Bit) "RAW 14-bit" else null,
                            rects = if (mode == WorkMode.COLLAGE) colLayouts.firstOrNull { it.id == colLayoutId }?.rects else null,
                            selSlot = if (mode == WorkMode.COLLAGE) colSelSlot else null,
                            onPickSlot = { colSelSlot = it },
                            onSlotGesture = { i, dx, dy, z ->
                                val n = colLayouts.firstOrNull { it.id == colLayoutId }?.slots ?: colSlots.size
                                if (i < n) {
                                    val cur = colSlots.getOrNull(i) ?: CollageSlot()
                                    val nl = MutableList(n) { j -> colSlots.getOrNull(j) ?: CollageSlot() }
                                    nl[i] = cur.copy(
                                        panX = (cur.panX + dx).coerceIn(-1f, 1f),
                                        panY = (cur.panY + dy).coerceIn(-1f, 1f),
                                        zoom = (cur.zoom * z).coerceIn(1f, 4f)
                                    )
                                    colSlots = nl
                                    colSelSlot = i
                                }
                            },
                            onPickPhoto = if (mode == WorkMode.COLLAGE) onPickCollage else onPickPhoto,
                            modifier = Modifier.weight(0.54f).fillMaxWidth()
                        )

                        Column(
                            modifier = Modifier
                                .weight(0.46f)
                                .fillMaxWidth()
                                .background(MaterialTheme.colorScheme.surface)
                                .padding(horizontal = 12.dp, vertical = 8.dp)
                        ) {
                            ControlPanelBody(
                                mode = mode,
                                dark = darkTheme,
                                templates = templates,
                                curTplId = curTplId,
                                onSelectTpl = { t ->
                                    curTplId = t.id
                                    frameBar = t.bar
                                    frameRatio = t.ratio
                                    frameRadius = t.radius
                                    frameColor = t.color
                                },
                                frameBar = frameBar, onBarChange = { frameBar = it },
                                frameRatio = frameRatio, onRatioChange = { frameRatio = it },
                                frameRadius = frameRadius, onRadiusChange = { frameRadius = it },
                                frameColor = frameColor, onColorChange = { frameColor = it },
                                hist = hist,
                                presets = presets,
                                recipe = recipe,
                                onRecipeChange = { recipe = it },
                                devSubTab = devSubTab,
                                onDevSubTab = { devSubTab = it },
                                collageLayouts = colLayouts,
                                colLayoutId = colLayoutId,
                                onSelectLayout = { id ->
                                    colLayoutId = id
                                    colSlots = emptyList()
                                },
                                colAspect = colAspect, onAspect = { colAspect = it },
                                colPad = colPad, onColPad = { colPad = it },
                                colGutter = colGutter, onColGutter = { colGutter = it },
                                colRadius = colRadius, onColRadius = { colRadius = it },
                                colColor = colColor, onColColor = { colColor = it },
                                colCount = collagePhotos.size,
                    colSubTab = colSubTab,
                    onColSubTab = { colSubTab = it },
                    colTexts = colTexts,
                    onColTexts = { colTexts = it },
                    colStickers = colStickers,
                    colSel = colSel,
                    onColSel = { colSel = it },
                    textPresets = textPresets,
                    stickerItems = stickerItems,
                    collageSlots = colSlots,
                    onCollageSlots = { colSlots = it },
                    colSelSlot = colSelSlot,
                    onColSelSlot = { colSelSlot = it },
                    onAddSticker = { item ->
                        val p2 = CollageEngine.stickerPng(item.ch, File(context.cacheDir, "stickers"))
                        if (p2 != null) {
                            val st = CollageSticker(path = p2)
                            colStickers = colStickers + st
                            colSel = st.id
                        }
                    },
                                onPickCollage = onPickCollage,
                                modifier = Modifier.weight(1f)
                            )
                        }

                        NavigationBar(containerColor = MaterialTheme.colorScheme.surface, tonalElevation = 0.dp) {
                            WorkMode.entries.forEach { m ->
                                NavigationBarItem(
                                    selected = mode == m,
                                    onClick = { mode = m },
                                    icon = {
                                        Icon(
                                            when (m) {
                                                WorkMode.FRAME -> Icons.Default.CropOriginal
                                                WorkMode.DEVELOP -> Icons.Default.Tune
                                                WorkMode.COLLAGE -> Icons.Default.GridView
                                            },
                                            contentDescription = m.label
                                        )
                                    },
                                    label = { Text(m.label, fontSize = 11.sp) }
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ZoomableCanvas(
    bitmap: Bitmap?,
    busy: Boolean,
    badge: String?,
    onPickPhoto: () -> Unit,
    modifier: Modifier = Modifier,
    rects: List<List<Float>>? = null,
    selSlot: Int? = null,
    onPickSlot: (Int) -> Unit = {},
    onSlotGesture: (Int, Float, Float, Float) -> Unit = { _, _, _, _ -> }
) {
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }

    Box(
        modifier = modifier
            .background(MaterialTheme.colorScheme.background)
            .pointerInput(Unit) {
                detectTransformGestures { centroid, pan, zoom, _ ->
                    val r = rects
                    val b = bitmap
                    // 未放大时：手势落在格子内 → 只改该格的构图（拖动平移 / 双指缩放），画布本身不动
                    if (scale <= 1.01f && r != null && b != null) {
                        val padPx = 12.dp.toPx()
                        val availW = size.width - padPx * 2f
                        val availH = size.height - padPx * 2f
                        if (availW > 1f && availH > 1f) {
                            val k = minOf(availW / b.width, availH / b.height)
                            val dw = b.width * k
                            val dh = b.height * k
                            val ox = (size.width - dw) / 2f
                            val oy = (size.height - dh) / 2f
                            val nx = (centroid.x - ox) / dw
                            val ny = (centroid.y - oy) / dh
                            var hit = -1
                            r.forEachIndexed { i, rc ->
                                if (hit < 0 && rc.size >= 4 && nx >= rc[0] && nx <= rc[0] + rc[2] &&
                                    ny >= rc[1] && ny <= rc[1] + rc[3]
                                ) hit = i
                            }
                            if (hit >= 0) {
                                val cw = (r[hit][2] * dw).coerceAtLeast(1f)
                                val chh = (r[hit][3] * dh).coerceAtLeast(1f)
                                onSlotGesture(hit, pan.x / cw * 2f, pan.y / chh * 2f, zoom)
                                return@detectTransformGestures
                            }
                        }
                    }
                    scale = (scale * zoom).coerceIn(1f, 5f)
                    offset = if (scale > 1.01f) offset + pan else Offset.Zero
                }
            }
            .pointerInput(rects, bitmap) {
                detectTapGestures { pos ->
                    val r = rects ?: return@detectTapGestures
                    val b = bitmap ?: return@detectTapGestures
                    if (scale > 1.01f) return@detectTapGestures // 放大态先缩回 1x 再点选
                    val padPx = 12.dp.toPx()
                    val availW = size.width - padPx * 2f
                    val availH = size.height - padPx * 2f
                    if (availW <= 1f || availH <= 1f) return@detectTapGestures
                    val k = minOf(availW / b.width, availH / b.height)
                    val dw = b.width * k
                    val dh = b.height * k
                    val ox = (size.width - dw) / 2f
                    val oy = (size.height - dh) / 2f
                    val nx = (pos.x - ox) / dw
                    val ny = (pos.y - oy) / dh
                    r.forEachIndexed { i, rc ->
                        if (rc.size >= 4 && nx >= rc[0] && nx <= rc[0] + rc[2] &&
                            ny >= rc[1] && ny <= rc[1] + rc[3]
                        ) {
                            onPickSlot(i)
                            return@detectTapGestures
                        }
                    }
                }
            },
        contentAlignment = Alignment.Center
    ) {
        if (bitmap != null) {
            Image(
                bitmap = bitmap.asImageBitmap(),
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
                    .clip(RoundedCornerShape(14.dp))
                    .background(MaterialTheme.colorScheme.surface)
                    .clickable { onPickPhoto() }
                    .padding(horizontal = 24.dp, vertical = 20.dp)
            ) {
                Icon(Icons.Default.AddPhotoAlternate, contentDescription = null, tint = GleamAccent, modifier = Modifier.size(32.dp))
                Spacer(Modifier.height(8.dp))
                Text("点击从相册选择照片 / RAW", fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }

        if (badge != null) {
            Text(
                badge,
                fontSize = 10.sp,
                color = Color.White,
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(10.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .background(Color(0xBB111113))
                    .padding(horizontal = 8.dp, vertical = 3.dp)
            )
        }
        if (rects != null && selSlot != null && bitmap != null) {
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
                val rc = rects.getOrNull(selSlot)
                if (rc != null && rc.size >= 4) {
                    val padPx = 12.dp.toPx()
                    val availW = size.width - padPx * 2f
                    val availH = size.height - padPx * 2f
                    if (availW > 1f && availH > 1f) {
                        val k = minOf(availW / bitmap.width, availH / bitmap.height)
                        val dw = bitmap.width * k
                        val dh = bitmap.height * k
                        val ox = (size.width - dw) / 2f
                        val oy = (size.height - dh) / 2f
                        drawRect(
                            color = GleamAccent,
                            topLeft = Offset(ox + rc[0] * dw, oy + rc[1] * dh),
                            size = Size(rc[2] * dw, rc[3] * dh),
                            style = Stroke(width = 2.dp.toPx())
                        )
                    }
                }
            }
        }
        if (busy) {
            CircularProgressIndicator(
                color = GleamAccent,
                strokeWidth = 2.5.dp,
                modifier = Modifier.align(Alignment.TopStart).padding(12.dp).size(22.dp)
            )
        }
    }
}

@Composable
private fun ControlPanelBody(
    mode: WorkMode,
    dark: Boolean,
    templates: List<FrameTemplate>,
    curTplId: String,
    onSelectTpl: (FrameTemplate) -> Unit,
    frameBar: Float, onBarChange: (Float) -> Unit,
    frameRatio: Float, onRatioChange: (Float) -> Unit,
    frameRadius: Float, onRadiusChange: (Float) -> Unit,
    frameColor: Triple<Int, Int, Int>, onColorChange: (Triple<Int, Int, Int>) -> Unit,
    hist: Histogram256,
    presets: List<DevelopPreset>,
    recipe: EditRecipe,
    onRecipeChange: (EditRecipe) -> Unit,
    devSubTab: Int,
    onDevSubTab: (Int) -> Unit,
    collageLayouts: List<CollageLayout> = emptyList(),
    colLayoutId: String = "c4-grid",
    onSelectLayout: (String) -> Unit = {},
    colAspect: String = "square1x1",
    onAspect: (String) -> Unit = {},
    colPad: Float = 2.4f, onColPad: (Float) -> Unit = {},
    colGutter: Float = 1.6f, onColGutter: (Float) -> Unit = {},
    colRadius: Float = 2.0f, onColRadius: (Float) -> Unit = {},
    colColor: Triple<Int, Int, Int> = Triple(255, 255, 255),
    onColColor: (Triple<Int, Int, Int>) -> Unit = {},
    colCount: Int = 0,
    colSubTab: Int = 0,
    onColSubTab: (Int) -> Unit = {},
    colTexts: List<CollageText> = emptyList(),
    onColTexts: (List<CollageText>) -> Unit = {},
    colStickers: List<CollageSticker> = emptyList(),
    colSel: Long? = null,
    onColSel: (Long?) -> Unit = {},
    textPresets: List<TextPreset> = emptyList(),
    stickerItems: List<StickerItem> = emptyList(),
    onAddSticker: (StickerItem) -> Unit = {},
    collageSlots: List<CollageSlot> = emptyList(),
    onCollageSlots: (List<CollageSlot>) -> Unit = {},
    colSelSlot: Int? = null,
    onColSelSlot: (Int?) -> Unit = {},
    onPickCollage: () -> Unit = {},
    modifier: Modifier = Modifier
) {
    val panelScroll = remember(mode) { ScrollState(0) }
    Column(modifier = modifier.verticalScroll(panelScroll)) {
        when (mode) {
            WorkMode.FRAME -> {
                Text("版式模板", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    items(templates) { tpl ->
                        val sel = tpl.id == curTplId
                        FilterChip(
                            selected = sel,
                            onClick = { onSelectTpl(tpl) },
                            label = { Text(tpl.name, fontSize = 11.sp) },
                            modifier = Modifier.minimumInteractiveComponentSize()
                        )
                    }
                }
                Spacer(Modifier.height(10.dp))
                ParamSlider("底栏", frameBar, 0f..40f, "%.1f%%", onBarChange)
                ParamSlider("留白", frameRatio, 0f..12f, "%.1f%%", onRatioChange)
                ParamSlider("圆角", frameRadius, 0f..12f, "%.1f%%", onRadiusChange)
                Spacer(Modifier.height(8.dp))
                Text("底色", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                    listOf(
                        Triple(255, 255, 255),
                        Triple(247, 244, 238),
                        Triple(232, 232, 232),
                        Triple(20, 20, 20)
                    ).forEach { c ->
                        val sel = c == frameColor
                        Box(
                            modifier = Modifier
                                .size(GleamTouch)
                                .clip(CircleShape)
                                .clickable { onColorChange(c) },
                            contentAlignment = Alignment.Center
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(28.dp)
                                    .clip(CircleShape)
                                    .background(Color(c.first, c.second, c.third))
                                    .border(
                                        if (sel) 2.5.dp else 1.dp,
                                        if (sel) GleamAccent else MaterialTheme.colorScheme.outline,
                                        CircleShape
                                    )
                            )
                        }
                    }
                }
            }
            WorkMode.DEVELOP -> {
                HistogramView(hist = hist, dark = dark)
                Spacer(Modifier.height(8.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = devSubTab == 0,
                        onClick = { onDevSubTab(0) },
                        label = { Text("调色与预设", fontSize = 11.sp) },
                        modifier = Modifier.minimumInteractiveComponentSize()
                    )
                    FilterChip(
                        selected = devSubTab == 1,
                        onClick = { onDevSubTab(1) },
                        label = { Text("降噪与质感", fontSize = 11.sp) },
                        modifier = Modifier.minimumInteractiveComponentSize()
                    )
                }
                Spacer(Modifier.height(6.dp))
                if (devSubTab == 0) {
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        items(presets) { p ->
                            AssistChip(
                                onClick = { onRecipeChange(p.recipe) },
                                label = { Text(p.name, fontSize = 11.sp) },
                                modifier = Modifier.minimumInteractiveComponentSize()
                            )
                        }
                    }
                    Spacer(Modifier.height(6.dp))
                    ParamSlider("曝光", recipe.exposure, -3f..3f, "%+.2fEV") { onRecipeChange(recipe.copy(exposure = it)) }
                    ParamSlider("对比度", recipe.contrast, -100f..100f, "%.0f") { onRecipeChange(recipe.copy(contrast = it)) }
                    ParamSlider("高光", recipe.highlights, -100f..100f, "%.0f") { onRecipeChange(recipe.copy(highlights = it)) }
                    ParamSlider("阴影", recipe.shadows, -100f..100f, "%.0f") { onRecipeChange(recipe.copy(shadows = it)) }
                    ParamSlider("色温", recipe.temp, -100f..100f, "%.0f") { onRecipeChange(recipe.copy(temp = it)) }
                    ParamSlider("色调", recipe.tint, -100f..100f, "%.0f") { onRecipeChange(recipe.copy(tint = it)) }
                    ParamSlider("自然饱和", recipe.vibrance, -100f..100f, "%.0f") { onRecipeChange(recipe.copy(vibrance = it)) }
                    ParamSlider("饱和度", recipe.saturation, -100f..100f, "%.0f") { onRecipeChange(recipe.copy(saturation = it)) }
                } else {
                    ParamSlider("色彩降噪", recipe.denoiseColor, 0f..100f, "%.0f") { onRecipeChange(recipe.copy(denoiseColor = it)) }
                    ParamSlider("亮度降噪", recipe.denoiseLuma, 0f..100f, "%.0f") { onRecipeChange(recipe.copy(denoiseLuma = it)) }
                    ParamSlider("清晰度", recipe.clarity, -100f..100f, "%.0f") { onRecipeChange(recipe.copy(clarity = it)) }
                    ParamSlider("锐化", recipe.sharpen, 0f..100f, "%.0f") { onRecipeChange(recipe.copy(sharpen = it)) }
                    ParamSlider("暗角", recipe.vignette, -100f..100f, "%.0f") { onRecipeChange(recipe.copy(vignette = it)) }
                    ParamSlider("颗粒", recipe.grain, 0f..100f, "%.0f") { onRecipeChange(recipe.copy(grain = it)) }
                    ParamSlider("褪色", recipe.fade, 0f..100f, "%.0f") { onRecipeChange(recipe.copy(fade = it)) }
                }
            }
            WorkMode.COLLAGE -> {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf("版式", "文字", "贴纸").forEachIndexed { i, label ->
                        FilterChip(
                            selected = colSubTab == i,
                            onClick = { onColSubTab(i) },
                            label = { Text(label, fontSize = 11.sp) },
                            modifier = Modifier.minimumInteractiveComponentSize()
                        )
                    }
                }
                Spacer(Modifier.height(8.dp))
                if (colSubTab == 0) {
                Text("版式", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                collageLayouts.chunked(4).forEach { rowItems ->
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        modifier = Modifier.padding(vertical = 2.dp)
                    ) {
                        rowItems.forEach { l ->
                            val sel = l.id == colLayoutId
                            val fg = if (sel) GleamAccent else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.55f)
                            Column(
                                horizontalAlignment = Alignment.CenterHorizontally,
                                modifier = Modifier
                                    .width(64.dp)
                                    .height(60.dp)
                                    .clip(RoundedCornerShape(GleamRadius))
                                    .background(
                                        if (sel) GleamAccent.copy(alpha = 0.14f)
                                        else MaterialTheme.colorScheme.surfaceVariant
                                    )
                                    .clickable { onSelectLayout(l.id) }
                                    .padding(6.dp)
                            ) {
                                Canvas(modifier = Modifier.fillMaxWidth().weight(1f)) {
                                    val pad = 1.2f
                                    val rects = if (l.rects.isEmpty()) {
                                        val cols = if (l.slots <= 4) 2 else 3
                                        val rows = ((l.slots + cols - 1) / cols)
                                        List(l.slots) { i ->
                                            listOf(
                                                (i % cols).toFloat() / cols,
                                                (i / cols).toFloat() / rows,
                                                1f / cols,
                                                1f / rows
                                            )
                                        }
                                    } else l.rects
                                    rects.forEach { r ->
                                        if (r.size >= 4) {
                                            drawRect(
                                                color = fg,
                                                topLeft = Offset(r[0] * size.width + pad, r[1] * size.height + pad),
                                                size = Size(
                                                    (r[2] * size.width - pad * 2).coerceAtLeast(1f),
                                                    (r[3] * size.height - pad * 2).coerceAtLeast(1f)
                                                )
                                            )
                                        }
                                    }
                                }
                                Text(
                                    l.name.take(4),
                                    fontSize = 8.sp,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 1
                                )
                            }
                        }
                    }
                }
                Spacer(Modifier.height(10.dp))
                Text("画幅", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(4.dp))
                val aspects = listOf(
                    "square1x1" to "1:1",
                    "portrait3x4" to "3:4",
                    "portrait4x5" to "4:5",
                    "story9x16" to "9:16",
                    "landscape16x9" to "16:9",
                    "longVertical" to "竖长",
                    "longHorizontal" to "横长"
                )
                LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    items(aspects) { (k, label) ->
                        FilterChip(
                            selected = colAspect == k,
                            onClick = { onAspect(k) },
                            label = { Text(label, fontSize = 11.sp) },
                            modifier = Modifier.minimumInteractiveComponentSize()
                        )
                    }
                }
                Spacer(Modifier.height(6.dp))
                ParamSlider("外边距", colPad, 0f..12f, "%.1f%%", onColPad)
                ParamSlider("格间距", colGutter, 0f..8f, "%.1f%%", onColGutter)
                ParamSlider("圆角", colRadius, 0f..12f, "%.1f%%", onColRadius)
                Spacer(Modifier.height(8.dp))
                Text("底色", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                    listOf(
                        Triple(255, 255, 255),
                        Triple(247, 244, 238),
                        Triple(232, 232, 232),
                        Triple(20, 20, 20)
                    ).forEach { c ->
                        val sel = c == colColor
                        Box(
                            modifier = Modifier
                                .size(GleamTouch)
                                .clip(CircleShape)
                                .clickable { onColColor(c) },
                            contentAlignment = Alignment.Center
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(28.dp)
                                    .clip(CircleShape)
                                    .background(Color(c.first, c.second, c.third))
                                    .border(
                                        if (sel) 2.5.dp else 1.dp,
                                        if (sel) GleamAccent else MaterialTheme.colorScheme.outline,
                                        CircleShape
                                    )
                            )
                        }
                    }
                }
                Spacer(Modifier.height(8.dp))
                Button(
                    onClick = onPickCollage,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth().height(GleamTouch)
                ) {
                    Text("选择照片（已选 $colCount 张）", fontSize = 12.sp)
                }
                Spacer(Modifier.height(8.dp))
                if (colSelSlot != null && collageSlots.size > colSelSlot) {
                    val si = colSelSlot
                    val st = collageSlots[si]
                    fun updSlot(f: (CollageSlot) -> CollageSlot) {
                        onCollageSlots(collageSlots.mapIndexed { i, x -> if (i == si) f(x) else x })
                    }
                    Spacer(Modifier.height(6.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "格子 ${si + 1}",
                        fontSize = 11.sp,
                        color = GleamAccent,
                        modifier = Modifier.weight(1f)
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            Button(
                                onClick = { updSlot { it.copy(rot = (it.rot + 1) % 4) } },
                                shape = RoundedCornerShape(10.dp),
                                contentPadding = PaddingValues(horizontal = 10.dp)
                            ) { Text("转 90°", fontSize = 10.sp) }
                            OutlinedButton(
                                onClick = { updSlot { CollageSlot() }; onColSelSlot(null) },
                                shape = RoundedCornerShape(10.dp),
                                contentPadding = PaddingValues(horizontal = 10.dp)
                            ) { Text("清空", fontSize = 10.sp) }
                            }
                        }
                    ParamSlider("横向", st.panX, -1f..1f, "%.2f") { v ->
                        updSlot { it.copy(panX = v) }
                        }
                    ParamSlider("纵向", st.panY, -1f..1f, "%.2f") { v ->
                        updSlot { it.copy(panY = v) }
                        }
                    ParamSlider("缩放", st.zoom, 1f..4f, "%.2f") { v ->
                        updSlot { it.copy(zoom = v) }
                        }
                    Text(
                        "提示：轻点画布选中格子；双指捏合缩放预览，放大状态请先回到 1x 再点选",
                        fontSize = 9.5.sp,
                        color = MaterialTheme.colorScheme.outline
                    )
                    } else {
                    Text(
                        "轻点画布上的格子可单独调横向 / 纵向 / 缩放 / 旋转",
                        fontSize = 9.5.sp,
                        color = MaterialTheme.colorScheme.outline
                )
                }
                } else if (colSubTab == 1) {
                    CollageTextPanel(
                        texts = colTexts,
                        onTexts = onColTexts,
                        sel = colSel,
                        onSel = onColSel,
                        presets = textPresets
                    )
                } else {
                    CollageStickerPanel(
                        items = stickerItems,
                        onAdd = onAddSticker,
                        count = colStickers.size
                    )
                }
            }
        }
    }
}

@Composable
private fun CollageTextPanel(
    texts: List<CollageText>,
    onTexts: (List<CollageText>) -> Unit,
    sel: Long?,
    onSel: (Long?) -> Unit,
    presets: List<TextPreset>
) {
    val cur = texts.firstOrNull { it.id == sel }
    fun upd(f: (CollageText) -> CollageText) {
        val id = cur?.id ?: return
        onTexts(texts.map { if (it.id == id) f(it) else it })
    }
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        listOf("+ 地点标注", "+ 配文").forEachIndexed { i, label ->
            Button(
                onClick = {
                    val base = presets.getOrNull(if (i == 0) 0 else 1)
                    val t = CollageText(
                        text = if (i == 0) "屯溪老街" else "在这里，遇见慢下来的时光",
                        y = if (i == 0) 0.42f else 0.60f,
                        fontSize = base?.fontSize ?: 0.056f,
                        letterSpacing = base?.letterSpacing ?: 0.05f,
                        lineHeight = base?.lineHeight ?: 1.32f,
                        maxWidth = base?.maxWidth ?: 0.88f,
                        color = base?.color ?: 0xFFFFFFFF.toInt(),
                        styleJson = base?.styleJson ?: CollageText().styleJson
                    )
                    onTexts(texts + t)
                    onSel(t.id)
                },
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.weight(1f).height(GleamTouch)
            ) {
                Text(label, fontSize = 11.sp)
            }
        }
    }
    Spacer(Modifier.height(8.dp))
    if (texts.isEmpty()) {
        Text(
            "还没有文字图层，点上面的按钮添加",
            fontSize = 10.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
    }
    texts.forEach { t ->
        val on = t.id == sel
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = GleamTouch)
                .clip(RoundedCornerShape(GleamRadius))
                .background(
                    if (on) GleamAccent.copy(alpha = 0.12f)
                    else MaterialTheme.colorScheme.surfaceVariant
                )
                .clickable { onSel(t.id) }
                .padding(start = 10.dp)
        ) {
            Text(
                t.text.ifBlank { "（空）" }.take(14),
                fontSize = 11.sp,
                maxLines = 1,
                modifier = Modifier.weight(1f),
                color = if (on) GleamAccent else MaterialTheme.colorScheme.onSurface
            )
            IconButton(
                onClick = {
                    onTexts(texts.filter { it.id != t.id })
                    if (on) onSel(null)
                },
                modifier = Modifier.size(GleamTouch)
            ) {
                Icon(Icons.Default.Delete, contentDescription = "删除", tint = GleamAccent)
            }
        }
        Spacer(Modifier.height(4.dp))
    }
    if (cur != null) {
        Spacer(Modifier.height(4.dp))
        OutlinedTextField(
            value = cur.text,
            onValueChange = { v -> upd { it.copy(text = v) } },
            label = { Text("文字内容", fontSize = 10.sp) },
            textStyle = androidx.compose.ui.text.TextStyle(fontSize = 13.sp),
            modifier = Modifier.fillMaxWidth().imePadding(),
            shape = RoundedCornerShape(GleamRadius),
            maxLines = 4
        )
        Spacer(Modifier.height(8.dp))
        Text("样式", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(4.dp))
        LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            items(presets) { pv ->
                FilterChip(
                    selected = cur.styleJson == pv.styleJson,
                    onClick = {
                        upd {
                            it.copy(
                                styleJson = pv.styleJson,
                                fontSize = pv.fontSize,
                                letterSpacing = pv.letterSpacing,
                                lineHeight = pv.lineHeight,
                                maxWidth = pv.maxWidth
                            )
                        }
                    },
                    label = { Text(pv.name, fontSize = 11.sp) },
                    modifier = Modifier.minimumInteractiveComponentSize()
                )
            }
        }
        Spacer(Modifier.height(6.dp))
        ParamSlider("字号", cur.fontSize * 1000f, 20f..140f, "%.0f") { v ->
            upd { it.copy(fontSize = v / 1000f) }
        }
        ParamSlider("字距", cur.letterSpacing * 100f, 0f..30f, "%.0f") { v ->
            upd { it.copy(letterSpacing = v / 100f) }
        }
        ParamSlider("行距", cur.lineHeight, 0.8f..2.5f, "%.2f") { v ->
            upd { it.copy(lineHeight = v) }
        }
        ParamSlider("旋转", cur.rotationDeg, -180f..180f, "%.0f") { v ->
            upd { it.copy(rotationDeg = v) }
        }
        Spacer(Modifier.height(6.dp))
        Text("颜色", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(4.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            listOf(
                0xFFFFFFFF.toInt(), 0xFF141414.toInt(), 0xFFEC5E00.toInt(),
                0xFFFFD400.toInt(), 0xFFE53935.toInt(), 0xFF1E88E5.toInt()
            ).forEach { c ->
                Box(
                    modifier = Modifier.size(GleamTouch).clip(CircleShape).clickable {
                        upd { it.copy(color = c) }
                    },
                    contentAlignment = Alignment.Center
                ) {
                    Box(
                        modifier = Modifier
                            .size(26.dp)
                            .clip(CircleShape)
                            .background(Color(c))
                            .border(
                                if (c == cur.color) 2.5.dp else 1.dp,
                                if (c == cur.color) GleamAccent else MaterialTheme.colorScheme.outline,
                                CircleShape
                            )
                    )
                }
            }
        }
    }
}

@Composable
private fun CollageStickerPanel(
    items: List<StickerItem>,
    onAdd: (StickerItem) -> Unit,
    count: Int
) {
    Text(
        "内置贴纸 ${items.size} 个 · 已贴 $count",
        fontSize = 11.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant
    )
    Spacer(Modifier.height(6.dp))
    items.chunked(7).take(12).forEach { row ->
        Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            row.forEach { st ->
                Box(
                    modifier = Modifier
                        .size(GleamTouch)
                        .clip(RoundedCornerShape(10.dp))
                        .background(MaterialTheme.colorScheme.surfaceVariant)
                        .clickable { onAdd(st) },
                    contentAlignment = Alignment.Center
                ) {
                    Text(st.ch, fontSize = 20.sp)
                }
            }
        }
        Spacer(Modifier.height(2.dp))
    }
    Spacer(Modifier.height(8.dp))
    Text(
        "点一下贴到画布中央；拖动、缩放与删除将在画布手势阶段接入",
        fontSize = 9.5.sp,
        color = MaterialTheme.colorScheme.outline
    )
}

@Composable
private fun ParamSlider(
    label: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    fmt: String,
    onValueChange: (Float) -> Unit
) {
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
        Text(
            label,
            fontSize = 11.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(56.dp)
        )
        GleamSlider(
            value = value,
            range = range,
            onChange = onValueChange,
            modifier = Modifier.weight(1f)
        )
        Text(
            String.format(fmt, value),
            fontSize = 10.sp,
            color = if (SliderBus.interacting) GleamAccent else MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(48.dp)
        )
    }
}
