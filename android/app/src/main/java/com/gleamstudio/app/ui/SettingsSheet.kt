package com.gleamstudio.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gleamstudio.app.storage.AppSettings
import com.gleamstudio.app.storage.ExifMode
import com.gleamstudio.app.storage.ExportFormat
import com.gleamstudio.app.storage.MediaBridge
import com.gleamstudio.app.storage.PreviewQuality
import com.gleamstudio.app.storage.RestoreMode
import com.gleamstudio.app.storage.ThemeMode

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsSheet(
    settings: AppSettings,
    cacheBytes: Long,
    onUpdate: (AppSettings) -> Unit,
    onClearCache: () -> Unit,
    onPickRestorePhotos: () -> Unit,
    hasStoragePermission: Boolean = true,
    hasAllFilesPermission: Boolean = true,
    onRequestStoragePermission: () -> Unit = {},
    onRequestAllFilesPermission: () -> Unit = {},
    onDismiss: () -> Unit
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = MaterialTheme.colorScheme.surface,
        contentColor = MaterialTheme.colorScheme.onSurface
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 18.dp)
                .navigationBarsPadding()
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth()
            ) {
                Text(
                    "设置",
                    fontSize = 17.sp,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.weight(1f)
                )
                Text(
                    appVersionLabel(),
                    fontSize = 11.sp,
                    color = GleamAccent,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .background(GleamAccent.copy(alpha = 0.14f))
                        .padding(horizontal = 8.dp, vertical = 3.dp)
                )
            }

            // 1. 外观主题
            SettingSection("外观主题") {
                SegmentedChoices(
                    items = ThemeMode.entries,
                    selected = settings.themeMode,
                    labelOf = { it.label },
                    onSelect = { onUpdate(settings.copy(themeMode = it)) }
                )
            }

            // 2. 导出格式与画质
            SettingSection("导出格式与画质") {
                SegmentedChoices(
                    items = ExportFormat.entries,
                    selected = settings.exportFormat,
                    labelOf = { it.label },
                    onSelect = { onUpdate(settings.copy(exportFormat = it)) }
                )
                if (settings.exportFormat == ExportFormat.JPG) {
                    Spacer(Modifier.height(6.dp))
                    ParamSlider(
                        label = "JPG 画质",
                        value = settings.jpegQuality.toFloat(),
                        range = 60f..100f,
                        fmt = "%.0f%%",
                        defaultValue = 95f
                    ) { v -> onUpdate(settings.copy(jpegQuality = v.toInt().coerceIn(60, 100))) }
                }
            }

            // 3. 导出最长边
            SettingSection("导出最长边") {
                val sides = listOf(0 to "原尺寸", 4096 to "4096", 2560 to "2560", 1920 to "1920")
                SegmentedChoices(
                    items = sides,
                    selected = sides.firstOrNull { it.first == settings.exportMaxSide } ?: sides[0],
                    labelOf = { it.second },
                    onSelect = { onUpdate(settings.copy(exportMaxSide = it.first)) }
                )
            }

            // 4. EXIF 隐私策略
            SettingSection("EXIF 隐私保护") {
                SegmentedChoices(
                    items = ExifMode.entries,
                    selected = settings.exifMode,
                    labelOf = { it.label },
                    onSelect = { onUpdate(settings.copy(exifMode = it)) }
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    settings.exifMode.desc,
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }

            // 4b. 相框可恢复导出与原图还原
            SettingSection("相框可恢复导出") {
                SegmentedChoices(
                    items = RestoreMode.entries,
                    selected = settings.restoreMode,
                    labelOf = { it.label },
                    onSelect = { onUpdate(settings.copy(restoreMode = it)) }
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    if (settings.exifMode == ExifMode.STRIP && settings.restoreMode == RestoreMode.FULL)
                        "当前已开启「完全隐私」模式，导出时将自动跳过内嵌原图以防原文件携带 GPS"
                    else settings.restoreMode.desc,
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
                Spacer(Modifier.height(8.dp))
                OutlinedButton(
                    onClick = {
                        onDismiss()
                        onPickRestorePhotos()
                    },
                    shape = RoundedCornerShape(10.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("从相框成品还原原图（支持批量 / 桌面端成品）", fontSize = 12.sp)
                }
            }

            // 5. 预览性能与触感反馈
            SettingSection("预览与触感") {
                SegmentedChoices(
                    items = PreviewQuality.entries,
                    selected = settings.previewQuality,
                    labelOf = { it.label },
                    onSelect = { onUpdate(settings.copy(previewQuality = it)) }
                )
                Spacer(Modifier.height(8.dp))
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("触感震动反馈", fontSize = 13.sp)
                        Text(
                            "滑条过零点与文字居中磁吸时轻震提示",
                            fontSize = 11.sp,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    Switch(
                        checked = settings.hapticsEnabled,
                        onCheckedChange = { onUpdate(settings.copy(hapticsEnabled = it)) },
                        colors = SwitchDefaults.colors(
                            checkedThumbColor = Color.White,
                            checkedTrackColor = GleamAccent
                        )
                    )
                }
            }

            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)

            // 5b. 相册与所有文件读写权限状态
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("相册媒体权限", fontSize = 13.sp, fontWeight = FontWeight.Medium)
                    Text(
                        if (hasStoragePermission) "已授权读取相册图片"
                        else "未授权，可能无法读取相册照片",
                        fontSize = 11.sp,
                        color = if (hasStoragePermission) MaterialTheme.colorScheme.onSurfaceVariant else GleamAccent
                    )
                }
                OutlinedButton(
                    onClick = onRequestStoragePermission,
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text(if (hasStoragePermission) "权限设置" else "立即授权", fontSize = 12.sp)
                }
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("所有文件访问权限", fontSize = 13.sp, fontWeight = FontWeight.Medium)
                    Text(
                        if (hasAllFilesPermission) "已开启，支持自由读取 RAW/成品与写入下载目录"
                        else "未开启，建议开启「允许管理所有文件」以完整读写文件",
                        fontSize = 11.sp,
                        color = if (hasAllFilesPermission) MaterialTheme.colorScheme.onSurfaceVariant else GleamAccent
                    )
                }
                OutlinedButton(
                    onClick = onRequestAllFilesPermission,
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text(if (hasAllFilesPermission) "已开启" else "去开启", fontSize = 12.sp)
                }
            }

            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)

            // 6. 存储与缓存
            SettingSection("存储与缓存") {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("临时图片缓存", fontSize = 13.sp, fontWeight = FontWeight.Medium)
                        Text(
                            if (cacheBytes > 0L) "当前占用 ${MediaBridge.formatBytes(cacheBytes)}（保留正在编辑与工程引用的照片）"
                            else "当前无临时缓存占用",
                            fontSize = 11.sp,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    OutlinedButton(
                        onClick = onClearCache,
                        enabled = cacheBytes > 0L,
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Text("清理缓存", fontSize = 12.sp)
                    }
                }
                Spacer(Modifier.height(10.dp))
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("退出时自动清理缓存", fontSize = 13.sp, fontWeight = FontWeight.Medium)
                        Text(
                            "关闭应用时自动清理临时导入、导出与还原缓存（保留拼图工程引用）",
                            fontSize = 11.sp,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    Switch(
                        checked = settings.clearCacheOnExit,
                        onCheckedChange = { onUpdate(settings.copy(clearCacheOnExit = it)) },
                        colors = SwitchDefaults.colors(
                            checkedThumbColor = Color.White,
                            checkedTrackColor = GleamAccent
                        )
                    )
                }
            }

            // 7. 关于
            Text(
                "拾光室 · Gleam Studio ${appVersionLabel()} · 纯本地 Rust 影像内核（零云端上传）",
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.8f)
            )
        }
    }
}

