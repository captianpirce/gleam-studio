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
import com.gleamstudio.app.storage.MediaBridge
import com.gleamstudio.app.ui.GleamApp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

class MainActivity : ComponentActivity() {
    private val selectedPhoto = mutableStateOf<File?>(null)
    private val collagePhotos = mutableStateOf<List<File>>(emptyList())

    private val pickMedia = registerForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) {
            lifecycleScope.launch {
                val f = withContext(Dispatchers.IO) { MediaBridge.copyUriToCache(this@MainActivity, uri) }
                if (f != null) selectedPhoto.value = f
            }
        }
    }

    /** 拼图工作台最多一次选 9 张 */
    private val pickMulti = registerForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(9)) { uris ->
        if (uris.isNotEmpty()) {
            lifecycleScope.launch {
                val fs = withContext(Dispatchers.IO) {
                    uris.mapNotNull { MediaBridge.copyUriToCache(this@MainActivity, it) }
                }
                if (fs.isNotEmpty()) collagePhotos.value = fs
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        // 解压相机品牌徽章并初始化 Rust 核心引擎
        val logoDir = MediaBridge.ensureAssetsExtracted(this)
        GleamEngine.init(logoDir.absolutePath)

        setContent {
            GleamApp(
                selectedPhoto = selectedPhoto.value,
                collagePhotos = collagePhotos.value,
                onPickPhoto = {
                    pickMedia.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                },
                onPickCollage = {
                    pickMulti.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                }
            )
        }
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW) {
            GleamEngine.releaseDevelopCache()
        }
    }
}
