package com.gleamstudio.app.engine

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import org.json.JSONArray
import org.json.JSONObject
import java.nio.ByteBuffer

data class FrameTemplate(
    val id: String,
    val name: String,
    val mode: String,
    val bar: Float,
    val ratio: Float,
    val radius: Float,
    val color: Triple<Int, Int, Int>
)

data class EditRecipe(
    val exposure: Float = 0f,
    val contrast: Float = 0f,
    val highlights: Float = 0f,
    val shadows: Float = 0f,
    val whites: Float = 0f,
    val blacks: Float = 0f,
    val temp: Float = 0f,
    val tint: Float = 0f,
    val vibrance: Float = 0f,
    val saturation: Float = 0f,
    val shadowTint: Float = 0f,
    val denoiseColor: Float = 0f,
    val denoiseLuma: Float = 0f,
    val clarity: Float = 0f,
    val sharpen: Float = 0f,
    val vignette: Float = 0f,
    val grain: Float = 0f,
    val fade: Float = 0f,
    val bw: Boolean = false
) {
    fun toJson(): String = JSONObject().apply {
        put("exposure", exposure.toDouble())
        put("contrast", contrast.toDouble())
        put("highlights", highlights.toDouble())
        put("shadows", shadows.toDouble())
        put("whites", whites.toDouble())
        put("blacks", blacks.toDouble())
        put("temp", temp.toDouble())
        put("tint", tint.toDouble())
        put("vibrance", vibrance.toDouble())
        put("saturation", saturation.toDouble())
        put("shadow_tint", shadowTint.toDouble())
        put("denoise_color", denoiseColor.toDouble())
        put("denoise_luma", denoiseLuma.toDouble())
        put("clarity", clarity.toDouble())
        put("sharpen", sharpen.toDouble())
        put("vignette", vignette.toDouble())
        put("grain", grain.toDouble())
        put("fade", fade.toDouble())
        put("bw", bw)
    }.toString()

    companion object {
        fun fromJson(o: JSONObject): EditRecipe = EditRecipe(
            exposure = o.optDouble("exposure", 0.0).toFloat(),
            contrast = o.optDouble("contrast", 0.0).toFloat(),
            highlights = o.optDouble("highlights", 0.0).toFloat(),
            shadows = o.optDouble("shadows", 0.0).toFloat(),
            whites = o.optDouble("whites", 0.0).toFloat(),
            blacks = o.optDouble("blacks", 0.0).toFloat(),
            temp = o.optDouble("temp", 0.0).toFloat(),
            tint = o.optDouble("tint", 0.0).toFloat(),
            vibrance = o.optDouble("vibrance", 0.0).toFloat(),
            saturation = o.optDouble("saturation", 0.0).toFloat(),
            shadowTint = o.optDouble("shadow_tint", 0.0).toFloat(),
            denoiseColor = o.optDouble("denoise_color", 0.0).toFloat(),
            denoiseLuma = o.optDouble("denoise_luma", 0.0).toFloat(),
            clarity = o.optDouble("clarity", 0.0).toFloat(),
            sharpen = o.optDouble("sharpen", 0.0).toFloat(),
            vignette = o.optDouble("vignette", 0.0).toFloat(),
            grain = o.optDouble("grain", 0.0).toFloat(),
            fade = o.optDouble("fade", 0.0).toFloat(),
            bw = o.optBoolean("bw", false)
        )
    }
}

data class DevelopPreset(val name: String, val desc: String, val recipe: EditRecipe)

data class Histogram256(
    val r: IntArray = IntArray(256),
    val g: IntArray = IntArray(256),
    val b: IntArray = IntArray(256),
    val l: IntArray = IntArray(256)
)

data class DevelopPreviewResult(
    val bitmap: Bitmap?,
    val histogram: Histogram256,
    val width: Int,
    val height: Int
)

data class OpenDevelopResult(
    val ok: Boolean,
    val error: String,
    val width: Int,
    val height: Int,
    val isRaw14Bit: Boolean,
    val recipe: EditRecipe
)

data class RestoreImageResult(
    val ok: Boolean,
    val mode: String,
    val ext: String,
    val path: String,
    val tpl: String,
    val error: String
)

object GleamEngine {
    init {
        System.loadLibrary("gleam_android")
    }

