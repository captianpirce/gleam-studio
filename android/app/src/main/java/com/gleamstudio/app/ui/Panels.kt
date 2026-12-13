package com.gleamstudio.app.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Compare
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import kotlinx.coroutines.delay
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gleamstudio.app.engine.CollageLayout
import com.gleamstudio.app.engine.CollageSlot
import com.gleamstudio.app.engine.CollageSticker
import com.gleamstudio.app.engine.CollageText
import com.gleamstudio.app.engine.DevelopPreset
import com.gleamstudio.app.engine.EditRecipe
import com.gleamstudio.app.engine.FrameTemplate
import com.gleamstudio.app.engine.Histogram256
import com.gleamstudio.app.engine.StickerItem
import com.gleamstudio.app.engine.TextPreset

/** 相框显示开关与文字覆写参数 */
data class FrameExtras(
    val showModel: Boolean = true,
    val showParams: Boolean = true,
    val showLens: Boolean = true,
    val showAuthor: Boolean = true,
    val showDate: Boolean = true,
    val showGps: Boolean = true,
    val showLogo: Boolean = true,
    val ovModel: String = "",
    val ovParams: String = "",
    val ovArtist: String = "",
    val ovGps: String = ""
)

/**
 * 二级吸顶子标签栏：固定在参数抽屉顶部，绝不随内容滚走，视觉上与三级选项胶囊明确分层。
 */
@Composable
fun PinnedSubTabBar(
    tabs: List<String>,
    selected: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
    headerDragModifier: Modifier = Modifier
) {
    Column(modifier = modifier.fillMaxWidth().then(headerDragModifier)) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            tabs.forEachIndexed { idx, label ->
                val active = idx == selected
                val textColor by animateColorAsState(
                    targetValue = if (active) GleamAccent else MaterialTheme.colorScheme.onSurfaceVariant,
                    animationSpec = tween(180),
                    label = "subTabColor"
                )
                val barWidth by animateDpAsState(
                    targetValue = if (active) 26.dp else 0.dp,
                    animationSpec = spring(dampingRatio = 0.72f, stiffness = Spring.StiffnessMedium),
                    label = "subTabBar"
                )
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 38.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .clickable { onSelect(idx) }
                        .padding(vertical = 6.dp)
                ) {
                    Text(
                        label,
                        fontSize = 12.5.sp,
                        fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                        color = textColor
                    )
                    Spacer(Modifier.height(4.dp))
                    Box(
                        modifier = Modifier
                            .width(barWidth)
                            .height(2.5.dp)
                            .clip(RoundedCornerShape(1.5.dp))
                            .background(GleamAccent)
                    )
                }
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
    }
}

@Composable
private fun gleamChipColors() = FilterChipDefaults.filterChipColors(
    selectedContainerColor = GleamAccent.copy(alpha = 0.16f),
    selectedLabelColor = GleamAccent,
    containerColor = MaterialTheme.colorScheme.surfaceVariant,
    labelColor = MaterialTheme.colorScheme.onSurface
)

@Composable
private fun gleamChipBorder(selected: Boolean) = FilterChipDefaults.filterChipBorder(
    enabled = true,
    selected = selected,
    borderColor = MaterialTheme.colorScheme.outlineVariant,
    selectedBorderColor = GleamAccent,
    borderWidth = 1.dp,
    selectedBorderWidth = 1.2.dp
)

