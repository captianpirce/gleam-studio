package com.gleamstudio.app.storage

import android.Manifest
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.provider.Settings
import androidx.core.content.ContextCompat
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import org.json.JSONObject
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

    private fun isTempCacheRootFile(file: File): Boolean =
        file.isFile && (
            file.name.startsWith("export_") ||
                file.name.startsWith("restore_") ||
                file.name.endsWith(".jpg", ignoreCase = true) ||
                file.name.endsWith(".png", ignoreCase = true) ||
                file.name.endsWith(".webp", ignoreCase = true)
            )

    /** 读取拼图工程 `latest.gsc.json` 引用的照片路径，避免清理缓存时误删工程素材 */
    fun projectReferencedPaths(context: Context): Set<String> {
        val paths = mutableSetOf<String>()
        runCatching {
            val pf = File(projectsDir(context), "latest.gsc.json")
            if (pf.exists()) {
                val arr = JSONObject(pf.readText()).optJSONArray("paths")
                if (arr != null) {
                    for (i in 0 until arr.length()) {
                        arr.optString(i, "").takeIf { it.isNotBlank() }?.let { paths.add(it) }
                    }
                }
            }
        }
        return paths
    }

    /** 将字节数格式化为易读字符串 */
    fun formatBytes(bytes: Long): String = when {
        bytes >= 1024L * 1024L -> String.format("%.1f MB", bytes / (1024.0 * 1024.0))
        bytes >= 1024L -> String.format("%.0f KB", bytes / 1024.0)
        else -> "$bytes B"
    }

    /** 统计临时导入、导出与还原缓存总字节数（不计入 filesDir 持久化贴纸/配方/工程） */
    fun cacheSizeBytes(context: Context): Long {
        fun dirBytes(dir: File): Long {
            if (!dir.exists()) return 0L
            return dir.listFiles()?.sumOf { if (it.isDirectory) dirBytes(it) else it.length() } ?: 0L
        }
        val imports = dirBytes(File(context.cacheDir, "imports"))
        val tempRoot = context.cacheDir.listFiles()
            ?.filter { isTempCacheRootFile(it) }
            ?.sumOf { it.length() } ?: 0L
        return imports + tempRoot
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
            if (isTempCacheRootFile(f) && f.absolutePath !in keepPaths) {
                val len = f.length()
                if (f.delete()) freed += len
            }
        }
        return freed
    }

    /** 当前系统版本对应的相册/存储权限列表 */
    fun requiredMediaPermissions(): Array<String> = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE -> arrayOf(
            Manifest.permission.READ_MEDIA_IMAGES,
            Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED
        )
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU -> arrayOf(
            Manifest.permission.READ_MEDIA_IMAGES
        )
        Build.VERSION.SDK_INT == Build.VERSION_CODES.Q -> arrayOf(
            Manifest.permission.READ_EXTERNAL_STORAGE,
            Manifest.permission.WRITE_EXTERNAL_STORAGE
        )
        else -> arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
    }

    /** 检查是否已获得相册读写权限（兼容 Android 14 部分授权） */
    fun hasMediaPermission(context: Context): Boolean {
        fun granted(p: String) =
            ContextCompat.checkSelfPermission(context, p) == PackageManager.PERMISSION_GRANTED
        return when {
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE ->
                granted(Manifest.permission.READ_MEDIA_IMAGES) ||
                    granted(Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU ->
                granted(Manifest.permission.READ_MEDIA_IMAGES)
            Build.VERSION.SDK_INT == Build.VERSION_CODES.Q ->
                granted(Manifest.permission.WRITE_EXTERNAL_STORAGE) &&
                    granted(Manifest.permission.READ_EXTERNAL_STORAGE)
            else -> granted(Manifest.permission.READ_EXTERNAL_STORAGE)
        }
    }

    /** 检查是否已开启 Android 11+「所有文件访问权限」（MANAGE_EXTERNAL_STORAGE） */
    fun hasAllFilesPermission(): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            Environment.isExternalStorageManager()
        } else {
            true
        }

    /** 跳转到系统「所有文件访问权限」开关页（直达本应用授权项） */
    fun openAllFilesPermissionSettings(context: Context) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val specific = Intent(
                Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                Uri.parse("package:${context.packageName}")
            ).apply { addFlags(Intent.FLAG_ACTIVITY_NEW_TASK) }
            val started = runCatching { context.startActivity(specific); true }.getOrDefault(false)
            if (started) return
            val general = Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            val startedGeneral = runCatching { context.startActivity(general); true }.getOrDefault(false)
            if (startedGeneral) return
        }
        openAppSettings(context)
    }

    /** 跳转到系统应用权限设置页 */
    fun openAppSettings(context: Context) {
        val intent = Intent(
            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
            Uri.fromParts("package", context.packageName, null)
        ).apply { addFlags(Intent.FLAG_ACTIVITY_NEW_TASK) }
        runCatching { context.startActivity(intent) }
    }

    data class SaveGalleryResult(
        val uri: Uri?,
        val folder: String = "Download/拾光室",
        val error: String = ""
    )

    /**
     * 安全写入系统下载目录（优先 Download/拾光室 → Download → Pictures/拾光室 自动兜底）：
     * 1. Android 10+ 优先走 MediaStore.Downloads（VOLUME_EXTERNAL_PRIMARY），原样保留所有字节（含尾部 YKFR1 恢复索引），
     *    在系统「文件管理 → 下载」与相册中均可直接查看；
     * 2. 若个别系统拒绝子目录写入，依次兜底至 Download 根目录与 Pictures/拾光室；
     * 3. 任何异常均清理挂起的 MediaStore 临时记录，并返回真实错误原因。
     */
    fun saveToGalleryDetailed(
        context: Context,
        srcFile: File,
        displayName: String,
        mimeType: String = if (displayName.endsWith(".png", ignoreCase = true)) "image/png" else "image/jpeg"
    ): SaveGalleryResult {
        if (!srcFile.exists() || srcFile.length() <= 0L) {
            return SaveGalleryResult(null, error = "导出临时文件不存在或为空")
        }
        val resolver = context.contentResolver
        val targets: List<Pair<Uri, String>> = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val dlCol = MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            val imgCol = MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            listOf(
                dlCol to "${Environment.DIRECTORY_DOWNLOADS}/拾光室",
                dlCol to Environment.DIRECTORY_DOWNLOADS,
                imgCol to "${Environment.DIRECTORY_PICTURES}/拾光室"
            )
        } else {
            listOf(MediaStore.Images.Media.EXTERNAL_CONTENT_URI to Environment.DIRECTORY_DOWNLOADS)
        }
        var lastError = "写入下载目录被系统拒绝"

        for ((collection, relPath) in targets) {
            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, displayName)
                put(MediaStore.MediaColumns.MIME_TYPE, mimeType)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    put(MediaStore.MediaColumns.RELATIVE_PATH, relPath)
                    put(MediaStore.MediaColumns.IS_PENDING, 1)
                }
            }
            val uri = try {
                resolver.insert(collection, values)
            } catch (t: Throwable) {
                lastError = t.message ?: t.javaClass.simpleName
                null
            } ?: continue

            val ok = try {
                val out = resolver.openOutputStream(uri, "w") ?: error("输出流不可用")
                val copied = out.use { os ->
                    srcFile.inputStream().use { inp -> inp.copyTo(os) }
                }
                if (copied <= 0L) error("写入字节数为 0")
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    val done = ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }
                    resolver.update(uri, done, null, null)
                }
                true
            } catch (t: Throwable) {
                lastError = t.message ?: t.javaClass.simpleName
                runCatching { resolver.delete(uri, null, null) }
                false
            }

            if (ok) {
                runCatching { srcFile.delete() }
                return SaveGalleryResult(uri = uri, folder = relPath)
            }
        }

        // 终极兜底：若已获得「所有文件访问权限」，直接写入公共 Download/拾光室 并通知系统媒体库扫描
        if (hasAllFilesPermission()) {
            val directRes = runCatching {
                val dlRoot = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
                val outDir = File(dlRoot, "拾光室").apply { mkdirs() }
                val targetDir = if (outDir.exists() && outDir.canWrite()) outDir else dlRoot.apply { mkdirs() }
                val dst = File(targetDir, displayName)
                srcFile.inputStream().use { inp -> dst.outputStream().use { os -> inp.copyTo(os) } }
                if (!dst.exists() || dst.length() <= 0L) error("直接写入下载目录失败")
                MediaScannerConnection.scanFile(context, arrayOf(dst.absolutePath), arrayOf(mimeType), null)
                runCatching { srcFile.delete() }
                val rel = if (targetDir == outDir) "Download/拾光室" else "Download"
                SaveGalleryResult(uri = Uri.fromFile(dst), folder = rel)
            }.getOrElse { t ->
                SaveGalleryResult(null, error = t.message ?: lastError)
            }
            if (directRes.uri != null) return directRes
            lastError = directRes.error
        }

        return SaveGalleryResult(null, error = lastError)
    }

    fun saveToGallery(
        context: Context,
        srcFile: File,
        displayName: String,
        mimeType: String = if (displayName.endsWith(".png", ignoreCase = true)) "image/png" else "image/jpeg"
    ): Uri? = saveToGalleryDetailed(context, srcFile, displayName, mimeType).uri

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