    @JvmStatic private external fun nativeInit(logoDir: String, fontBold: String, fontReg: String): String
    @JvmStatic private external fun nativeListFrameTemplates(): String
    @JvmStatic private external fun nativeListDevelopPresets(): String
    @JvmStatic private external fun nativeRenderFramePreview(photoPath: String, tplId: String, paramsJson: String, maxSide: Int): ByteArray
    @JvmStatic private external fun nativeExportFrame(photoPath: String, outPath: String, tplId: String, paramsJson: String, quality: Int, maxSide: Int): String
    @JvmStatic private external fun nativeOpenDevelop(photoPath: String, maxSide: Int): String
    @JvmStatic private external fun nativeRenderDevelopPreview(recipeJson: String): ByteArray
    @JvmStatic private external fun nativeExportDevelop(photoPath: String, outPath: String, recipeJson: String, quality: Int, maxSide: Int): String
    @JvmStatic private external fun nativeRestoreImage(inPath: String, outPathBase: String): String
    @JvmStatic private external fun nativeReleaseDevelopCache()

    fun init(logoDir: String, fontBold: String = "", fontReg: String = ""): String =
        nativeInit(logoDir, fontBold, fontReg)

    fun listFrameTemplates(): List<FrameTemplate> {
        val arr = JSONArray(nativeListFrameTemplates())
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            val c = o.optJSONArray("color")
            FrameTemplate(
                id = o.getString("id"),
                name = o.optString("name", o.getString("id")),
                mode = o.optString("mode", "mat"),
                bar = o.optDouble("bar", 10.0).toFloat(),
                ratio = o.optDouble("ratio", 2.0).toFloat(),
                radius = o.optDouble("radius", 0.0).toFloat(),
                color = if (c != null && c.length() >= 3) Triple(c.getInt(0), c.getInt(1), c.getInt(2)) else Triple(255, 255, 255)
            )
        }
    }

    fun listDevelopPresets(): List<DevelopPreset> {
        val arr = JSONArray(nativeListDevelopPresets())
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            DevelopPreset(
                name = o.getString("name"),
                desc = o.optString("desc", ""),
                recipe = EditRecipe.fromJson(o.getJSONObject("recipe"))
            )
        }
    }

    fun renderFramePreview(photoPath: String, tplId: String, paramsJson: String, maxSide: Int = 1280): Bitmap? {
        val bytes = nativeRenderFramePreview(photoPath, tplId, paramsJson, maxSide)
        if (bytes.isEmpty()) return null
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
    }

    fun exportFrame(photoPath: String, outPath: String, tplId: String, paramsJson: String, quality: Int = 95, maxSide: Int = 0): Pair<Boolean, String> {
        val o = JSONObject(nativeExportFrame(photoPath, outPath, tplId, paramsJson, quality, maxSide))
        return o.optBoolean("ok", false) to o.optString("error", "")
    }

    fun openDevelop(photoPath: String, maxSide: Int = 1280): OpenDevelopResult {
        val o = JSONObject(nativeOpenDevelop(photoPath, maxSide))
        return OpenDevelopResult(
            ok = o.optBoolean("ok", false),
            error = o.optString("error", ""),
            width = o.optInt("width", 0),
            height = o.optInt("height", 0),
            isRaw14Bit = o.optBoolean("is_raw_14bit", false),
            recipe = o.optJSONObject("recipe")?.let { EditRecipe.fromJson(it) } ?: EditRecipe()
        )
    }

    fun renderDevelopPreview(recipe: EditRecipe): DevelopPreviewResult {
        val packet = nativeRenderDevelopPreview(recipe.toJson())
        if (packet.size < 4) return DevelopPreviewResult(null, Histogram256(), 0, 0)
        val jsonLen = ByteBuffer.wrap(packet, 0, 4).int
        if (jsonLen <= 0 || 4 + jsonLen > packet.size) {
            return DevelopPreviewResult(null, Histogram256(), 0, 0)
        }
        val meta = JSONObject(String(packet, 4, jsonLen, Charsets.UTF_8))
        fun parseArr(k: String): IntArray {
            val a = meta.optJSONArray(k) ?: return IntArray(256)
            return IntArray(256) { idx -> if (idx < a.length()) a.optInt(idx, 0) else 0 }
        }
        val hist = Histogram256(parseArr("r"), parseArr("g"), parseArr("b"), parseArr("l"))
        val jpgOffset = 4 + jsonLen
        val bmp = BitmapFactory.decodeByteArray(packet, jpgOffset, packet.size - jpgOffset)
        return DevelopPreviewResult(bmp, hist, meta.optInt("width", 0), meta.optInt("height", 0))
    }

    fun exportDevelop(
        photoPath: String,
        outPath: String,
        recipe: EditRecipe,
        quality: Int = 95,
        maxSide: Int = 0,
        exifMode: String = "no_gps"
    ): Pair<Boolean, String> {
        val payload = JSONObject(recipe.toJson()).apply { put("_exif_mode", exifMode) }.toString()
        val o = JSONObject(nativeExportDevelop(photoPath, outPath, payload, quality, maxSide))
        return o.optBoolean("ok", false) to o.optString("error", "")
    }

    fun restoreImage(inPath: String, outPathBase: String): RestoreImageResult {
        val o = JSONObject(nativeRestoreImage(inPath, outPathBase))
        return RestoreImageResult(
            ok = o.optBoolean("ok", false),
            mode = o.optString("mode", ""),
            ext = o.optString("ext", "jpg"),
            path = o.optString("path", ""),
            tpl = o.optString("tpl", ""),
            error = o.optString("error", "")
        )
    }

    fun releaseDevelopCache() = nativeReleaseDevelopCache()
}