@Composable
fun FramePanelContent(
    subTab: Int,
    onSubTab: (Int) -> Unit,
    templates: List<FrameTemplate>,
    curTplId: String,
    onSelectTpl: (FrameTemplate) -> Unit,
    frameBar: Float, onBarChange: (Float) -> Unit,
    frameRatio: Float, onRatioChange: (Float) -> Unit,
    frameRadius: Float, onRadiusChange: (Float) -> Unit,
    frameColor: Triple<Int, Int, Int>, onColorChange: (Triple<Int, Int, Int>) -> Unit,
    extras: FrameExtras, onExtrasChange: (FrameExtras) -> Unit,
    hasPhoto: Boolean,
    onSendToDevelop: () -> Unit,
    onSendToCollage: () -> Unit,
    onPickRestorePhotos: () -> Unit,
    modifier: Modifier = Modifier,
    headerDragModifier: Modifier = Modifier
) {
    Column(modifier = modifier) {
        PinnedSubTabBar(
            tabs = listOf("模板与排版", "显示与文字"),
            selected = subTab,
            onSelect = onSubTab,
            headerDragModifier = headerDragModifier
        )
        AnimatedContent(
            targetState = subTab,
            transitionSpec = {
                val dir = if (targetState >= initialState) 1 else -1
                (fadeIn(tween(180)) + slideInHorizontally(tween(200)) { dir * it / 8 })
                    .togetherWith(fadeOut(tween(120)) + slideOutHorizontally(tween(150)) { -dir * it / 10 })
            },
            label = "frameSubTab",
            modifier = Modifier.weight(1f)
        ) { tab ->
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 14.dp, vertical = 10.dp)
        ) {
            if (tab == 0) {
                Text("版式模板", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(templates) { tpl ->
                        val sel = tpl.id == curTplId
                        val shortName = tpl.name.substringBefore("：").substringBefore(":").take(6)
                        val bgCol = Color(tpl.color.first, tpl.color.second, tpl.color.third)
                        val isDarkFrame = (tpl.color.first * 299 + tpl.color.second * 587 + tpl.color.third * 114) / 1000 < 128
                        val isOverlay = tpl.mode.contains("overlay", ignoreCase = true) ||
                            tpl.mode.contains("grad", ignoreCase = true) ||
                            tpl.name.contains("渐变") || tpl.name.contains("水印")
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            modifier = Modifier
                                .width(76.dp)
                                .height(84.dp)
                                .clip(RoundedCornerShape(GleamRadius))
                                .background(
                                    if (sel) GleamAccent.copy(alpha = 0.14f)
                                    else MaterialTheme.colorScheme.surfaceVariant
                                )
                                .border(
                                    width = if (sel) 1.5.dp else 1.dp,
                                    color = if (sel) GleamAccent else MaterialTheme.colorScheme.outlineVariant,
                                    shape = RoundedCornerShape(GleamRadius)
                                )
                                .clickable { onSelectTpl(tpl) }
                                .padding(6.dp)
                        ) {
                            Canvas(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .weight(1f)
                                    .clip(RoundedCornerShape(5.dp))
                                    .background(if (isOverlay) Color(0xFF2B2E36) else bgCol)
                                    .border(0.6.dp, Color(0x33888888), RoundedCornerShape(5.dp))
                            ) {
                                val padX = if (isOverlay) 0f else (tpl.ratio.coerceIn(0f, 12f) / 100f) * size.width * 1.4f
                                val padTop = padX
                                val barH = if (isOverlay) 0f else (tpl.bar.coerceIn(4f, 35f) / 100f) * size.height * 1.15f
                                val photoW = (size.width - padX * 2f).coerceAtLeast(4f)
                                val photoH = (size.height - padTop - barH - padX * 0.5f).coerceAtLeast(4f)
                                drawRoundRect(
                                    color = Color(0xFF5A6B7C),
                                    topLeft = Offset(padX, padTop),
                                    size = Size(photoW, photoH),
                                    cornerRadius = androidx.compose.ui.geometry.CornerRadius(
                                        (tpl.radius / 12f) * 6f, (tpl.radius / 12f) * 6f
                                    )
                                )
                                drawRect(
                                    color = Color(0xFF8C7A4B),
                                    topLeft = Offset(padX, padTop + photoH * 0.52f),
                                    size = Size(photoW, photoH * 0.48f)
                                )
                                val lineCol = if (isOverlay || isDarkFrame) Color(0xCCFFFFFF) else Color(0x99222226)
                                val ly = if (isOverlay) size.height - 6.dp.toPx() else size.height - (barH * 0.5f).coerceAtLeast(5.dp.toPx())
                                drawLine(lineCol, Offset(size.width * 0.28f, ly), Offset(size.width * 0.72f, ly), strokeWidth = 1.6.dp.toPx())
                            }
                            Spacer(Modifier.height(4.dp))
                            Text(
                                shortName,
                                fontSize = 10.sp,
                                fontWeight = if (sel) FontWeight.SemiBold else FontWeight.Normal,
                                color = if (sel) GleamAccent else MaterialTheme.colorScheme.onSurface,
                                maxLines = 1
                            )
                        }
                    }
                }
                Spacer(Modifier.height(8.dp))
                ParamSlider("底栏", frameBar, 0f..40f, "%.1f%%", defaultValue = 10f, onValueChange = onBarChange)
                ParamSlider("留白", frameRatio, 0f..12f, "%.1f%%", defaultValue = 2f, onValueChange = onRatioChange)
                ParamSlider("圆角", frameRadius, 0f..12f, "%.1f%%", defaultValue = 0f, onValueChange = onRadiusChange)
                Spacer(Modifier.height(8.dp))
                Text("底色", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                ColorSwatchesRow(
                    colors = listOf(
                        "纯白" to Triple(255, 255, 255),
                        "暖米" to Triple(244, 238, 225),
                        "浅灰" to Triple(210, 214, 220),
                        "深灰" to Triple(64, 68, 76),
                        "炭黑" to Triple(20, 20, 22),
                        "胶片棕" to Triple(46, 36, 28)
                    ),
                    selected = frameColor,
                    onSelect = onColorChange
                )
                if (hasPhoto) {
                    Spacer(Modifier.height(10.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(
                            onClick = onSendToDevelop,
                            shape = RoundedCornerShape(10.dp),
                            modifier = Modifier.weight(1f).height(40.dp)
                        ) { Text("发往修图", fontSize = 12.sp) }
                        OutlinedButton(
                            onClick = onSendToCollage,
                            shape = RoundedCornerShape(10.dp),
                            modifier = Modifier.weight(1f).height(40.dp)
                        ) { Text("发往拼图", fontSize = 12.sp) }
                    }
                }
                Spacer(Modifier.height(8.dp))
                OutlinedButton(
                    onClick = onPickRestorePhotos,
                    shape = RoundedCornerShape(10.dp),
                    modifier = Modifier.fillMaxWidth().height(38.dp)
                ) { Text("从相框成品还原原图", fontSize = 12.sp) }
            } else {
                Text("水印信息开关", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                val toggles = listOf(
                    Triple("徽标", extras.showLogo) { onExtrasChange(extras.copy(showLogo = !extras.showLogo)) },
                    Triple("机型", extras.showModel) { onExtrasChange(extras.copy(showModel = !extras.showModel)) },
                    Triple("参数", extras.showParams) { onExtrasChange(extras.copy(showParams = !extras.showParams)) },
                    Triple("镜头", extras.showLens) { onExtrasChange(extras.copy(showLens = !extras.showLens)) },
                    Triple("作者", extras.showAuthor) { onExtrasChange(extras.copy(showAuthor = !extras.showAuthor)) },
                    Triple("日期", extras.showDate) { onExtrasChange(extras.copy(showDate = !extras.showDate)) },
                    Triple("地点", extras.showGps) { onExtrasChange(extras.copy(showGps = !extras.showGps)) }
                )
                toggles.chunked(4).forEach { row ->
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                        row.forEach { (label, on, toggle) ->
                            FilterChip(
                                selected = on,
                                onClick = toggle,
                                label = { Text(label, fontSize = 11.sp) },
                                colors = gleamChipColors(),
                                border = gleamChipBorder(on),
                                modifier = Modifier.weight(1f)
                            )
                        }
                        repeat(4 - row.size) { Spacer(Modifier.weight(1f)) }
                    }
                }
                Spacer(Modifier.height(10.dp))
                Text("自定义文字覆写（留空则自动读 EXIF）", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                CompactTextField("机型覆写", extras.ovModel) { onExtrasChange(extras.copy(ovModel = it)) }
                Spacer(Modifier.height(6.dp))
                CompactTextField("拍摄参数", extras.ovParams) { onExtrasChange(extras.copy(ovParams = it)) }
                Spacer(Modifier.height(6.dp))
                CompactTextField("作者署名", extras.ovArtist) { onExtrasChange(extras.copy(ovArtist = it)) }
                Spacer(Modifier.height(6.dp))
                CompactTextField("拍摄地点", extras.ovGps) { onExtrasChange(extras.copy(ovGps = it)) }
            }
            Spacer(Modifier.height(16.dp))
        }
        }
    }
}