@Composable
private fun SettingSection(title: String, content: @Composable () -> Unit) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Text(
            title,
            fontSize = 12.sp,
            fontWeight = FontWeight.SemiBold,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
        Spacer(Modifier.height(6.dp))
        content()
    }
}

@Composable
private fun <T> SegmentedChoices(
    items: List<T>,
    selected: T,
    labelOf: (T) -> String,
    onSelect: (T) -> Unit
) {
    Row(
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        items.forEach { item ->
            val on = item == selected
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier
                    .weight(1f)
                    .height(38.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(
                        if (on) GleamAccent.copy(alpha = 0.16f)
                        else MaterialTheme.colorScheme.surfaceVariant
                    )
                    .border(
                        width = if (on) 1.2.dp else 1.dp,
                        color = if (on) GleamAccent else MaterialTheme.colorScheme.outlineVariant,
                        shape = RoundedCornerShape(10.dp)
                    )
                    .clickable { onSelect(item) }
            ) {
                Text(
                    labelOf(item),
                    fontSize = 12.sp,
                    fontWeight = if (on) FontWeight.SemiBold else FontWeight.Normal,
                    color = if (on) GleamAccent else MaterialTheme.colorScheme.onSurface
                )
            }
        }
    }
}

/** 版本标识直接取 build.gradle.kts 的 versionName，改版本号时界面自动跟随，不再两处维护。 */
@Composable
private fun appVersionLabel(): String {
    val ctx = LocalContext.current
    return remember(ctx) {
        runCatching {
            ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName.orEmpty()
        }.getOrDefault("")
    }
}