// ============================ 拼图工作台 ============================

data class CollageLayout(
    val id: String,
    val name: String,
    val group: String,
    val slots: Int,
    /** 每格归一化矩形 [x, y, w, h]，用于画版式线框 */
    val rects: List<List<Float>> = emptyList()
)

/** 单格构图：pan 为 -1..1 的归一化裁切偏移，zoom 1..4，rot 0..3（90° 步进） */
data class CollageSlot(
    val panX: Float = 0f,
    val panY: Float = 0f,
    val zoom: Float = 1f,
    val rot: Int = 0
) {
    companion object {
        fun fromJson(o: JSONObject): CollageSlot {
            val pan = o.optJSONArray("pan")
            return CollageSlot(
                panX = if (pan != null && pan.length() > 0) pan.getDouble(0).toFloat() else 0f,
                panY = if (pan != null && pan.length() > 1) pan.getDouble(1).toFloat() else 0f,
                zoom = o.optDouble("zoom", 1.0).toFloat(),
                rot = o.optInt("rot", 0)
            )
        }
    }
}

/** 自由文字图层（坐标与字号均为画布归一化比例） */
data class CollageText(
    val id: Long = System.nanoTime(),
    val text: String = "",
    val x: Float = 0.5f,
    val y: Float = 0.42f,
    val fontSize: Float = 0.056f,
    val rotationDeg: Float = 0f,
    val letterSpacing: Float = 0.05f,
    val lineHeight: Float = 1.32f,
    val maxWidth: Float = 0.88f,
    /** ARGB */
    val color: Int = 0xFFFFFFFF.toInt(),
    /** 由 CollageEngine.textPresets() 原样回传的 style 对象 JSON */
    val styleJson: String = "{\"LocationPin\":{\"pin_color\":[236,56,48,255],\"shadow\":true}}",
    val align: String = "center",
    val vertical: Boolean = false
) {
    val argb: List<Int>
        get() = listOf(
            (color shr 16) and 0xFF,
            (color shr 8) and 0xFF,
            color and 0xFF,
            (color ushr 24) and 0xFF
        )

    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id)
        put("text", text)
        put("x", x.toDouble())
        put("y", y.toDouble())
        put("fontSize", fontSize.toDouble())
        put("rotationDeg", rotationDeg.toDouble())
        put("align", align)
        put("vertical", vertical)
        put("letterSpacing", letterSpacing.toDouble())
        put("lineHeight", lineHeight.toDouble())
        put("maxWidth", maxWidth.toDouble())
        put("color", JSONArray(argb))
        runCatching { put("style", JSONObject(styleJson)) }
    }

    companion object {
        fun fromJson(o: JSONObject): CollageText {
            val c = o.optJSONArray("color")
            val argb = if (c != null && c.length() >= 4) {
                ((c.getInt(3) and 0xFF) shl 24) or
                    ((c.getInt(0) and 0xFF) shl 16) or
                    ((c.getInt(1) and 0xFF) shl 8) or
                    (c.getInt(2) and 0xFF)
            } else 0xFFFFFFFF.toInt()
            return CollageText(
                id = o.optLong("id", System.nanoTime()),
                text = o.optString("text", ""),
                x = o.optDouble("x", 0.5).toFloat(),
                y = o.optDouble("y", 0.42).toFloat(),
                fontSize = o.optDouble("fontSize", 0.056).toFloat(),
                rotationDeg = o.optDouble("rotationDeg", 0.0).toFloat(),
                letterSpacing = o.optDouble("letterSpacing", 0.05).toFloat(),
                lineHeight = o.optDouble("lineHeight", 1.32).toFloat(),
                maxWidth = o.optDouble("maxWidth", 0.88).toFloat(),
                color = argb,
                styleJson = o.optJSONObject("style")?.toString() ?: "{}",
                align = o.optString("align", "center"),
                vertical = o.optBoolean("vertical", false)
            )
        }
    }
}