@Composable
fun DevelopPanelContent(
    dark: Boolean,
    hist: Histogram256,
    presets: List<DevelopPreset>,
    recipe: EditRecipe,
    onRecipeChange: (EditRecipe) -> Unit,
    subTab: Int,
    onSubTab: (Int) -> Unit,
    abOriginal: Boolean,
    onToggleAb: () -> Unit,
    onResetRecipe: () -> Unit,
    onSaveRecipe: () -> Unit,
    modifier: Modifier = Modifier,
    headerDragModifier: Modifier = Modifier
) {
    Column(modifier = modifier) {
        PinnedSubTabBar(
            tabs = listOf("调色与预设", "降噪与质感"),
            selected = subTab,
            onSelect = onSubTab,
            headerDragModifier = headerDragModifier
        )
        Column(
            modifier = Modifier
                .weight(1f)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 14.dp, vertical = 8.dp)
        ) {
            HistogramView(hist = hist, dark = dark)
            Spacer(Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                FilterChip(
                    selected = abOriginal,
                    onClick = onToggleAb,
                    leadingIcon = { Icon(Icons.Default.Compare, contentDescription = null, modifier = Modifier.size(15.dp)) },
                    label = { Text(if (abOriginal) "查看调色" else "对比原图", fontSize = 11.sp) },
                    colors = gleamChipColors(),
                    border = gleamChipBorder(abOriginal)
                )
                OutlinedButton(
                    onClick = onResetRecipe,
                    shape = RoundedCornerShape(10.dp),
                    contentPadding = PaddingValues(horizontal = 10.dp),
                    modifier = Modifier.height(34.dp)
                ) {
                    Icon(Icons.Default.Refresh, contentDescription = null, modifier = Modifier.size(14.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("复位", fontSize = 11.sp)
                }
                OutlinedButton(
                    onClick = onSaveRecipe,
                    shape = RoundedCornerShape(10.dp),
                    contentPadding = PaddingValues(horizontal = 10.dp),
                    modifier = Modifier.height(34.dp)
                ) {
                    Text("存 .gs.json", fontSize = 11.sp)
                }
            }
            Spacer(Modifier.height(6.dp))
            AnimatedContent(
                targetState = subTab,
                transitionSpec = {
                    val dir = if (targetState >= initialState) 1 else -1
                    (fadeIn(tween(180)) + slideInHorizontally(tween(200)) { dir * it / 8 })
                        .togetherWith(fadeOut(tween(120)) + slideOutHorizontally(tween(150)) { -dir * it / 10 })
                },
                label = "devSubTab"
            ) { tab ->
            Column(modifier = Modifier.fillMaxWidth()) {
            if (tab == 0) {
                LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    items(presets) { p ->
                        FilterChip(
                            selected = recipe == p.recipe,
                            onClick = { onRecipeChange(p.recipe) },
                            label = { Text(p.name, fontSize = 11.5.sp) },
                            colors = gleamChipColors(),
                            border = gleamChipBorder(recipe == p.recipe),
                            modifier = Modifier.minimumInteractiveComponentSize()
                        )
                    }
                }
                Spacer(Modifier.height(6.dp))
                ParamSlider("曝光", recipe.exposure, -3f..3f, "%+.2fEV", 0f) { onRecipeChange(recipe.copy(exposure = it)) }
                ParamSlider("对比度", recipe.contrast, -100f..100f, "%+.0f", 0f) { onRecipeChange(recipe.copy(contrast = it)) }
                ParamSlider("高光", recipe.highlights, -100f..100f, "%+.0f", 0f) { onRecipeChange(recipe.copy(highlights = it)) }
                ParamSlider("阴影", recipe.shadows, -100f..100f, "%+.0f", 0f) { onRecipeChange(recipe.copy(shadows = it)) }
                ParamSlider("色温", recipe.temp, -100f..100f, "%+.0f", 0f) { onRecipeChange(recipe.copy(temp = it)) }
                ParamSlider("色调", recipe.tint, -100f..100f, "%+.0f", 0f) { onRecipeChange(recipe.copy(tint = it)) }
                ParamSlider("自然饱和", recipe.vibrance, -100f..100f, "%+.0f", 0f) { onRecipeChange(recipe.copy(vibrance = it)) }
                ParamSlider("饱和度", recipe.saturation, -100f..100f, "%+.0f", 0f) { onRecipeChange(recipe.copy(saturation = it)) }
            } else {
                ParamSlider("色彩降噪", recipe.denoiseColor, 0f..100f, "%.0f", 0f) { onRecipeChange(recipe.copy(denoiseColor = it)) }
                ParamSlider("亮度降噪", recipe.denoiseLuma, 0f..100f, "%.0f", 0f) { onRecipeChange(recipe.copy(denoiseLuma = it)) }
                ParamSlider("清晰度", recipe.clarity, -100f..100f, "%+.0f", 0f) { onRecipeChange(recipe.copy(clarity = it)) }
                ParamSlider("锐化", recipe.sharpen, 0f..100f, "%.0f", 0f) { onRecipeChange(recipe.copy(sharpen = it)) }
                ParamSlider("暗角", recipe.vignette, -100f..100f, "%+.0f", 0f) { onRecipeChange(recipe.copy(vignette = it)) }
                ParamSlider("颗粒", recipe.grain, 0f..100f, "%.0f", 0f) { onRecipeChange(recipe.copy(grain = it)) }
                ParamSlider("褪色", recipe.fade, 0f..100f, "%.0f", 0f) { onRecipeChange(recipe.copy(fade = it)) }
            }
            }
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}

@Composable
fun CollagePanelContent(
    subTab: Int,
    onSubTab: (Int) -> Unit,
    collageLayouts: List<CollageLayout>,
    colLayoutId: String,
    onSelectLayout: (String) -> Unit,
    colAspect: String,
    onAspect: (String) -> Unit,
    colPad: Float, onColPad: (Float) -> Unit,
    colGutter: Float, onColGutter: (Float) -> Unit,
    colRadius: Float, onColRadius: (Float) -> Unit,
    colColor: Triple<Int, Int, Int>, onColColor: (Triple<Int, Int, Int>) -> Unit,
    colCount: Int,
    colTexts: List<CollageText>,
    onColTexts: (List<CollageText>) -> Unit,
    colStickers: List<CollageSticker>,
    onColStickers: (List<CollageSticker>) -> Unit,
    colSel: Long?,
    onColSel: (Long?) -> Unit,
    textPresets: List<TextPreset>,
    stickerItems: List<StickerItem>,
    onAddSticker: (StickerItem) -> Unit,
    collageSlots: List<CollageSlot>,
    onCollageSlots: (List<CollageSlot>) -> Unit,
    colSelSlot: Int?,
    onColSelSlot: (Int?) -> Unit,
    onPickCollage: () -> Unit,
    onClearCollage: () -> Unit,
    onShuffleCollage: () -> Unit,
    onSaveProject: () -> Unit,
    onOpenProject: () -> Unit,
    onSwapSlot: () -> Unit,
    onOpenQuickTextEdit: (Long) -> Unit,
    modifier: Modifier = Modifier,
    headerDragModifier: Modifier = Modifier
) {
    Column(modifier = modifier) {
        PinnedSubTabBar(
            tabs = listOf("版式", "排版", "文字", "贴纸"),
            selected = subTab,
            onSelect = onSubTab,
            headerDragModifier = headerDragModifier
        )
        AnimatedContent(
            targetState = subTab,
            transitionSpec = {
                val dir = if (targetState >= initialState) 1 else -1
                (fadeIn(tween(180)) + slideInHorizontally(tween(200)) { dir * it / 8 })
                    .togetherWith(fadeOut(tween(120)) + slideOutHorizontally(tween(150)) { -dir * it / 10 })
            },
            label = "colSubTab",
            modifier = Modifier.weight(1f)
        ) { tab ->
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 14.dp, vertical = 10.dp)
        ) {
            when (tab) {
                0 -> {
                    // 4 列满宽自适应网格（weight(1f) 消灭右侧空白）
                    collageLayouts.chunked(4).forEach { rowItems ->
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier.fillMaxWidth().padding(vertical = 3.dp)
                        ) {
                            rowItems.forEach { l ->
                                val sel = l.id == colLayoutId
                                val fg = if (sel) GleamAccent else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.55f)
                                Column(
                                    horizontalAlignment = Alignment.CenterHorizontally,
                                    modifier = Modifier
                                        .weight(1f)
                                        .height(64.dp)
                                        .clip(RoundedCornerShape(GleamRadius))
                                        .background(
                                            if (sel) GleamAccent.copy(alpha = 0.14f)
                                            else MaterialTheme.colorScheme.surfaceVariant
                                        )
                                        .border(
                                            width = if (sel) 1.2.dp else 0.dp,
                                            color = if (sel) GleamAccent else Color.Transparent,
                                            shape = RoundedCornerShape(GleamRadius)
                                        )
                                        .clickable { onSelectLayout(l.id) }
                                        .padding(6.dp)
                                ) {
                                    Canvas(modifier = Modifier.fillMaxWidth().weight(1f)) {
                                        val pad = 1.5f
                                        val rects = if (l.rects.isEmpty()) {
                                            val cols = if (l.slots <= 4) 2 else 3
                                            val rows = (l.slots + cols - 1) / cols
                                            List(l.slots) { i ->
                                                listOf((i % cols).toFloat() / cols, (i / cols).toFloat() / rows, 1f / cols, 1f / rows)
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
                                    Spacer(Modifier.height(3.dp))
                                    Text(
                                        l.name.take(5),
                                        fontSize = 9.sp,
                                        color = if (sel) GleamAccent else MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1
                                    )
                                }
                            }
                            repeat(4 - rowItems.size) { Spacer(Modifier.weight(1f)) }
                        }
                    }
                    Spacer(Modifier.height(10.dp))
                    Button(
                        onClick = onPickCollage,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth().height(GleamTouch)
                    ) {
                        Text("添加 / 选照片（已选 $colCount 张 · 点击空格可单填）", fontSize = 12.sp)
                    }
                    Spacer(Modifier.height(8.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        OutlinedButton(
                            onClick = onShuffleCollage,
                            shape = RoundedCornerShape(10.dp),
                            modifier = Modifier.weight(1f).height(40.dp),
                            contentPadding = PaddingValues(horizontal = 4.dp)
                        ) { Text("随机", fontSize = 11.5.sp) }
                        OutlinedButton(
                            onClick = onClearCollage,
                            shape = RoundedCornerShape(10.dp),
                            modifier = Modifier.weight(1f).height(40.dp),
                            contentPadding = PaddingValues(horizontal = 4.dp)
                        ) { Text("清空", fontSize = 11.5.sp) }
                        OutlinedButton(
                            onClick = onSaveProject,
                            shape = RoundedCornerShape(10.dp),
                            modifier = Modifier.weight(1f).height(40.dp),
                            contentPadding = PaddingValues(horizontal = 4.dp)
                        ) { Text("存工程", fontSize = 11.5.sp) }
                        OutlinedButton(
                            onClick = onOpenProject,
                            shape = RoundedCornerShape(10.dp),
                            modifier = Modifier.weight(1f).height(40.dp),
                            contentPadding = PaddingValues(horizontal = 4.dp)
                        ) { Text("开工程", fontSize = 11.5.sp) }
                    }
                }
                1 -> {
                    Text("画幅比例", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Spacer(Modifier.height(6.dp))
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
                            val sel = colAspect == k
                            FilterChip(
                                selected = sel,
                                onClick = { onAspect(k) },
                                label = { Text(label, fontSize = 11.5.sp) },
                                colors = gleamChipColors(),
                                border = gleamChipBorder(sel),
                                modifier = Modifier.minimumInteractiveComponentSize()
                            )
                        }
                    }
                    Spacer(Modifier.height(6.dp))
                    ParamSlider("外边距", colPad, 0f..12f, "%.1f%%", 2.4f, onColPad)
                    ParamSlider("格间距", colGutter, 0f..8f, "%.1f%%", 1.6f, onColGutter)
                    ParamSlider("圆角", colRadius, 0f..12f, "%.1f%%", 2.0f, onColRadius)
                    Spacer(Modifier.height(8.dp))
                    Text("底色", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Spacer(Modifier.height(6.dp))
                    ColorSwatchesRow(
                        colors = listOf(
                        "纯白" to Triple(255, 255, 255),
                        "暖米" to Triple(244, 238, 225),
                        "浅灰" to Triple(210, 214, 220),
                        "深灰" to Triple(64, 68, 76),
                        "炭黑" to Triple(20, 20, 22),
                        "胶片棕" to Triple(46, 36, 28)
                    ),
                        selected = colColor,
                        onSelect = onColColor
                    )
                    Spacer(Modifier.height(10.dp))
                    if (colSelSlot != null && collageSlots.size > colSelSlot) {
                        val si = colSelSlot
                        val st = collageSlots[si]
                        fun updSlot(f: (CollageSlot) -> CollageSlot) {
                            onCollageSlots(collageSlots.mapIndexed { i, x -> if (i == si) f(x) else x })
                        }
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text("格子 ${si + 1} 构图微调", fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = GleamAccent, modifier = Modifier.weight(1f))
                            OutlinedButton(
                                onClick = { updSlot { it.copy(rot = (it.rot + 1) % 4) } },
                                shape = RoundedCornerShape(8.dp),
                                contentPadding = PaddingValues(horizontal = 8.dp),
                                modifier = Modifier.height(32.dp)
                            ) { Text("转 90°", fontSize = 10.5.sp) }
                            Spacer(Modifier.width(6.dp))
                            OutlinedButton(
                                onClick = onSwapSlot,
                                shape = RoundedCornerShape(8.dp),
                                contentPadding = PaddingValues(horizontal = 8.dp),
                                modifier = Modifier.height(32.dp)
                            ) { Text("互换", fontSize = 10.5.sp) }
                        }
                        ParamSlider("横向", st.panX, -1f..1f, "%+.2f", 0f) { v -> updSlot { it.copy(panX = v) } }
                        ParamSlider("纵向", st.panY, -1f..1f, "%+.2f", 0f) { v -> updSlot { it.copy(panY = v) } }
                        ParamSlider("缩放", st.zoom, 1f..4f, "%.2f×", 1f) { v -> updSlot { it.copy(zoom = v) } }
                    } else {
                        Text(
                            "轻点画布上的格子即可调整构图、旋转或替换照片",
                            fontSize = 10.5.sp,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                }
                2 -> {
                    CollageTextSection(
                        texts = colTexts,
                        onTexts = onColTexts,
                        sel = colSel,
                        onSel = onColSel,
                        presets = textPresets,
                        onOpenQuickEdit = onOpenQuickTextEdit
                    )
                }
                else -> {
                    CollageStickerSection(
                        items = stickerItems,
                        stickers = colStickers,
                        onStickers = onColStickers,
                        sel = colSel,
                        onSel = onColSel,
                        onAdd = onAddSticker
                    )
                }
            }
            Spacer(Modifier.height(16.dp))
        }
        }
    }
}

@Composable
private fun CollageTextSection(
    texts: List<CollageText>,
    onTexts: (List<CollageText>) -> Unit,
    sel: Long?,
    onSel: (Long?) -> Unit,
    presets: List<TextPreset>,
    onOpenQuickEdit: (Long) -> Unit
) {
    val cur = texts.firstOrNull { it.id == sel }
    fun upd(f: (CollageText) -> CollageText) {
        val id = cur?.id ?: return
        onTexts(texts.map { if (it.id == id) f(it) else it })
    }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf("+ 地点标注", "+ 配文").forEachIndexed { i, label ->
            Button(
                onClick = {
                    val base = presets.getOrNull(if (i == 0) 0 else 1)
                    val t = CollageText(
                        text = if (i == 0) "屯溪老街" else "在这里，遇见慢下来的时光",
                        x = 0.5f,
                        y = if (i == 0) 0.25f else 0.78f,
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
            ) { Text(label, fontSize = 12.sp) }
        }
    }
    Spacer(Modifier.height(8.dp))
    if (texts.isEmpty()) {
        Text("点击上方添加文字，可在画布上直接拖动、双指缩放与旋转", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    texts.forEach { t ->
        val on = t.id == sel
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = GleamTouch)
                .clip(RoundedCornerShape(GleamRadius))
                .background(if (on) GleamAccent.copy(alpha = 0.14f) else MaterialTheme.colorScheme.surfaceVariant)
                .border(if (on) 1.dp else 0.dp, if (on) GleamAccent else Color.Transparent, RoundedCornerShape(GleamRadius))
                .clickable { onSel(t.id) }
                .padding(start = 10.dp)
        ) {
            Text(
                t.text.ifBlank { "（空文字）" }.take(16),
                fontSize = 12.sp,
                maxLines = 1,
                modifier = Modifier.weight(1f),
                color = if (on) GleamAccent else MaterialTheme.colorScheme.onSurface
            )
            IconButton(onClick = { onSel(t.id); onOpenQuickEdit(t.id) }, modifier = Modifier.size(GleamTouch)) {
                Icon(Icons.Default.Edit, contentDescription = "编辑文字", tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(18.dp))
            }
            IconButton(
                onClick = {
                    onTexts(texts.filter { it.id != t.id })
                    if (on) onSel(null)
                },
                modifier = Modifier.size(GleamTouch)
            ) {
                Icon(Icons.Default.Delete, contentDescription = "删除", tint = GleamAccent, modifier = Modifier.size(18.dp))
            }
        }
        Spacer(Modifier.height(4.dp))
    }
    if (cur != null) {
        Spacer(Modifier.height(6.dp))
        Text("文字样式", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(4.dp))
        LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            items(presets) { pv ->
                val active = cur.styleJson == pv.styleJson
                FilterChip(
                    selected = active,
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
                    label = { Text(pv.name, fontSize = 11.5.sp) },
                    colors = gleamChipColors(),
                    border = gleamChipBorder(active),
                    modifier = Modifier.minimumInteractiveComponentSize()
                )
            }
        }
        Spacer(Modifier.height(4.dp))
        ParamSlider("字号", cur.fontSize * 1000f, 20f..140f, "%.0f", 56f) { v -> upd { it.copy(fontSize = v / 1000f) } }
        ParamSlider("字距", cur.letterSpacing * 100f, 0f..30f, "%.0f", 5f) { v -> upd { it.copy(letterSpacing = v / 100f) } }
        ParamSlider("行距", cur.lineHeight, 0.8f..2.5f, "%.2f", 1.32f) { v -> upd { it.copy(lineHeight = v) } }
        ParamSlider("旋转", cur.rotationDeg, -180f..180f, "%+.0f°", 0f) { v -> upd { it.copy(rotationDeg = v) } }
        Spacer(Modifier.height(6.dp))
        Text("颜色", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(4.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            listOf(
                0xFFFFFFFF.toInt(), 0xFF141414.toInt(), 0xFFEC5E00.toInt(),
                0xFFFFD400.toInt(), 0xFFE53935.toInt(), 0xFF1E88E5.toInt()
            ).forEach { c ->
                Box(
                    modifier = Modifier.size(GleamTouch).clip(CircleShape).clickable { upd { it.copy(color = c) } },
                    contentAlignment = Alignment.Center
                ) {
                    Box(
                        modifier = Modifier
                            .size(28.dp)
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
private fun CollageStickerSection(
    items: List<StickerItem>,
    stickers: List<CollageSticker>,
    onStickers: (List<CollageSticker>) -> Unit,
    sel: Long?,
    onSel: (Long?) -> Unit,
    onAdd: (StickerItem) -> Unit
) {
    val cur = stickers.firstOrNull { it.id == sel }
    if (stickers.isNotEmpty()) {
        Text("已添加贴纸（${stickers.size}）· 画布上可拖动与双指缩放旋转", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(4.dp))
        stickers.forEachIndexed { idx, s ->
            val on = s.id == sel
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 40.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(if (on) GleamAccent.copy(alpha = 0.14f) else MaterialTheme.colorScheme.surfaceVariant)
                    .clickable { onSel(s.id) }
                    .padding(start = 10.dp)
            ) {
                Text("贴纸 #${idx + 1}", fontSize = 12.sp, color = if (on) GleamAccent else MaterialTheme.colorScheme.onSurface, modifier = Modifier.weight(1f))
                IconButton(
                    onClick = {
                        onStickers(stickers.filter { it.id != s.id })
                        if (on) onSel(null)
                    },
                    modifier = Modifier.size(GleamTouch)
                ) {
                    Icon(Icons.Default.Delete, contentDescription = "删除贴纸", tint = GleamAccent, modifier = Modifier.size(18.dp))
                }
            }
            Spacer(Modifier.height(4.dp))
        }
        if (cur != null) {
            ParamSlider("大小", cur.size * 100f, 5f..60f, "%.0f%%", 18f) { v ->
                onStickers(stickers.map { if (it.id == cur.id) it.copy(size = v / 100f) else it })
            }
            ParamSlider("旋转", cur.rotationDeg, -180f..180f, "%+.0f°", 0f) { v ->
                onStickers(stickers.map { if (it.id == cur.id) it.copy(rotationDeg = v) else it })
            }
        }
        Spacer(Modifier.height(8.dp))
    }

    Text("内置贴纸（点击贴到画布）", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
    Spacer(Modifier.height(6.dp))
    items.chunked(7).forEach { row ->
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.fillMaxWidth()) {
            row.forEach { st ->
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .height(GleamTouch)
                        .clip(RoundedCornerShape(10.dp))
                        .background(MaterialTheme.colorScheme.surfaceVariant)
                        .clickable { onAdd(st) },
                    contentAlignment = Alignment.Center
                ) {
                    Text(st.ch, fontSize = 20.sp)
                }
            }
            repeat(7 - row.size) { Spacer(Modifier.weight(1f)) }
        }
        Spacer(Modifier.height(4.dp))
    }
}

@Composable
private fun ColorSwatchesRow(
    colors: List<Pair<String, Triple<Int, Int, Int>>>,
    selected: Triple<Int, Int, Int>,
    onSelect: (Triple<Int, Int, Int>) -> Unit
) {
    Row(
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        colors.forEach { (name, c) ->
            val sel = c == selected
            val swatchScale by animateFloatAsState(
                targetValue = if (sel) 1.12f else 1f,
                animationSpec = spring(dampingRatio = 0.55f, stiffness = Spring.StiffnessMedium),
                label = "swatchScale"
            )
            val borderCol by animateColorAsState(
                targetValue = if (sel) GleamAccent else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.45f),
                animationSpec = tween(180),
                label = "swatchBorder"
            )
            val labelCol by animateColorAsState(
                targetValue = if (sel) GleamAccent else MaterialTheme.colorScheme.onSurfaceVariant,
                animationSpec = tween(180),
                label = "swatchLabel"
            )
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                modifier = Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(10.dp))
                    .clickable { onSelect(c) }
                    .padding(vertical = 4.dp)
            ) {
                Box(
                    modifier = Modifier
                        .size(30.dp)
                        .graphicsLayer { scaleX = swatchScale; scaleY = swatchScale }
                        .clip(CircleShape)
                        .background(Color(c.first, c.second, c.third))
                        .border(
                            width = if (sel) 2.5.dp else 1.2.dp,
                            color = borderCol,
                            shape = CircleShape
                        )
                )
                Spacer(Modifier.height(3.dp))
                Text(
                    name,
                    fontSize = 9.5.sp,
                    color = labelCol,
                    fontWeight = if (sel) FontWeight.SemiBold else FontWeight.Normal,
                    maxLines = 1
                )
            }
        }
    }
}

@Composable
private fun CompactTextField(label: String, value: String, onValueChange: (String) -> Unit) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label, fontSize = 11.sp) },
        textStyle = TextStyle(fontSize = 13.sp),
        singleLine = true,
        shape = RoundedCornerShape(10.dp),
        modifier = Modifier.fillMaxWidth()
    )
}

/**
 * 双击画布文字或点编辑图标弹出的轻量文本快编 Sheet（不挤乱下方参数抽屉）。
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TextQuickEditSheet(
    textLayer: CollageText,
    onChange: (CollageText) -> Unit,
    onDismiss: () -> Unit
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var draftText by remember(textLayer.id) { mutableStateOf(textLayer.text) }
    LaunchedEffect(draftText) {
        if (draftText != textLayer.text) {
            delay(200)
            onChange(textLayer.copy(text = draftText))
        }
    }
    fun commitAndClose() {
        if (draftText != textLayer.text) onChange(textLayer.copy(text = draftText))
        onDismiss()
    }
    ModalBottomSheet(
        onDismissRequest = { commitAndClose() },
        sheetState = sheetState,
        containerColor = MaterialTheme.colorScheme.surface
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 18.dp)
                .imePadding()
                .navigationBarsPadding()
                .padding(bottom = 18.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                Text("编辑文字内容", fontSize = 15.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                Button(onClick = { commitAndClose() }, shape = RoundedCornerShape(10.dp)) {
                    Text("完成", fontSize = 12.sp)
                }
            }
            OutlinedTextField(
                value = draftText,
                onValueChange = { draftText = it },
                placeholder = { Text("输入地点标注或配文") },
                textStyle = TextStyle(fontSize = 14.sp),
                maxLines = 4,
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.fillMaxWidth()
            )
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                listOf(
                    0xFFFFFFFF.toInt(), 0xFF141414.toInt(), 0xFFEC5E00.toInt(),
                    0xFFFFD400.toInt(), 0xFFE53935.toInt(), 0xFF1E88E5.toInt()
                ).forEach { c ->
                    Box(
                        modifier = Modifier
                            .size(GleamTouch)
                            .clip(CircleShape)
                            .clickable { onChange(textLayer.copy(color = c)) },
                        contentAlignment = Alignment.Center
                    ) {
                        Box(
                            modifier = Modifier
                                .size(28.dp)
                                .clip(CircleShape)
                                .background(Color(c))
                                .border(
                                    if (c == textLayer.color) 2.5.dp else 1.dp,
                                    if (c == textLayer.color) GleamAccent else MaterialTheme.colorScheme.outline,
                                    CircleShape
                                )
                        )
                    }
                }
            }
        }
    }
}
