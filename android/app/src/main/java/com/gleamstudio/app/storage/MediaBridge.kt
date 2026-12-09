package com.gleamstudio.app.storage

import android.content.ContentValues
import android.content.Context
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

    /** 将系统 Photo Picker 返回的 content:// URI 拷贝进应用缓存，保留原扩展名（支持 JPG/PNG/NEF/DNG） */
    fun copyUriToCache(context: Context, uri: Uri): File? {
        val name = queryFileName(context, uri) ?: "photo_${System.currentTimeMillis()}.jpg"
        val cacheDir = File(context.cacheDir, "imports").apply { mkdirs() }
        val dst = File(cacheDir, name)
        return runCatching {
            context.contentResolver.openInputStream(uri)?.use { inp ->
                dst.outputStream().use { inp.copyTo(it) }
            }
            dst
        }.getOrNull()
    }

    /** 将 Rust 导出的临时文件写入系统相册 DCIM/拾光室（支持 Android 10+ 分区存储） */
    fun saveToGallery(context: Context, srcFile: File, displayName: String): Boolean {
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, displayName)
            put(MediaStore.Images.Media.MIME_TYPE, "image/jpeg")
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_DCIM}/拾光室")
                put(MediaStore.Images.Media.IS_PENDING, 1)
            }
        }
        val resolver = context.contentResolver
        val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values) ?: return false
        return runCatching {
            resolver.openOutputStream(uri)?.use { out ->
                srcFile.inputStream().use { it.copyTo(out) }
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                values.clear()
                values.put(MediaStore.Images.Media.IS_PENDING, 0)
                resolver.update(uri, values, null, null)
            }
            true
        }.getOrDefault(false)
    }

    private fun queryFileName(context: Context, uri: Uri): String? {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) return c.getString(0)
        }
        return null
    }
}