/** 贴纸图层（PNG 绝对路径） */
data class CollageSticker(
    val id: Long = System.nanoTime(),
    val path: String,
    val x: Float = 0.5f,
    val y: Float = 0.5f,
    val size: Float = 0.18f,
    val rotationDeg: Float = 0f
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id)
        put("path", path)
        put("x", x.toDouble())
        put("y", y.toDouble())
        put("size", size.toDouble())
        put("rotationDeg", rotationDeg.toDouble())
    }

    companion object {
        fun fromJson(o: JSONObject): CollageSticker = CollageSticker(
            id = o.optLong("id", System.nanoTime()),
            path = o.optString("path", ""),
            x = o.optDouble("x", 0.5).toFloat(),
            y = o.optDouble("y", 0.5).toFloat(),
            size = o.optDouble("size", 0.18).toFloat(),
            rotationDeg = o.optDouble("rotationDeg", 0.0).toFloat()
        )
    }
}

/** 文字样式预设（name + 可直接回传的 layer JSON） */
data class TextPreset(
    val name: String,
    val layerJson: String,
    val fontSize: Float,
    val color: Int,
    val letterSpacing: Float,
    val lineHeight: Float,
    val maxWidth: Float,
    val styleJson: String
)

/** 内置贴纸条目 */
data class StickerItem(val ch: String, val name: String, val group: String)

data class CollageParams(
    val layoutId: String = "c4-grid",
    val aspect: String = "square1x1",
    val outerPad: Float = 2.4f,
    val gutter: Float = 1.6f,
    val radius: Float = 2.0f,
    val color: Triple<Int, Int, Int> = Triple(255, 255, 255),
    /** 每格的照片绝对路径；null = 空格 */
    val paths: List<String?> = emptyList(),
    val slots: List<CollageSlot> = emptyList(),
    val texts: List<CollageText> = emptyList(),
    val stickers: List<CollageSticker> = emptyList()
) {
    fun toJson(maxSide: Int, outPath: String = "", quality: Int = 95, format: String = "jpg"): String = JSONObject().apply {
        put("layoutId", layoutId)
        put("aspect", aspect)
        put("outerPad", outerPad.toDouble())
        put("gutter", gutter.toDouble())
        put("radius", radius.toDouble())
        put("bg", JSONArray(listOf(color.first, color.second, color.third)))
        put("paths", JSONArray(paths.map { it ?: JSONObject.NULL }))
        put(
            "slots",
            JSONArray(slots.map { s ->
                JSONObject().apply {
                    put("pan", JSONArray(listOf(s.panX.toDouble(), s.panY.toDouble())))
                    put("zoom", s.zoom.toDouble())
                    put("rot", s.rot)
                }
            })
        )
        if (texts.isNotEmpty()) put("texts", JSONArray(texts.map { it.toJson() }))
        if (stickers.isNotEmpty()) put("stickers", JSONArray(stickers.map { it.toJson() }))
        put("maxSide", maxSide)
        put("outPath", outPath)
        put("quality", quality)
        put("format", format)
    }.toString()

    companion object {
        fun fromJson(s: String): CollageParams {
            val o = JSONObject(s)
            val bg = o.optJSONArray("bg")
            val color = if (bg != null && bg.length() >= 3) {
                Triple(bg.getInt(0), bg.getInt(1), bg.getInt(2))
            } else Triple(255, 255, 255)
            val slotsA = o.optJSONArray("slots")
            val slots = if (slotsA == null) emptyList()
            else List(slotsA.length()) { CollageSlot.fromJson(slotsA.getJSONObject(it)) }
            val textsA = o.optJSONArray("texts")
            val texts = if (textsA == null) emptyList()
            else List(textsA.length()) { CollageText.fromJson(textsA.getJSONObject(it)) }
            val stA = o.optJSONArray("stickers")
            val stickers = if (stA == null) emptyList()
            else List(stA.length()) { CollageSticker.fromJson(stA.getJSONObject(it)) }
            return CollageParams(
                layoutId = o.optString("layoutId", "c4-grid"),
                aspect = o.optString("aspect", "square1x1"),
                outerPad = o.optDouble("outerPad", 2.4).toFloat(),
                gutter = o.optDouble("gutter", 1.6).toFloat(),
                radius = o.optDouble("radius", 2.0).toFloat(),
                color = color,
                paths = emptyList(),
                slots = slots,
                texts = texts,
                stickers = stickers
            )
        }
    }
}

