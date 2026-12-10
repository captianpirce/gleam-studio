package com.gleamstudio.app.storage

import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import java.io.File

object MediaBridge {
    /** 将 APK assets/logo_png 首次解压到应用私有目录，供 Rust 引擎读取相机品牌徽章 */
    fun ensureAssetsExtracted(context: Context): File {
        val dstDir = File(context.filesDir, "logo_png")
        if (!dstDir.exists()) dstDir.mkdirs()
        val list = runCatching { context.assets.list("logo_png") }.getOrNull() ?: emptyArray()
        for (name in list) {
            val out = File(dstDir, name)
            if (!out.exists()) {
                runCatching {
                    context.assets.open("logo_png/$name").use { inp ->
                        out.outputStream().use { inp.copyTo(it) }
                    }
                }
            }
        }
        return dstDir
    }

    /** 持久化贴纸目录（位于 filesDir，绝不会被一键清缓存误删） */
    fun stickersDir(context: Context): File = File(context.filesDir, "stickers").apply { mkdirs() }

    /** 持久化修图配方目录（位于 filesDir，绝不会被一键清缓存误删） */
    fun recipesDir(context: Context): File = File(context.filesDir, "recipes").apply { mkdirs() }

    /** 持久化拼图工程目录（位于 filesDir） */
    fun projectsDir(context: Context): File = File(context.filesDir, "projects").apply { mkdirs() }

    /** 将系统 Photo Picker / Document Picker 返回的 content:// URI 拷贝进应用缓存，防同名覆盖并保留原扩展名 */
    fun copyUriToCache(context: Context, uri: Uri): File? {
        val rawName = queryFileName(context, uri) ?: "photo_${System.currentTimeMillis()}.jpg"
        val safeName = rawName.replace(Regex("[^a-zA-Z0-9._\\-\\u4e00-\\u9fa5]"), "_")
        val hash = (uri.toString().hashCode().toUInt().toString(16)).take(8)
        val cacheDir = File(context.cacheDir, "imports").apply { mkdirs() }
        val dst = File(cacheDir, "${hash}_$safeName")
        if (dst.exists() && dst.length() > 0L) return dst
        return runCatching {
            val inp = context.contentResolver.openInputStream(uri) ?: return null
            inp.use { stream ->
                dst.outputStream().use { stream.copyTo(it) }
            }
            if (dst.exists() && dst.length() > 0L) dst else null
        }.getOrNull()
    }

