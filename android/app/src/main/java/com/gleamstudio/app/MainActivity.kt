package com.gleamstudio.app

import android.content.ComponentCallbacks2
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.mutableStateOf
import androidx.lifecycle.lifecycleScope
import com.gleamstudio.app.engine.GleamEngine
import com.gleamstudio.app.storage.GleamPrefs
import com.gleamstudio.app.storage.MediaBridge
import com.gleamstudio.app.ui.GleamApp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

class MainActivity : ComponentActivity() {
    private val selectedPhoto = mutableStateOf<File?>(null)
    /** 拼图各格子的照片列表（支持 null 表示空格，点哪格填哪格） */
    private val collagePhotos = mutableStateOf<List<File?>>(emptyList())
    private var pendingSlotIndex: Int? = null
    /** 待还原的相框成品文件列表（走 OpenMultipleDocuments 读取原始未重编码字节，避免系统相册剥离尾部 YKFR1 索引） */
    private val pendingRestoreFiles = mutableStateOf<List<File>>(emptyList())
    private val hasStoragePermission = mutableStateOf(false)
    private val hasAllFilesPermission = mutableStateOf(false)
    private var pendingPermCallback: ((Boolean) -> Unit)? = null

    private val requestMediaPermissions =
        registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
            val granted = MediaBridge.hasMediaPermission(this)
            hasStoragePermission.value = granted
            pendingPermCallback?.invoke(granted)
            pendingPermCallback = null
        }

    private fun ensureMediaPermission(onResult: (Boolean) -> Unit) {
        if (MediaBridge.hasMediaPermission(this)) {
            hasStoragePermission.value = true
            onResult(true)
        } else {
            pendingPermCallback = onResult
            requestMediaPermissions.launch(MediaBridge.requiredMediaPermissions())
        }
    }

    private val pickRestoreDocs = registerForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) {
            lifecycleScope.launch {
                val fs = withContext(Dispatchers.IO) {
                    uris.mapNotNull { MediaBridge.copyUriToCache(this@MainActivity, it) }
                }
                if (fs.isNotEmpty()) pendingRestoreFiles.value = fs
            }
        }
    }

    private val pickMedia = registerForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) {
            lifecycleScope.launch {
                val f = withContext(Dispatchers.IO) { MediaBridge.copyUriToCache(this@MainActivity, uri) }
                if (f != null) selectedPhoto.value = f
            }
        }
    }

    /** 打开相机 RAW / 文件选择器（绕过系统 Photo Picker 看不到 ARW/CR3/NEF/DNG 的限制） */
    private val pickRawDocument = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            lifecycleScope.launch {
                val f = withContext(Dispatchers.IO) { MediaBridge.copyUriToCache(this@MainActivity, uri) }
                if (f != null) selectedPhoto.value = f
            }
        }
    }

    /** 拼图单格选图 / 替换 */
    private val pickSingleSlot = registerForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        val slot = pendingSlotIndex
        pendingSlotIndex = null
        if (uri != null && slot != null) {
            lifecycleScope.launch {
                val f = withContext(Dispatchers.IO) { MediaBridge.copyUriToCache(this@MainActivity, uri) }
                if (f != null) {
                    val cur = collagePhotos.value.toMutableList()
                    while (cur.size <= slot) cur.add(null)
                    cur[slot] = f
                    collagePhotos.value = cur
                }
            }
        }
    }

    /** 拼图多选照片（自动填补空格，不粗暴清空已有照片；若已满则替换） */
    private val pickMulti = registerForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(9)) { uris ->
        if (uris.isNotEmpty()) {
            lifecycleScope.launch {
                val fs = withContext(Dispatchers.IO) {
                    uris.mapNotNull { MediaBridge.copyUriToCache(this@MainActivity, it) }
                }
                if (fs.isNotEmpty()) {
                    val cur = collagePhotos.value.toMutableList()
                    if (cur.none { it != null }) {
                        collagePhotos.value = fs
                    } else {
                        var idx = 0
                        for (i in cur.indices) {
                            if (cur[i] == null && idx < fs.size) {
                                cur[i] = fs[idx++]
                            }
                        }
                        while (idx < fs.size && cur.size < 9) {
                            cur.add(fs[idx++])
                        }
                        collagePhotos.value = cur
                    }
                }
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        // 解压相机品牌徽章并初始化 Rust 核心引擎
        val logoDir = MediaBridge.ensureAssetsExtracted(this)
        GleamEngine.init(logoDir.absolutePath)

        // 冷启动兜底：若已开启「退出时自动清理缓存」，补清上次被系统强杀或划掉多任务未走 onDestroy 的残留缓存
        if (savedInstanceState == null && GleamPrefs.load(this).clearCacheOnExit) {
            val appCtx = applicationContext
            Thread {
                MediaBridge.clearCache(appCtx, MediaBridge.projectReferencedPaths(appCtx))
            }.start()
        }

        // 首次进入主动检查并请求相册与文件权限，避免读写 RAW 与保存图片时被系统拦截
        hasStoragePermission.value = MediaBridge.hasMediaPermission(this)
        hasAllFilesPermission.value = MediaBridge.hasAllFilesPermission()
        if (!hasStoragePermission.value) {
            requestMediaPermissions.launch(MediaBridge.requiredMediaPermissions())
        }

        setContent {
            GleamApp(
                selectedPhoto = selectedPhoto.value,
                collagePhotos = collagePhotos.value,
                onPickPhoto = {
                    pickMedia.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                },
                onPickRaw = {
                    pickRawDocument.launch(arrayOf("image/*", "application/octet-stream", "*/*"))
                },
                onPickCollage = {
                    pickMulti.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                },
                onPickSlotPhoto = { slotIdx ->
                    pendingSlotIndex = slotIdx
                    pickSingleSlot.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                },
                onClearSlotPhoto = { slotIdx ->
                    val cur = collagePhotos.value.toMutableList()
                    if (slotIdx in cur.indices) {
                        cur[slotIdx] = null
                        collagePhotos.value = cur
                    }
                },
                onClearCollage = { collagePhotos.value = emptyList() },
                onShuffleCollage = {
                    val nonNull = collagePhotos.value.filterNotNull().shuffled()
                    var k = 0
                    collagePhotos.value = collagePhotos.value.map { if (it != null) nonNull[k++] else null }
                },
                onSwapPhotos = { a, b ->
                    val l = collagePhotos.value.toMutableList()
                    val maxIdx = maxOf(a, b)
                    while (l.size <= maxIdx) l.add(null)
                    val t = l[a]
                    l[a] = l[b]
                    l[b] = t
                    collagePhotos.value = l
                },
                onRestoreCollagePhotos = { restored -> collagePhotos.value = restored },
                onSendPhotoToCollage = { f ->
                    val cur = collagePhotos.value.toMutableList()
                    val emptyIdx = cur.indexOfFirst { it == null }
                    if (emptyIdx >= 0) cur[emptyIdx] = f
                    else if (cur.size < 9) cur.add(f)
                    else cur[0] = f
                    collagePhotos.value = cur
                },
                pendingRestoreFiles = pendingRestoreFiles.value,
                onPickRestorePhotos = {
                    pickRestoreDocs.launch(arrayOf("image/*"))
                },
                onConsumeRestoreFiles = {
                    pendingRestoreFiles.value = emptyList()
                },
                hasStoragePermission = hasStoragePermission.value,
                hasAllFilesPermission = hasAllFilesPermission.value,
                onRequestStoragePermission = { cb -> ensureMediaPermission(cb) },
                onRequestAllFilesPermission = { MediaBridge.openAllFilesPermissionSettings(this) }
            )
        }
    }

    override fun onResume() {
        super.onResume()
        hasStoragePermission.value = MediaBridge.hasMediaPermission(this)
        hasAllFilesPermission.value = MediaBridge.hasAllFilesPermission()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW) {
            GleamEngine.releaseDevelopCache()
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        // 仅在真正退出应用时按开关清理缓存，避免系统相册选图（onStop）或旋转屏幕误删当前素材
        if (isFinishing && !isChangingConfigurations && GleamPrefs.load(this).clearCacheOnExit) {
            val appCtx = applicationContext
            Thread {
                MediaBridge.clearCache(appCtx, MediaBridge.projectReferencedPaths(appCtx))
            }.start()
        }
    }
}