object CollageEngine {
    @JvmStatic private external fun nativeListCollageLayouts(): String
    @JvmStatic private external fun nativeRenderCollagePreview(reqJson: String): ByteArray
    @JvmStatic private external fun nativeExportCollage(reqJson: String): String
    @JvmStatic private external fun nativeTextPresets(): String
    @JvmStatic private external fun nativeStickerList(): String
    @JvmStatic private external fun nativeStickerToPng(ch: String, size: Int, outPath: String): Boolean

    fun listLayouts(): List<CollageLayout> {
        val arr = JSONArray(nativeListCollageLayouts())
        return List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            val ra = o.optJSONArray("rects")
            val rects = if (ra == null) emptyList() else List(ra.length()) { k ->
                val r = ra.getJSONArray(k)
                List(r.length()) { j -> r.getDouble(j).toFloat() }
            }
            CollageLayout(
                id = o.getString("id"),
                name = o.optString("name", o.getString("id")),
                group = o.optString("group", ""),
                slots = o.optInt("slots", 1),
                rects = rects
            )
        }
    }

    fun renderPreview(p: CollageParams, maxSide: Int = 1280): Bitmap? {
        val bytes = nativeRenderCollagePreview(p.toJson(maxSide))
        if (bytes.isEmpty()) return null
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
    }

    fun export(p: CollageParams, outPath: String, quality: Int = 95, maxSide: Int = 0, format: String = "jpg"): Pair<Boolean, String> {
        val o = JSONObject(nativeExportCollage(p.toJson(maxSide, outPath, quality, format)))
        return o.optBoolean("ok", false) to o.optString("error", "")
    }

    /** 六种文字样式预设 */
    fun textPresets(): List<TextPreset> = runCatching {
        val arr = JSONArray(nativeTextPresets())
        List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            val layer = o.optJSONObject("layer") ?: JSONObject()
            val col = layer.optJSONArray("color")
            val color = if (col != null && col.length() >= 4) {
                ((col.getInt(3) and 0xFF) shl 24) or ((col.getInt(0) and 0xFF) shl 16) or
                    ((col.getInt(1) and 0xFF) shl 8) or (col.getInt(2) and 0xFF)
            } else 0xFFFFFFFF.toInt()
            TextPreset(
                name = o.optString("name", "预设"),
                layerJson = layer.toString(),
                fontSize = layer.optDouble("font_size", 0.056).toFloat(),
                color = color,
                letterSpacing = layer.optDouble("letter_spacing", 0.05).toFloat(),
                lineHeight = layer.optDouble("line_height", 1.32).toFloat(),
                maxWidth = layer.optDouble("max_width", 0.88).toFloat(),
                styleJson = layer.opt("style")?.toString()
                    ?: "{\"PlainShadow\":{\"shadow_color\":[0,0,0,130],\"offset\":[0.0,4.0]}}"
            )
        }
    }.getOrDefault(emptyList())

    /** 内置贴纸字符表 */
    fun stickerList(): List<StickerItem> = runCatching {
        val arr = JSONArray(nativeStickerList())
        List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            StickerItem(
                ch = o.optString("ch", ""),
                name = o.optString("name", ""),
                group = o.optString("group", "")
            )
        }.filter { it.ch.isNotEmpty() }
    }.getOrDefault(emptyList())

    /** 把内置贴纸渲染成 PNG；已存在则直接复用 */
    fun stickerPng(ch: String, dir: java.io.File, size: Int = 256): String? {
        if (ch.isEmpty()) return null
        val cp = ch.codePointAt(0)
        val f = java.io.File(dir, "stk_${cp}_$size.png")
        if (f.exists() && f.length() > 0) return f.absolutePath
        dir.mkdirs()
        return if (nativeStickerToPng(ch, size, f.absolutePath)) f.absolutePath else null
    }
}