    /** 读取带 EXIF 方向校正的缩略原图（供相框模式长按看原图对比） */
    fun decodeOrientedThumbnail(file: File, maxSide: Int = 1280): Bitmap? = runCatching {
        val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, opts)
        if (opts.outWidth <= 0 || opts.outHeight <= 0) return null
        val longSide = maxOf(opts.outWidth, opts.outHeight)
        var sample = 1
        while (longSide / (sample * 2) >= maxSide) sample *= 2
        val bmp = BitmapFactory.decodeFile(
            file.absolutePath,
            BitmapFactory.Options().apply { inSampleSize = sample }
        ) ?: return null
        val orient = runCatching {
            ExifInterface(file.absolutePath).getAttributeInt(
                ExifInterface.TAG_ORIENTATION,
                ExifInterface.ORIENTATION_NORMAL
            )
        }.getOrDefault(ExifInterface.ORIENTATION_NORMAL)
        val matrix = Matrix()
        when (orient) {
            ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> matrix.setScale(-1f, 1f)
            ExifInterface.ORIENTATION_ROTATE_180 -> matrix.setRotate(180f)
            ExifInterface.ORIENTATION_FLIP_VERTICAL -> matrix.setScale(1f, -1f)
            ExifInterface.ORIENTATION_TRANSPOSE -> { matrix.setRotate(90f); matrix.postScale(-1f, 1f) }
            ExifInterface.ORIENTATION_ROTATE_90 -> matrix.setRotate(90f)
            ExifInterface.ORIENTATION_TRANSVERSE -> { matrix.setRotate(270f); matrix.postScale(-1f, 1f) }
            ExifInterface.ORIENTATION_ROTATE_270 -> matrix.setRotate(270f)
            else -> return bmp
        }
        val rotated = Bitmap.createBitmap(bmp, 0, 0, bmp.width, bmp.height, matrix, true)
        if (rotated !== bmp) bmp.recycle()
        rotated
    }.getOrNull()

    /** 统计临时导入与导出缓存总字节数（不计入 filesDir 持久化贴纸/配方/工程） */
    fun cacheSizeBytes(context: Context): Long {
        fun dirBytes(dir: File): Long {
            if (!dir.exists()) return 0L
            return dir.listFiles()?.sumOf { if (it.isDirectory) dirBytes(it) else it.length() } ?: 0L
        }
        val imports = dirBytes(File(context.cacheDir, "imports"))
        val tempExports = context.cacheDir.listFiles()
            ?.filter { it.isFile && (it.name.startsWith("export_") || it.name.endsWith(".jpg") || it.name.endsWith(".png")) }
            ?.sumOf { it.length() } ?: 0L
        return imports + tempExports
    }

    /** 一键清理临时缓存（绝不删除 filesDir 贴纸/配方/工程，且保留当前正在编辑与工程引用的照片） */
    fun clearCache(context: Context, keepPaths: Set<String> = emptySet()): Long {
        var freed = 0L
        fun cleanDir(dir: File) {
            dir.listFiles()?.forEach { f ->
                if (f.isDirectory) {
                    cleanDir(f)
                } else if (f.absolutePath !in keepPaths) {
                    val len = f.length()
                    if (f.delete()) freed += len
                }
            }
        }
        cleanDir(File(context.cacheDir, "imports"))
        context.cacheDir.listFiles()?.forEach { f ->
            if (f.isFile && f.name.startsWith("export_") && f.absolutePath !in keepPaths) {
                val len = f.length()
                if (f.delete()) freed += len
            }
        }
        return freed
    }

    /**
     * 安全写入系统相册 DCIM/拾光室：
     * 1. 校验源文件非空；
     * 2. openOutputStream 返回 null 或写入字节为 0 均视为失败；
     * 3. 任何异常均删除挂起的 MediaStore 临时记录，且保留 srcFile 不丢数据；
     * 4. 仅在相册提交确认成功后删除临时导出文件并返回 Uri。
     */
    fun saveToGallery(
        context: Context,
        srcFile: File,
        displayName: String,
        mimeType: String = if (displayName.endsWith(".png", ignoreCase = true)) "image/png" else "image/jpeg"
    ): Uri? {
        if (!srcFile.exists() || srcFile.length() <= 0L) return null
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, displayName)
            put(MediaStore.Images.Media.MIME_TYPE, mimeType)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_DCIM}/拾光室")
                put(MediaStore.Images.Media.IS_PENDING, 1)
            }
        }
        val resolver = context.contentResolver
        val uri = runCatching {
            resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
        }.getOrNull() ?: return null

        val committed = runCatching {
            val out = resolver.openOutputStream(uri) ?: error("相册输出流不可用")
            val copied = out.use { os ->
                srcFile.inputStream().use { inp -> inp.copyTo(os) }
            }
            if (copied <= 0L) error("写入字节数为 0")
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                val done = ContentValues().apply { put(MediaStore.Images.Media.IS_PENDING, 0) }
                resolver.update(uri, done, null, null)
            }
            true
        }.getOrElse {
            runCatching { resolver.delete(uri, null, null) }
            false
        }

        if (committed) {
            runCatching { srcFile.delete() }
            return uri
        }
        return null
    }

    /** 在系统相册中查看刚导出的图片 */
    fun openInGallery(context: Context, uri: Uri, mimeType: String = "image/*") {
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, mimeType)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        runCatching { context.startActivity(intent) }
    }

    /** 调用系统分享面板分享刚导出的图片 */
    fun shareImage(context: Context, uri: Uri, mimeType: String = "image/*") {
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = mimeType
            putExtra(Intent.EXTRA_STREAM, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        val chooser = Intent.createChooser(intent, "分享照片").apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        runCatching { context.startActivity(chooser) }
    }

    private fun queryFileName(context: Context, uri: Uri): String? {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) return c.getString(0)
        }
        return null
    }
}
