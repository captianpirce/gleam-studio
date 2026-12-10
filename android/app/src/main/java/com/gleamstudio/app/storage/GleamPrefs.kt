package com.gleamstudio.app.storage

import android.content.Context

enum class ThemeMode(val label: String) {
    SYSTEM("跟随系统"),
    DARK("深色暗房"),
    LIGHT("浅色工作台")
}

enum class ExportFormat(val label: String, val ext: String, val mime: String) {
    JPG("JPG", "jpg", "image/jpeg"),
    PNG("PNG", "png", "image/png")
}

enum class ExifMode(val label: String, val wire: String, val desc: String) {
    KEEP("保留完整", "keep", "保留相机、镜头、参数与地理位置"),
    NO_GPS("仅去 GPS", "no_gps", "保留拍摄参数，移除经纬度坐标"),
    STRIP("完全隐私", "strip", "清除全部 EXIF 拍摄信息")
}

enum class PreviewQuality(val label: String, val dragSide: Int, val settleSide: Int) {
    SMOOTH("流畅优先", 720, 1280),
    HIGH("高清优先", 960, 1600)
}

data class AppSettings(
    val themeMode: ThemeMode = ThemeMode.DARK,
    val exportFormat: ExportFormat = ExportFormat.JPG,
    val jpegQuality: Int = 95,
    val exportMaxSide: Int = 0, // 0 = 原尺寸 / 拼图默认 4096
    val exifMode: ExifMode = ExifMode.NO_GPS,
    val previewQuality: PreviewQuality = PreviewQuality.SMOOTH,
    val hapticsEnabled: Boolean = true
)

/**
 * 零新增依赖的本地设置持久化（原生 SharedPreferences，兼容离线 Gradle 构建）。
 */
object GleamPrefs {
    private const val PREF_NAME = "gleam_studio_prefs_v2"

    fun load(context: Context): AppSettings {
        val sp = context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE)
        val theme = runCatching { ThemeMode.valueOf(sp.getString("themeMode", ThemeMode.DARK.name)!!) }
            .getOrDefault(ThemeMode.DARK)
        val fmt = runCatching { ExportFormat.valueOf(sp.getString("exportFormat", ExportFormat.JPG.name)!!) }
            .getOrDefault(ExportFormat.JPG)
        val exif = runCatching { ExifMode.valueOf(sp.getString("exifMode", ExifMode.NO_GPS.name)!!) }
            .getOrDefault(ExifMode.NO_GPS)
        val prev = runCatching { PreviewQuality.valueOf(sp.getString("previewQuality", PreviewQuality.SMOOTH.name)!!) }
            .getOrDefault(PreviewQuality.SMOOTH)
        return AppSettings(
            themeMode = theme,
            exportFormat = fmt,
            jpegQuality = sp.getInt("jpegQuality", 95).coerceIn(60, 100),
            exportMaxSide = sp.getInt("exportMaxSide", 0),
            exifMode = exif,
            previewQuality = prev,
            hapticsEnabled = sp.getBoolean("hapticsEnabled", true)
        )
    }

    fun save(context: Context, s: AppSettings) {
        context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE).edit()
            .putString("themeMode", s.themeMode.name)
            .putString("exportFormat", s.exportFormat.name)
            .putInt("jpegQuality", s.jpegQuality.coerceIn(60, 100))
            .putInt("exportMaxSide", s.exportMaxSide)
            .putString("exifMode", s.exifMode.name)
            .putString("previewQuality", s.previewQuality.name)
            .putBoolean("hapticsEnabled", s.hapticsEnabled)
            .apply()
    }
}
