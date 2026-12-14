package com.gleamstudio.app.ui

import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Redo
import androidx.compose.material.icons.automirrored.filled.Undo
import androidx.compose.material.icons.filled.AddPhotoAlternate
import androidx.compose.material.icons.filled.GridView
import androidx.compose.material.icons.filled.Photo
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.NavigationRailItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import kotlin.math.abs
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gleamstudio.app.engine.CollageEngine
import com.gleamstudio.app.engine.CollageLayout
import com.gleamstudio.app.engine.CollageParams
import com.gleamstudio.app.engine.CollageSlot
import com.gleamstudio.app.engine.CollageSticker
import com.gleamstudio.app.engine.CollageText
import com.gleamstudio.app.engine.DevelopPreset
import com.gleamstudio.app.engine.EditRecipe
import com.gleamstudio.app.engine.FrameTemplate
import com.gleamstudio.app.engine.GleamEngine
import com.gleamstudio.app.engine.Histogram256
import com.gleamstudio.app.engine.StickerItem
import com.gleamstudio.app.engine.TextPreset
import com.gleamstudio.app.storage.GleamPrefs
import com.gleamstudio.app.storage.MediaBridge
import com.gleamstudio.app.storage.ThemeMode
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

enum class WorkMode(val label: String, val icon: ImageVector) {
    FRAME("相框", Icons.Default.Photo),
    DEVELOP("修图", Icons.Default.Tune),
    COLLAGE("拼图", Icons.Default.GridView)
}

/** 撤销/重做快照（覆盖三大工作台参数） */
private data class HistorySnapshot(
    val mode: WorkMode,
    val curTplId: String,
    val frameBar: Float,
    val frameRatio: Float,
    val frameRadius: Float,
    val frameColor: Triple<Int, Int, Int>,
    val frameExtras: FrameExtras,
    val recipe: EditRecipe,
    val colLayoutId: String,
    val colAspect: String,
    val colPad: Float,
    val colGutter: Float,
    val colRadius: Float,
    val colColor: Triple<Int, Int, Int>,
    val collageSlots: List<CollageSlot>,
    val colTexts: List<CollageText>,
    val colStickers: List<CollageSticker>
)

@Composable
fun GleamApp(
    selectedPhoto: File?,
    collagePhotos: List<File?>,
    onPickPhoto: () -> Unit,
    onPickRaw: () -> Unit,
    onPickCollage: () -> Unit,
    onPickSlotPhoto: (Int) -> Unit,
    onClearSlotPhoto: (Int) -> Unit,
    onClearCollage: () -> Unit,
    onShuffleCollage: () -> Unit,
    onSwapPhotos: (Int, Int) -> Unit,
    onRestoreCollagePhotos: (List<File?>) -> Unit,
    onSendPhotoToCollage: (File) -> Unit,
    pendingRestoreFiles: List<File> = emptyList(),
    onPickRestorePhotos: () -> Unit = {},
    onConsumeRestoreFiles: () -> Unit = {},
    hasStoragePermission: Boolean = true,
    hasAllFilesPermission: Boolean = true,
    onRequestStoragePermission: ((Boolean) -> Unit) -> Unit = { it(true) },
    onRequestAllFilesPermission: () -> Unit = {}
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }

    // 全局设置（持久化到 SharedPreferences）
    var settings by remember { mutableStateOf(GleamPrefs.load(context)) }
    var showSettings by remember { mutableStateOf(false) }
    var dismissedAllFilesPrompt by remember { mutableStateOf(false) }
    var cacheBytes by remember { mutableStateOf(0L) }

    val systemDark = isSystemInDarkTheme()
    val darkTheme = when (settings.themeMode) {
        ThemeMode.SYSTEM -> systemDark
        ThemeMode.DARK -> true
        ThemeMode.LIGHT -> false
    }
    LaunchedEffect(settings.hapticsEnabled) {
        SliderBus.hapticsEnabled = settings.hapticsEnabled
    }


    var mode by remember { mutableStateOf(WorkMode.FRAME) }
    var immersive by remember { mutableStateOf(false) }
    var drawerLevel by remember { mutableIntStateOf(1) } // 0=缩到最底只留手柄与子标签 1=默认半展开 2=展开高抽屉

    // 相框工作台状态
    var templates by remember { mutableStateOf<List<FrameTemplate>>(emptyList()) }
    var curTplId by remember { mutableStateOf("classic_white") }
    var frameBar by remember { mutableFloatStateOf(10f) }
    var frameRatio by remember { mutableFloatStateOf(2f) }
    var frameRadius by remember { mutableFloatStateOf(0f) }
    var frameColor by remember { mutableStateOf(Triple(255, 255, 255)) }
    var frameExtras by remember { mutableStateOf(FrameExtras()) }
    var frameSubTab by remember { mutableIntStateOf(0) }

    // 修图工作台状态
    var presets by remember { mutableStateOf<List<DevelopPreset>>(emptyList()) }
    var recipe by remember { mutableStateOf(EditRecipe()) }
    var devSubTab by remember { mutableIntStateOf(0) }
    var isRaw14Bit by remember { mutableStateOf(false) }
    var abOriginal by remember { mutableStateOf(false) }
    var histogram by remember { mutableStateOf(Histogram256()) }

    // 拼图工作台状态
    var collageLayouts by remember { mutableStateOf<List<CollageLayout>>(emptyList()) }
    var colLayoutId by remember { mutableStateOf("c4-grid") }
    var colAspect by remember { mutableStateOf("square1x1") }
    var colPad by remember { mutableFloatStateOf(2.4f) }
    var colGutter by remember { mutableFloatStateOf(1.6f) }
    var colRadius by remember { mutableFloatStateOf(2.0f) }
    var colColor by remember { mutableStateOf(Triple(255, 255, 255)) }
    var colSubTab by remember { mutableIntStateOf(0) }
    var collageSlots by remember { mutableStateOf<List<CollageSlot>>(emptyList()) }
    var colSelSlot by remember { mutableStateOf<Int?>(null) }
    var colSwapFrom by remember { mutableStateOf<Int?>(null) }
    var colTexts by remember { mutableStateOf<List<CollageText>>(emptyList()) }
    var colStickers by remember { mutableStateOf<List<CollageSticker>>(emptyList()) }
    var colSelLayer by remember { mutableStateOf<Long?>(null) }
    var textPresets by remember { mutableStateOf<List<TextPreset>>(emptyList()) }
    var stickerItems by remember { mutableStateOf<List<StickerItem>>(emptyList()) }
    var quickEditTextId by remember { mutableStateOf<Long?>(null) }

    // 预览图与原图对比底图
    var previewBmp by remember { mutableStateOf<Bitmap?>(null) }
    var originalBmp by remember { mutableStateOf<Bitmap?>(null) }
    var isPreviewing by remember { mutableStateOf(false) }
    var isExporting by remember { mutableStateOf(false) }
    var isLoading by remember { mutableStateOf(false) }
    var lastExportUri by remember { mutableStateOf<Uri?>(null) }
    var lastExportMime by remember { mutableStateOf("image/jpeg") }

    // 撤销 / 重做栈（上限 30 步）
    var undoStack by remember { mutableStateOf<List<HistorySnapshot>>(emptyList()) }
    var redoStack by remember { mutableStateOf<List<HistorySnapshot>>(emptyList()) }

    fun captureSnapshot() = HistorySnapshot(
        mode, curTplId, frameBar, frameRatio, frameRadius, frameColor, frameExtras,
        recipe, colLayoutId, colAspect, colPad, colGutter, colRadius, colColor,
        collageSlots, colTexts, colStickers
    )

    fun pushUndo() {
        val snap = captureSnapshot()
        if (undoStack.lastOrNull() != snap) {
            undoStack = (undoStack + snap).takeLast(30)
            redoStack = emptyList()
        }
    }

    fun applySnapshot(s: HistorySnapshot) {
        mode = s.mode; curTplId = s.curTplId;
        frameBar = s.frameBar; frameRatio = s.frameRatio; frameRadius = s.frameRadius
        frameColor = s.frameColor; frameExtras = s.frameExtras
        recipe = s.recipe
        colLayoutId = s.colLayoutId; colAspect = s.colAspect
        colPad = s.colPad; colGutter = s.colGutter; colRadius = s.colRadius; colColor = s.colColor
        collageSlots = s.collageSlots; colTexts = s.colTexts; colStickers = s.colStickers
    }

    fun doUndo() {
        val prev = undoStack.lastOrNull() ?: return
        redoStack = (redoStack + captureSnapshot()).takeLast(30)
        undoStack = undoStack.dropLast(1)
        applySnapshot(prev)
    }

    fun doRedo() {
        val next = redoStack.lastOrNull() ?: return
        undoStack = (undoStack + captureSnapshot()).takeLast(30)
        redoStack = redoStack.dropLast(1)
        applySnapshot(next)
    }

    LaunchedEffect(Unit) {
        SliderBus.onCommitStart = { pushUndo() }
    }

    // 首次加载内置模板 / 预设 / 拼图版式 / 贴纸
    LaunchedEffect(Unit) {
        withContext(Dispatchers.IO) {
            templates = GleamEngine.listFrameTemplates()
            presets = GleamEngine.listDevelopPresets()
            collageLayouts = CollageEngine.listLayouts()
            textPresets = CollageEngine.textPresets()
            stickerItems = CollageEngine.stickerList()
            if (templates.isNotEmpty() && templates.none { it.id == curTplId }) {
                curTplId = templates.first().id
            }
        }
    }

    // 读取带 EXIF 方向校正的缩略原图（相框模式长按对比；修图模式打开 RAW 后由 Rust 生成精准原图）
    LaunchedEffect(selectedPhoto) {
        if (selectedPhoto == null) {
            originalBmp = null
            return@LaunchedEffect
        }
        originalBmp = withContext(Dispatchers.IO) {
            MediaBridge.decodeOrientedThumbnail(selectedPhoto, 1280)
        }
    }

    // 切换修图照片时打开 Rust 14-bit RAW / RGB 缓存
    LaunchedEffect(mode, selectedPhoto, settings.previewQuality) {
        if (mode == WorkMode.DEVELOP && selectedPhoto != null) {
            isLoading = true
            val res = withContext(Dispatchers.IO) {
                GleamEngine.openDevelop(selectedPhoto.absolutePath, settings.previewQuality.settleSide)
            }
            if (res.ok) {
                isRaw14Bit = res.isRaw14Bit
                recipe = res.recipe
                // 用零配方走 Rust 生成精准的 14-bit RAW / EXIF 校正原图，确保长按与 A/B 对比 100% 准确
                val zeroPrev = withContext(Dispatchers.IO) {
                    GleamEngine.renderDevelopPreview(EditRecipe())
                }
                if (zeroPrev.bitmap != null) originalBmp = zeroPrev.bitmap
            }
            isLoading = false
        }
    }

    fun frameParamsJson(includeExport: Boolean = false): String = JSONObject().apply {
        put("bar", frameBar.toDouble())
        put("ratio", frameRatio.toDouble())
        put("radius", frameRadius.toDouble())
        put("color", JSONArray(listOf(frameColor.first, frameColor.second, frameColor.third)))
        put("show_model", frameExtras.showModel)
        put("show_params", frameExtras.showParams)
        put("show_lens", frameExtras.showLens)
        put("show_author", frameExtras.showAuthor)
        put("show_date", frameExtras.showDate)
        put("show_gps", frameExtras.showGps)
        put("show_logo", frameExtras.showLogo)
        if (frameExtras.ovModel.isNotBlank()) put("ov_model", frameExtras.ovModel)
        if (frameExtras.ovParams.isNotBlank()) put("ov_params", frameExtras.ovParams)
        if (frameExtras.ovArtist.isNotBlank()) put("ov_artist", frameExtras.ovArtist)
        if (frameExtras.ovGps.isNotBlank()) put("ov_gps", frameExtras.ovGps)
        if (includeExport) {
            put("exif_mode", settings.exifMode.wire)
            put("format", settings.exportFormat.ext)
            put("restore_mode", settings.restoreMode.wire)
        }
    }.toString()

    // 渲染相框预览（拖动时降档 + 松手补高清；Rust 端已缓存原图与字体）
    LaunchedEffect(
        mode, selectedPhoto, curTplId, frameBar, frameRatio, frameRadius, frameColor, frameExtras,
        SliderBus.interacting, SliderBus.commitTick, settings.previewQuality
    ) {
        if (mode != WorkMode.FRAME || selectedPhoto == null) return@LaunchedEffect
        val fast = SliderBus.interacting
        if (fast) delay(28)
        isPreviewing = !fast
        val side = if (fast) settings.previewQuality.dragSide else settings.previewQuality.settleSide
        val pJson = frameParamsJson(false)
        previewBmp = withContext(Dispatchers.IO) {
            GleamEngine.renderFramePreview(selectedPhoto.absolutePath, curTplId, pJson, side)
        }
        isPreviewing = false
    }

    // 渲染修图预览 + 256 级直方图
    LaunchedEffect(mode, selectedPhoto, recipe, abOriginal, SliderBus.interacting, SliderBus.commitTick) {
        if (mode != WorkMode.DEVELOP || selectedPhoto == null) return@LaunchedEffect
        if (abOriginal) {
            previewBmp = originalBmp
            return@LaunchedEffect
        }
        val fast = SliderBus.interacting
        if (fast) delay(24)
        var res = withContext(Dispatchers.IO) {
            GleamEngine.renderDevelopPreview(recipe)
        }
        // 若此前因系统 onTrimMemory 释放了 Rust RAW 缓存，自动无感重建并重渲一次
        if (res.bitmap == null) {
            val reopened = withContext(Dispatchers.IO) {
                GleamEngine.openDevelop(selectedPhoto.absolutePath, settings.previewQuality.settleSide)
            }
            if (reopened.ok) {
                res = withContext(Dispatchers.IO) { GleamEngine.renderDevelopPreview(recipe) }
            }
        }
        if (res.bitmap != null) {
            previewBmp = res.bitmap
            histogram = res.histogram
        }
    }

    // 渲染拼图预览（文字/贴纸拖动期间完全不触发这里，松手提交后才渲染一次）
    LaunchedEffect(
        mode, collagePhotos, colLayoutId, colAspect, colPad, colGutter, colRadius, colColor,
        collageSlots, colTexts, colStickers, SliderBus.interacting, SliderBus.commitTick, settings.previewQuality
    ) {
        if (mode != WorkMode.COLLAGE) return@LaunchedEffect
        val fast = SliderBus.interacting
        if (fast) delay(28)
        isPreviewing = !fast
        val side = if (fast) settings.previewQuality.dragSide else settings.previewQuality.settleSide
        val params = CollageParams(
            layoutId = colLayoutId,
            aspect = colAspect,
            outerPad = colPad,
            gutter = colGutter,
            radius = colRadius,
            color = colColor,
            paths = collagePhotos.map { it?.absolutePath },
            slots = collageSlots,
            texts = colTexts,
            stickers = colStickers
        )
        previewBmp = withContext(Dispatchers.IO) {
            CollageEngine.renderPreview(params, side)
        }
        isPreviewing = false
    }

    // 同步拼图格子数组长度与当前版式槽位数
    val curLayout = collageLayouts.firstOrNull { it.id == colLayoutId }
    val slotCount = curLayout?.slots ?: 4
    LaunchedEffect(slotCount) {
        if (collageSlots.size != slotCount) {
            collageSlots = List(slotCount) { i -> collageSlots.getOrNull(i) ?: CollageSlot() }
        }
        if (colSelSlot != null && colSelSlot!! >= slotCount) colSelSlot = null
    }

    // 批量从相框成品还原原图（自动识别内嵌原图 / 裁切索引，还原后存入 DCIM/拾光室）
    LaunchedEffect(pendingRestoreFiles) {
        if (pendingRestoreFiles.isEmpty()) return@LaunchedEffect
        val files = pendingRestoreFiles.toList()
        onConsumeRestoreFiles()
        isExporting = true
        var nFull = 0
        var nCrop = 0
        var lastUri: Uri? = null
        var lastMime = "image/jpeg"
        var lastErr = ""
        withContext(Dispatchers.IO) {
            val stamp = System.currentTimeMillis()
            files.forEachIndexed { idx, f ->
                val base = File(context.cacheDir, "restore_${stamp}_$idx").absolutePath
                val r = GleamEngine.restoreImage(f.absolutePath, base)
                if (r.ok && r.path.isNotBlank()) {
                    val outFile = File(r.path)
                    if (outFile.exists()) {
                        val ext = r.ext.lowercase().ifBlank { "jpg" }
                        val mime = when (ext) {
                            "png" -> "image/png"
                            "webp" -> "image/webp"
                            else -> "image/jpeg"
                        }
                        val stem = f.nameWithoutExtension.removeSuffix("_framed")
                        val uri = MediaBridge.saveToGallery(context, outFile, "${stem}_restored_$idx.$ext", mime)
                        runCatching { outFile.delete() }
                        if (uri != null) {
                            if (r.mode == "full") nFull++ else nCrop++
                            lastUri = uri
                            lastMime = mime
                        }
                    }
                } else if (r.error.isNotBlank()) {
                    lastErr = r.error
                }
            }
        }
        isExporting = false
        val total = nFull + nCrop
        if (total > 0 && lastUri != null) {
            lastExportUri = lastUri
            lastExportMime = lastMime
            val res = snackbar.showSnackbar(
                message = "已还原 $total 张原图（内嵌 $nFull · 裁切 $nCrop）至 Download/拾光室",
                actionLabel = "查看",
                duration = SnackbarDuration.Long
            )
            if (res == SnackbarResult.ActionPerformed) {
                MediaBridge.openInGallery(context, lastUri!!, lastMime)
            }
        } else {
            snackbar.showSnackbar(
                lastErr.ifBlank { "未检测到可恢复信息（仅「裁切索引」或「内嵌原图」导出的成品支持还原）" }
            )
        }
    }

    fun runExportInternal() {
        if (isExporting) return
        scope.launch {
            isExporting = true
            val ext = settings.exportFormat.ext
            val mime = settings.exportFormat.mime
            val stamp = System.currentTimeMillis()
            val tmp = File(context.cacheDir, "export_${mode.name.lowercase()}_$stamp.$ext")
            val (ok, err) = withContext(Dispatchers.IO) {
                when (mode) {
                    WorkMode.FRAME -> {
                        val p = selectedPhoto ?: return@withContext false to "请先选择照片"
                        GleamEngine.exportFrame(
                            p.absolutePath, tmp.absolutePath, curTplId,
                            frameParamsJson(includeExport = true),
                            settings.jpegQuality, settings.exportMaxSide
                        )
                    }
                    WorkMode.DEVELOP -> {
                        val p = selectedPhoto ?: return@withContext false to "请先选择照片"
                        GleamEngine.exportDevelop(
                            p.absolutePath, tmp.absolutePath, recipe,
                            settings.jpegQuality, settings.exportMaxSide, settings.exifMode.wire
                        )
                    }
                    WorkMode.COLLAGE -> {
                        val params = CollageParams(
                            layoutId = colLayoutId,
                            aspect = colAspect,
                            outerPad = colPad,
                            gutter = colGutter,
                            radius = colRadius,
                            color = colColor,
                            paths = collagePhotos.map { it?.absolutePath },
                            slots = collageSlots,
                            texts = colTexts,
                            stickers = colStickers
                        )
                        val colMax = if (settings.exportMaxSide == 0) 4096 else settings.exportMaxSide
                        CollageEngine.export(params, tmp.absolutePath, settings.jpegQuality, colMax, ext)
                    }
                }
            }
            val saveRes = if (ok) {
                withContext(Dispatchers.IO) {
                    MediaBridge.saveToGalleryDetailed(context, tmp, "Gleam_${mode.name}_$stamp.$ext", mime)
                }
            } else MediaBridge.SaveGalleryResult(null, error = err)
            isExporting = false

            if (saveRes.uri != null) {
                lastExportUri = saveRes.uri
                lastExportMime = mime
                val res = snackbar.showSnackbar(
                    message = "已导出至 ${saveRes.folder}（${settings.exportFormat.label}）",
                    actionLabel = "查看",
                    duration = SnackbarDuration.Long
                )
                if (res == SnackbarResult.ActionPerformed) {
                    MediaBridge.openInGallery(context, saveRes.uri, mime)
                }
            } else {
                val reason = err.ifBlank { saveRes.error.ifBlank { "写入相册被系统拒绝" } }
                val act = snackbar.showSnackbar(
                    message = "保存失败：$reason",
                    actionLabel = "去授权",
                    duration = SnackbarDuration.Long
                )
                if (act == SnackbarResult.ActionPerformed) {
                    if (!hasAllFilesPermission) onRequestAllFilesPermission()
                    else MediaBridge.openAppSettings(context)
                }
            }
        }
    }

    fun doExport() {
        if (isExporting) return
        if (MediaBridge.hasMediaPermission(context)) {
            runExportInternal()
        } else {
            onRequestStoragePermission { granted ->
                if (granted) {
                    runExportInternal()
                } else {
                    // 即使仅部分授权或未显式授予，也尝试 MediaStore 写入；若仍失败则引导跳转权限设置页
                    runExportInternal()
                }
            }
        }
    }

    fun doSaveRecipeSidecar() {
        val p = selectedPhoto ?: return
        scope.launch {
            val saved = withContext(Dispatchers.IO) {
                runCatching {
                    val out = File(MediaBridge.recipesDir(context), "${p.name}.gs.json")
                    out.writeText(recipe.toJson())
                    out.name
                }.getOrNull()
            }
            snackbar.showSnackbar(if (saved != null) "已保存配方：$saved" else "配方保存失败")
        }
    }

    fun doSaveCollageProject() {
        scope.launch {
            val ok = withContext(Dispatchers.IO) {
                runCatching {
                    val dir = MediaBridge.projectsDir(context)
                    val f = File(dir, "latest.gsc.json")
                    val params = CollageParams(
                        layoutId = colLayoutId, aspect = colAspect,
                        outerPad = colPad, gutter = colGutter, radius = colRadius, color = colColor,
                        paths = collagePhotos.map { it?.absolutePath },
                        slots = collageSlots, texts = colTexts, stickers = colStickers
                    )
                    f.writeText(params.toJson(0))
                    true
                }.getOrDefault(false)
            }
            snackbar.showSnackbar(if (ok) "拼图工程已保存" else "保存失败")
        }
    }

    fun doOpenCollageProject() {
        scope.launch {
            val loadedPair = withContext(Dispatchers.IO) {
                runCatching {
                    val f = File(MediaBridge.projectsDir(context), "latest.gsc.json")
                    if (!f.exists()) return@runCatching null
                    val raw = f.readText()
                    val params = CollageParams.fromJson(raw)
                    val arr = JSONObject(raw).optJSONArray("paths")
                    val files = if (arr == null) emptyList() else List(arr.length()) { idx ->
                        val ps = arr.optString(idx, "")
                        if (ps.isNotBlank() && File(ps).exists()) File(ps) else null
                    }
                    params to files
                }.getOrNull()
            }
            if (loadedPair != null) {
                val (loaded, restoredFiles) = loadedPair
                pushUndo()
                colLayoutId = loaded.layoutId
                colAspect = loaded.aspect
                colPad = loaded.outerPad
                colGutter = loaded.gutter
                colRadius = loaded.radius
                colColor = loaded.color
                if (loaded.slots.isNotEmpty()) collageSlots = loaded.slots
                colTexts = loaded.texts
                colStickers = loaded.stickers
                if (restoredFiles.any { it != null }) onRestoreCollagePhotos(restoredFiles)
                val miss = restoredFiles.count { it == null }
                snackbar.showSnackbar(if (miss > 0) "已恢复工程（$miss 张原图已清理，可点击空格重选）" else "已完整恢复拼图工程与照片")
            } else {
                snackbar.showSnackbar("还没有保存过拼图工程")
            }
        }
    }

    val canvasBadge = when {
        mode == WorkMode.DEVELOP && abOriginal -> "原图对比"
        mode == WorkMode.DEVELOP && isRaw14Bit -> "14-bit RAW"
        mode == WorkMode.COLLAGE -> "${collagePhotos.count { it != null }}/$slotCount 张"
        else -> null
    }

    val canExport = if (mode == WorkMode.COLLAGE) collagePhotos.any { it != null } else selectedPhoto != null

    // 共用画布组件（消除平板/手机双份 175 行复制粘贴）
    @Composable
    fun SharedCanvas(modifier: Modifier) {
        ZoomableCanvas(
            bitmap = previewBmp,
            resetKey = Pair(mode, selectedPhoto?.absolutePath),
            originalBitmap = if (mode != WorkMode.COLLAGE) originalBmp else null,
            badge = canvasBadge,
            busy = isPreviewing || isLoading || isExporting,
            isCollage = mode == WorkMode.COLLAGE,
            onPickPhoto = { if (mode == WorkMode.COLLAGE) onPickCollage() else onPickPhoto() },
            onPickRaw = onPickRaw,
            rects = if (mode == WorkMode.COLLAGE) curLayout?.rects else null,
            slotFilled = List(slotCount) { i -> collagePhotos.getOrNull(i) != null },
            collagePadPct = colPad,
            collageGutterPct = colGutter,
            collageRadiusPct = colRadius,
            selSlot = if (mode == WorkMode.COLLAGE) colSelSlot else null,
            swapFromSlot = if (mode == WorkMode.COLLAGE) colSwapFrom else null,
            onPickSlot = { idx ->
                val from = colSwapFrom
                if (from != null && idx != null && from != idx) {
                    pushUndo()
                    onSwapPhotos(from, idx)
                    colSwapFrom = null
                    colSelSlot = idx
                } else {
                    colSwapFrom = null
                    colSelSlot = idx
                }
            },
            onPickEmptySlot = { idx ->
                colSwapFrom = null
                onPickSlotPhoto(idx)
            },
            onSlotGesture = { idx, dx, dy, zm ->
                if (idx in collageSlots.indices) {
                    collageSlots = collageSlots.mapIndexed { i, s ->
                        if (i == idx) s.copy(
                            panX = (s.panX + dx).coerceIn(-1f, 1f),
                            panY = (s.panY + dy).coerceIn(-1f, 1f),
                            zoom = (s.zoom * zm).coerceIn(1f, 4f)
                        ) else s
                    }
                }
            },
            onSlotAction = { idx, act ->
                when (act) {
                    0 -> { // 旋转 90°
                        pushUndo()
                        collageSlots = collageSlots.mapIndexed { i, s ->
                            if (i == idx) s.copy(rot = (s.rot + 1) % 4) else s
                        }
                    }
                    1 -> { // 互换
                        colSwapFrom = idx
                    }
                    2 -> { // 替换照片
                        onPickSlotPhoto(idx)
                    }
                    3 -> { // 复位构图
                        pushUndo()
                        collageSlots = collageSlots.mapIndexed { i, s ->
                            if (i == idx) CollageSlot() else s
                        }
                    }
                    4 -> { // 清空此格
                        pushUndo()
                        onClearSlotPhoto(idx)
                        collageSlots = collageSlots.mapIndexed { i, s ->
                            if (i == idx) CollageSlot() else s
                        }
                        colSelSlot = null
                    }
                }
            },
            layerMode = mode == WorkMode.COLLAGE && (colSubTab == 2 || colSubTab == 3),
            colTexts = colTexts,
            colStickers = colStickers,
            selLayerId = colSelLayer,
            onLayerPick = { colSelLayer = it },
            onCommitLayerTransform = { id, newX, newY, scaleMul, rotDelta ->
                pushUndo()
                if (colTexts.any { it.id == id }) {
                    colTexts = colTexts.map { t ->
                        if (t.id == id) t.copy(
                            x = newX,
                            y = newY,
                            fontSize = (t.fontSize * scaleMul).coerceIn(0.02f, 0.16f),
                            rotationDeg = ((t.rotationDeg + rotDelta + 180f) % 360f + 360f) % 360f - 180f
                        ) else t
                    }
                } else {
                    colStickers = colStickers.map { s ->
                        if (s.id == id) s.copy(
                            x = newX,
                            y = newY,
                            size = (s.size * scaleMul).coerceIn(0.05f, 0.65f),
                            rotationDeg = ((s.rotationDeg + rotDelta + 180f) % 360f + 360f) % 360f - 180f
                        ) else s
                    }
                }
            },
            onDeleteLayer = { id ->
                pushUndo()
                colTexts = colTexts.filter { it.id != id }
                colStickers = colStickers.filter { it.id != id }
                if (colSelLayer == id) colSelLayer = null
            },
            onDoubleTapText = { id -> quickEditTextId = id },
            onToggleImmersive = { if (previewBmp != null) immersive = !immersive },
            modifier = modifier
        )
    }

    // 共用控制面板组件（二级子标签全部吸顶固定 + 工作台丝滑切换动画）
    @Composable
    fun SharedControlPanel(modifier: Modifier, headerDragModifier: Modifier = Modifier) {
        AnimatedContent(
            targetState = mode,
            transitionSpec = {
                val dir = if (targetState.ordinal >= initialState.ordinal) 1 else -1
                (fadeIn(tween(200)) + slideInHorizontally(tween(220)) { dir * it / 8 })
                    .togetherWith(fadeOut(tween(140)) + slideOutHorizontally(tween(160)) { -dir * it / 10 })
            },
            label = "workModePanel",
            modifier = modifier
        ) { activeMode ->
        when (activeMode) {
            WorkMode.FRAME -> FramePanelContent(
                subTab = frameSubTab,
                onSubTab = { frameSubTab = it; if (drawerLevel == 0) drawerLevel = 1 },
                templates = templates,
                curTplId = curTplId,
                onSelectTpl = { tpl ->
                    pushUndo()
                    curTplId = tpl.id
                    frameBar = tpl.bar
                    frameRatio = tpl.ratio
                    frameRadius = tpl.radius
                    frameColor = tpl.color
                },
                frameBar = frameBar, onBarChange = { frameBar = it },
                frameRatio = frameRatio, onRatioChange = { frameRatio = it },
                frameRadius = frameRadius, onRadiusChange = { frameRadius = it },
                frameColor = frameColor, onColorChange = { pushUndo(); frameColor = it },
                extras = frameExtras, onExtrasChange = { frameExtras = it },
                hasPhoto = selectedPhoto != null,
                onSendToDevelop = { mode = WorkMode.DEVELOP },
                onSendToCollage = {
                    selectedPhoto?.let { onSendPhotoToCollage(it) }
                    mode = WorkMode.COLLAGE
                },
                onPickRestorePhotos = onPickRestorePhotos,
                modifier = Modifier.fillMaxSize(),
                headerDragModifier = headerDragModifier
            )
            WorkMode.DEVELOP -> DevelopPanelContent(
                dark = darkTheme,
                hist = histogram,
                presets = presets,
                recipe = recipe,
                onRecipeChange = { abOriginal = false; recipe = it },
                subTab = devSubTab,
                onSubTab = { devSubTab = it; if (drawerLevel == 0) drawerLevel = 1 },
                abOriginal = abOriginal,
                onToggleAb = { abOriginal = !abOriginal },
                onResetRecipe = { pushUndo(); abOriginal = false; recipe = EditRecipe() },
                onSaveRecipe = { doSaveRecipeSidecar() },
                modifier = Modifier.fillMaxSize(),
                headerDragModifier = headerDragModifier
            )
            WorkMode.COLLAGE -> CollagePanelContent(
                subTab = colSubTab,
                onSubTab = { colSubTab = it; colSwapFrom = null; if (drawerLevel == 0) drawerLevel = 1 },
                collageLayouts = collageLayouts,
                colLayoutId = colLayoutId,
                onSelectLayout = { pushUndo(); colLayoutId = it },
                colAspect = colAspect,
                onAspect = { pushUndo(); colAspect = it },
                colPad = colPad, onColPad = { colPad = it },
                colGutter = colGutter, onColGutter = { colGutter = it },
                colRadius = colRadius, onColRadius = { colRadius = it },
                colColor = colColor, onColColor = { pushUndo(); colColor = it },
                colCount = collagePhotos.count { it != null },
                colTexts = colTexts,
                onColTexts = { colTexts = it },
                colStickers = colStickers,
                onColStickers = { colStickers = it },
                colSel = colSelLayer,
                onColSel = { colSelLayer = it },
                textPresets = textPresets,
                stickerItems = stickerItems,
                onAddSticker = { st ->
                    scope.launch {
                        val path = withContext(Dispatchers.IO) {
                            CollageEngine.stickerPng(st.ch, MediaBridge.stickersDir(context))
                        }
                        if (path != null) {
                            pushUndo()
                            val item = CollageSticker(path = path)
                            colStickers = colStickers + item
                            colSelLayer = item.id
                        }
                    }
                },
                collageSlots = collageSlots,
                onCollageSlots = { collageSlots = it },
                colSelSlot = colSelSlot,
                onColSelSlot = { colSelSlot = it },
                onPickCollage = onPickCollage,
                onClearCollage = { pushUndo(); onClearCollage(); colSelSlot = null },
                onShuffleCollage = { pushUndo(); onShuffleCollage() },
                onSaveProject = { doSaveCollageProject() },
                onOpenProject = { doOpenCollageProject() },
                onSwapSlot = { colSwapFrom = colSelSlot },
                onOpenQuickTextEdit = { quickEditTextId = it },
                modifier = Modifier.fillMaxSize(),
                headerDragModifier = headerDragModifier
            )
        }
        }
    }

    GleamStudioTheme(darkTheme = darkTheme) {
        Scaffold(
            containerColor = MaterialTheme.colorScheme.background,
            snackbarHost = {
                SnackbarHost(snackbar) { data ->
                    Snackbar(
                        containerColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                        contentColor = MaterialTheme.colorScheme.onSurface,
                        action = {
                            Row {
                                data.visuals.actionLabel?.let { act ->
                                    TextButton(onClick = { data.performAction() }) {
                                        Text(act, color = GleamAccent, fontWeight = FontWeight.SemiBold)
                                    }
                                }
                                if (lastExportUri != null && data.visuals.actionLabel == "查看") {
                                    TextButton(onClick = {
                                        lastExportUri?.let { MediaBridge.shareImage(context, it, lastExportMime) }
                                        data.dismiss()
                                    }) {
                                        Text("分享", color = GleamAccent, fontWeight = FontWeight.SemiBold)
                                    }
                                }
                            }
                        }
                    ) {
                        Text(data.visuals.message, fontSize = 12.5.sp)
                    }
                }
            }
        ) { innerPad ->
            BoxWithConstraints(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(bottom = innerPad.calculateBottomPadding())
            ) {
                val isTablet = maxWidth >= 600.dp

                if (isTablet) {
                    // 平板三栏布局：左 NavigationRail（含撤销/重做/设置） + 中画布 + 右 320dp 吸顶参数栏
                    Row(modifier = Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
                        NavigationRail(
                            containerColor = MaterialTheme.colorScheme.surface,
                            modifier = Modifier.fillMaxHeight()
                        ) {
                            Spacer(Modifier.height(8.dp))
                            Text("拾光室", fontSize = 13.sp, fontWeight = FontWeight.Bold, color = GleamAccent)
                            Spacer(Modifier.height(14.dp))
                            WorkMode.entries.forEach { m ->
                                NavigationRailItem(
                                    selected = mode == m,
                                    onClick = { mode = m; immersive = false },
                                    icon = { Icon(m.icon, contentDescription = m.label) },
                                    label = { Text(m.label, fontSize = 11.sp) },
                                    colors = NavigationRailItemDefaults.colors(
                                        selectedIconColor = GleamAccent,
                                        selectedTextColor = GleamAccent,
                                        indicatorColor = GleamAccent.copy(alpha = 0.16f)
                                    )
                                )
                            }
                            Spacer(Modifier.weight(1f))
                            IconButton(onClick = { doUndo() }, enabled = undoStack.isNotEmpty()) {
                                Icon(Icons.AutoMirrored.Filled.Undo, contentDescription = "撤销")
                            }
                            IconButton(onClick = { doRedo() }, enabled = redoStack.isNotEmpty()) {
                                Icon(Icons.AutoMirrored.Filled.Redo, contentDescription = "重做")
                            }
                            IconButton(onClick = { if (mode == WorkMode.COLLAGE) onPickCollage() else onPickPhoto() }) {
                                Icon(Icons.Default.AddPhotoAlternate, contentDescription = "换图")
                            }
                            IconButton(onClick = {
                                scope.launch {
                                    cacheBytes = withContext(Dispatchers.IO) { MediaBridge.cacheSizeBytes(context) }
                                    showSettings = true
                                }
                            }) {
                                Icon(Icons.Default.Settings, contentDescription = "设置")
                            }
                            Spacer(Modifier.height(8.dp))
                        }

                        SharedCanvas(modifier = Modifier.weight(1f).fillMaxHeight())

                        AnimatedVisibility(
                            visible = !immersive,
                            enter = slideInHorizontally(spring(0.85f, Spring.StiffnessMediumLow)) { it } + fadeIn(tween(180)),
                            exit = slideOutHorizontally(tween(180)) { it } + fadeOut(tween(140))
                        ) {
                            Surface(
                                color = MaterialTheme.colorScheme.surface,
                                modifier = Modifier.width(320.dp).fillMaxHeight()
                            ) {
                                Column(modifier = Modifier.fillMaxSize()) {
                                    SharedControlPanel(modifier = Modifier.weight(1f).fillMaxWidth())
                                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                                    Box(modifier = Modifier.fillMaxWidth().padding(12.dp)) {
                                        Button(
                                            onClick = { doExport() },
                                            enabled = canExport && !isExporting && !isLoading,
                                            shape = RoundedCornerShape(12.dp),
                                            modifier = Modifier.fillMaxWidth().height(GleamTouch)
                                        ) {
                                            Text("导出 ${settings.exportFormat.label}", fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold)
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    // 手机端：瘦身顶栏 + 自适应画布 + 1:1 跟手物理弹簧参数抽屉 + 动效底栏
                    Column(modifier = Modifier.fillMaxSize().statusBarsPadding()) {
                        AnimatedVisibility(
                            visible = !immersive,
                            enter = slideInVertically(spring(0.85f, Spring.StiffnessMediumLow)) { -it } + fadeIn(tween(180)),
                            exit = slideOutVertically(tween(180)) { -it } + fadeOut(tween(140))
                        ) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(50.dp)
                                    .background(MaterialTheme.colorScheme.surface)
                                    .padding(horizontal = 10.dp)
                            ) {
                                Text(
                                    "拾光室",
                                    fontSize = 15.5.sp,
                                    fontWeight = FontWeight.Bold,
                                    color = GleamAccent,
                                    modifier = Modifier.padding(start = 4.dp)
                                )
                                Spacer(Modifier.weight(1f))
                                IconButton(
                                    onClick = { doUndo() },
                                    enabled = undoStack.isNotEmpty(),
                                    modifier = Modifier.size(40.dp)
                                ) {
                                    Icon(Icons.AutoMirrored.Filled.Undo, contentDescription = "撤销", modifier = Modifier.size(20.dp))
                                }
                                IconButton(
                                    onClick = { doRedo() },
                                    enabled = redoStack.isNotEmpty(),
                                    modifier = Modifier.size(40.dp)
                                ) {
                                    Icon(Icons.AutoMirrored.Filled.Redo, contentDescription = "重做", modifier = Modifier.size(20.dp))
                                }
                                IconButton(
                                    onClick = { if (mode == WorkMode.COLLAGE) onPickCollage() else onPickPhoto() },
                                    modifier = Modifier.size(40.dp)
                                ) {
                                    Icon(Icons.Default.AddPhotoAlternate, contentDescription = "换图", modifier = Modifier.size(20.dp))
                                }
                                IconButton(
                                    onClick = {
                                        scope.launch {
                                            cacheBytes = withContext(Dispatchers.IO) { MediaBridge.cacheSizeBytes(context) }
                                            showSettings = true
                                        }
                                    },
                                    modifier = Modifier.size(40.dp)
                                ) {
                                    Icon(Icons.Default.Settings, contentDescription = "设置", modifier = Modifier.size(20.dp))
                                }
                                Spacer(Modifier.width(4.dp))
                                Button(
                                    onClick = { doExport() },
                                    enabled = canExport && !isExporting && !isLoading,
                                    shape = RoundedCornerShape(18.dp),
                                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                                    colors = ButtonDefaults.buttonColors(containerColor = GleamAccent),
                                    modifier = Modifier.height(34.dp)
                                ) {
                                    Text("导出", fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold, color = Color.White)
                                }
                            }
                        }

                        val density = LocalDensity.current
                        val haptic = LocalHapticFeedback.current

                        BoxWithConstraints(modifier = Modifier.fillMaxWidth().weight(1f)) {
                            val availH = with(density) { maxHeight.toPx() }.coerceAtLeast(1f)
                            val collapsedH = with(density) { 64.dp.toPx() }.coerceAtMost(availH * 0.35f)
                            val midH = (availH * 0.46f).coerceIn(collapsedH + 80f, availH * 0.60f)
                            val expandedH = (availH * 0.68f).coerceIn(midH + 60f, availH * 0.80f)
                            val overDragMax = with(density) { 28.dp.toPx() }

                            val drawerHeightAnim = remember { Animatable(0f) }
                            var drawerDragging by remember { mutableStateOf(false) }
                            var drawerInited by remember { mutableStateOf(false) }

                            fun anchorFor(level: Int): Float = when (level) {
                                0 -> collapsedH
                                2 -> expandedH
                                else -> midH
                            }

                            LaunchedEffect(drawerLevel, availH) {
                                val target = anchorFor(drawerLevel)
                                if (!drawerInited) {
                                    drawerHeightAnim.snapTo(target)
                                    drawerInited = true
                                } else if (!drawerDragging) {
                                    drawerHeightAnim.animateTo(
                                        targetValue = target,
                                        animationSpec = spring(
                                            dampingRatio = 0.82f,
                                            stiffness = Spring.StiffnessMediumLow
                                        )
                                    )
                                }
                            }

                            val drawerDragMod = Modifier.pointerInput(collapsedH, midH, expandedH) {
                                val velocityTracker = VelocityTracker()
                                var totalDragY = 0f
                                detectVerticalDragGestures(
                                    onDragStart = {
                                        drawerDragging = true
                                        totalDragY = 0f
                                        velocityTracker.resetTracking()
                                    },
                                    onDragCancel = {
                                        drawerDragging = false
                                        val target = anchorFor(drawerLevel)
                                        scope.launch {
                                            drawerHeightAnim.animateTo(
                                                targetValue = target,
                                                animationSpec = spring(0.82f, Spring.StiffnessMediumLow)
                                            )
                                        }
                                    },
                                    onDragEnd = {
                                        drawerDragging = false
                                        val vy = velocityTracker.calculateVelocity().y
                                        val cur = drawerHeightAnim.value
                                        val anchors = listOf(collapsedH, midH, expandedH)
                                        val nextLevel = when {
                                            vy < -720f -> {
                                                // 快速上滑：顺势升档
                                                val base = if (cur > midH + 30f) 2 else if (cur > collapsedH + 30f) 1 else 0
                                                (base + 1).coerceAtMost(2)
                                            }
                                            vy > 720f -> {
                                                // 快速下滑：顺势降档（可直达最底）
                                                val base = if (cur < midH - 30f) 0 else if (cur < expandedH - 30f) 1 else 2
                                                (base - 1).coerceAtLeast(0)
                                            }
                                            else -> {
                                                // 结合松手瞬时速度惯性预测停靠档位
                                                val projected = cur - vy * 0.14f
                                                anchors.indices.minByOrNull { idx -> abs(anchors[idx] - projected) } ?: 1
                                            }
                                        }
                                        if (nextLevel != drawerLevel) {
                                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        }
                                        drawerLevel = nextLevel
                                        scope.launch {
                                            drawerHeightAnim.animateTo(
                                                targetValue = anchors[nextLevel],
                                                animationSpec = spring(
                                                    dampingRatio = 0.82f,
                                                    stiffness = Spring.StiffnessMediumLow
                                                ),
                                                initialVelocity = (-vy).coerceIn(-3800f, 3800f)
                                            )
                                        }
                                    }
                                ) { change, dragAmount ->
                                    change.consume()
                                    totalDragY += dragAmount
                                    velocityTracker.addPosition(change.uptimeMillis, Offset(0f, totalDragY))
                                    val cur = drawerHeightAnim.value
                                    val raw = cur - dragAmount
                                    // 越过上下边界时施加橡皮筋阻尼，手指跟手不卡死
                                    val damped = when {
                                        raw < collapsedH -> collapsedH - ((collapsedH - raw) * 0.22f).coerceAtMost(overDragMax)
                                        raw > expandedH -> expandedH + ((raw - expandedH) * 0.22f).coerceAtMost(overDragMax)
                                        else -> raw
                                    }
                                    scope.launch { drawerHeightAnim.snapTo(damped) }
                                }
                            }

                            val pillWidth by animateDpAsState(
                                targetValue = if (drawerDragging) 48.dp else 36.dp,
                                animationSpec = spring(0.65f, Spring.StiffnessMedium),
                                label = "handlePillWidth"
                            )
                            val pillColor by animateColorAsState(
                                targetValue = if (drawerDragging) GleamAccent else MaterialTheme.colorScheme.outline,
                                animationSpec = tween(150),
                                label = "handlePillColor"
                            )

                            Column(modifier = Modifier.fillMaxSize()) {
                                SharedCanvas(modifier = Modifier.fillMaxWidth().weight(1f))

                                AnimatedVisibility(
                                    visible = !immersive,
                                    enter = expandVertically(spring(0.85f, Spring.StiffnessMediumLow)) + fadeIn(tween(180)),
                                    exit = shrinkVertically(tween(200)) + fadeOut(tween(140))
                                ) {
                                    val curDrawerDp = with(density) {
                                        (if (drawerInited) drawerHeightAnim.value else midH)
                                            .coerceAtLeast(collapsedH - overDragMax)
                                            .toDp()
                                    }
                                    Surface(
                                        color = MaterialTheme.colorScheme.surface,
                                        shape = RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp),
                                        tonalElevation = 2.dp,
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .height(curDrawerDp)
                                    ) {
                                        Column(modifier = Modifier.fillMaxSize()) {
                                            // 跟手拖动手柄（点击循环切换，上下拖动手柄或下方子标签栏均可 1:1 跟手滑动）
                                            Box(
                                                contentAlignment = Alignment.Center,
                                                modifier = Modifier
                                                    .fillMaxWidth()
                                                    .height(24.dp)
                                                    .clickable {
                                                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                        drawerLevel = when (drawerLevel) {
                                                            0 -> 1
                                                            1 -> 2
                                                            else -> 0
                                                        }
                                                    }
                                                    .then(drawerDragMod)
                                            ) {
                                                Box(
                                                    modifier = Modifier
                                                        .width(pillWidth)
                                                        .height(4.dp)
                                                        .clip(RoundedCornerShape(2.dp))
                                                        .background(pillColor)
                                                )
                                            }
                                            SharedControlPanel(
                                                modifier = Modifier.weight(1f).fillMaxWidth(),
                                                headerDragModifier = drawerDragMod
                                            )
                                        }
                                    }
                                }
                            }
                        }

                        // 紧凑 54dp 底部工作台切换栏（含弹性图标缩放与流光胶囊指示）
                        AnimatedVisibility(
                            visible = !immersive,
                            enter = slideInVertically(spring(0.85f, Spring.StiffnessMediumLow)) { it } + fadeIn(tween(180)),
                            exit = slideOutVertically(tween(180)) { it } + fadeOut(tween(140))
                        ) {
                            Column(modifier = Modifier.fillMaxWidth()) {
                                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .background(MaterialTheme.colorScheme.surface)
                                        .navigationBarsPadding()
                                        .height(54.dp),
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    WorkMode.entries.forEach { m ->
                                        val sel = mode == m
                                        val tint by animateColorAsState(
                                            targetValue = if (sel) GleamAccent else MaterialTheme.colorScheme.onSurfaceVariant,
                                            animationSpec = tween(200),
                                            label = "navTint"
                                        )
                                        val iconScale by animateFloatAsState(
                                            targetValue = if (sel) 1.12f else 1f,
                                            animationSpec = spring(dampingRatio = 0.55f, stiffness = Spring.StiffnessMedium),
                                            label = "navScale"
                                        )
                                        val indWidth by animateDpAsState(
                                            targetValue = if (sel) 46.dp else 0.dp,
                                            animationSpec = spring(dampingRatio = 0.72f, stiffness = Spring.StiffnessMedium),
                                            label = "navInd"
                                        )
                                        Column(
                                            horizontalAlignment = Alignment.CenterHorizontally,
                                            verticalArrangement = Arrangement.Center,
                                            modifier = Modifier
                                                .weight(1f)
                                                .fillMaxHeight()
                                                .clickable {
                                                    if (mode != m) {
                                                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                    }
                                                    mode = m
                                                    immersive = false
                                                }
                                        ) {
                                            Box(
                                                contentAlignment = Alignment.Center,
                                                modifier = Modifier
                                                    .width(indWidth.coerceAtLeast(28.dp))
                                                    .height(26.dp)
                                                    .clip(RoundedCornerShape(13.dp))
                                                    .background(
                                                        if (sel) GleamAccent.copy(alpha = 0.14f) else Color.Transparent
                                                    )
                                            ) {
                                                Icon(
                                                    m.icon,
                                                    contentDescription = m.label,
                                                    tint = tint,
                                                    modifier = Modifier
                                                        .size(20.dp)
                                                        .graphicsLayer { scaleX = iconScale; scaleY = iconScale }
                                                )
                                            }
                                            Spacer(Modifier.height(1.dp))
                                            Text(
                                                m.label,
                                                fontSize = 10.5.sp,
                                                fontWeight = if (sel) FontWeight.SemiBold else FontWeight.Normal,
                                                color = tint
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 全局「设置」Sheet
        if (showSettings) {
            SettingsSheet(
                settings = settings,
                cacheBytes = cacheBytes,
                onUpdate = { next ->
                    settings = next
                    GleamPrefs.save(context, next)
                },
                onClearCache = {
                    scope.launch {
                        val keep = buildSet {
                            selectedPhoto?.absolutePath?.let { add(it) }
                            collagePhotos.forEach { it?.absolutePath?.let { p -> add(p) } }
                            runCatching {
                                val pf = File(MediaBridge.projectsDir(context), "latest.gsc.json")
                                if (pf.exists()) {
                                    val arr = JSONObject(pf.readText()).optJSONArray("paths")
                                    if (arr != null) {
                                        for (i in 0 until arr.length()) {
                                            arr.optString(i, "").takeIf { it.isNotBlank() }?.let { add(it) }
                                        }
                                    }
                                }
                            }
                        }
                        val freed = withContext(Dispatchers.IO) { MediaBridge.clearCache(context, keep) }
                        cacheBytes = withContext(Dispatchers.IO) { MediaBridge.cacheSizeBytes(context) }
                        showSettings = false
                        snackbar.showSnackbar("已清理缓存 ${String.format("%.1f MB", freed / (1024.0 * 1024.0))}")
                    }
                },
                onPickRestorePhotos = onPickRestorePhotos,
                hasStoragePermission = hasStoragePermission,
                hasAllFilesPermission = hasAllFilesPermission,
                onRequestAllFilesPermission = onRequestAllFilesPermission,
                onRequestStoragePermission = {
                    if (hasStoragePermission) {
                        MediaBridge.openAppSettings(context)
                    } else {
                        onRequestStoragePermission { granted ->
                            if (!granted) MediaBridge.openAppSettings(context)
                        }
                    }
                },
                onDismiss = { showSettings = false }
            )
        }

        // 未开启「所有文件访问权限」时引导一键直达系统开关（确保可读取 RAW / 可恢复成品并写入下载目录）
        if (!hasAllFilesPermission && !dismissedAllFilesPrompt) {
            AlertDialog(
                onDismissRequest = { dismissedAllFilesPrompt = true },
                title = { Text("需要开启文件读写权限", fontSize = 16.sp, fontWeight = FontWeight.Bold) },
                text = {
                    Text(
                        "为确保能正常读取相机 RAW 原片、相框可恢复成品，并将导出图片保存到系统下载目录（Download/拾光室），请在接下来的页面中打开「允许管理所有文件」开关。",
                        fontSize = 13.sp
                    )
                },
                confirmButton = {
                    TextButton(onClick = {
                        dismissedAllFilesPrompt = true
                        onRequestAllFilesPermission()
                    }) {
                        Text("去开启", color = GleamAccent, fontWeight = FontWeight.SemiBold)
                    }
                },
                dismissButton = {
                    TextButton(onClick = { dismissedAllFilesPrompt = true }) {
                        Text("稍后再说")
                    }
                }
            )
        }

        // 双击画布文字弹出的轻量快编 Sheet
        val editTarget = quickEditTextId?.let { id -> colTexts.firstOrNull { it.id == id } }
        if (editTarget != null) {
            TextQuickEditSheet(
                textLayer = editTarget,
                onChange = { updated ->
                    colTexts = colTexts.map { if (it.id == updated.id) updated else it }
                },
                onDismiss = { quickEditTextId = null }
            )
        }
    }
}
