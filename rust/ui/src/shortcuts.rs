//! 可自定义快捷键配置与按键录制（持久化到 settings.json）

use eframe::egui;
use serde::{Deserialize, Serialize};

/// 单个快捷键绑定（修饰键 + 主键）
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyBinding {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    pub key: String,
}

impl KeyBinding {
    pub fn new(ctrl: bool, shift: bool, alt: bool, key: &str) -> Self {
        Self {
            ctrl,
            shift,
            alt,
            key: key.to_string(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.key.trim().is_empty()
    }

    pub fn egui_key(&self) -> Option<egui::Key> {
        str_to_key(&self.key)
    }

    /// 精确匹配当前帧是否刚按下该快捷键（修饰键严格一致，避免 Ctrl+Z 误触发 Z）
    pub fn pressed(&self, i: &egui::InputState) -> bool {
        let Some(k) = self.egui_key() else {
            return false;
        };
        i.modifiers.command == self.ctrl
            && i.modifiers.shift == self.shift
            && i.modifiers.alt == self.alt
            && i.key_pressed(k)
    }

    /// 匹配按住状态（用于「按住对比原图」）
    pub fn down(&self, i: &egui::InputState) -> bool {
        let Some(k) = self.egui_key() else {
            return false;
        };
        let mods_ok = if !self.ctrl && !self.shift && !self.alt {
            !i.modifiers.command && !i.modifiers.alt
        } else {
            i.modifiers.command == self.ctrl
                && i.modifiers.shift == self.shift
                && i.modifiers.alt == self.alt
        };
        mods_ok && i.key_down(k)
    }

    /// 人类可读的快捷键标签（如 "Ctrl+E"、"空格"、"←"）
    pub fn display(&self) -> String {
        if self.is_empty() {
            return "未绑定".to_string();
        }
        let mut parts: Vec<&str> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        parts.push(key_display_name(&self.key));
        parts.join("+")
    }
}

/// 全部可自定义快捷键动作
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutAction {
    OpenFolder,
    Export,
    Undo,
    Redo,
    CompareOrig,
    PrevPhoto,
    NextPhoto,
    PrevTpl,
    NextTpl,
    SearchTpl,
    Immersive,
    ModeFrame,
    ModeCollage,
    ModeDevelop,
    CollageDupText,
    CollageDelete,
    CollageRotate,
}

impl ShortcutAction {
    pub const ALL: &'static [ShortcutAction] = &[
        Self::OpenFolder,
        Self::Export,
        Self::Undo,
        Self::Redo,
        Self::CompareOrig,
        Self::PrevPhoto,
        Self::NextPhoto,
        Self::PrevTpl,
        Self::NextTpl,
        Self::SearchTpl,
        Self::Immersive,
        Self::ModeFrame,
        Self::ModeCollage,
        Self::ModeDevelop,
        Self::CollageDupText,
        Self::CollageDelete,
        Self::CollageRotate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::OpenFolder => "打开文件夹",
            Self::Export => "导出当前/全部",
            Self::Undo => "撤销",
            Self::Redo => "重做",
            Self::CompareOrig => "按住对比原图",
            Self::PrevPhoto => "上一张照片",
            Self::NextPhoto => "下一张照片",
            Self::PrevTpl => "上一个模板（相框）",
            Self::NextTpl => "下一个模板（相框）",
            Self::SearchTpl => "搜索模板（相框）",
            Self::Immersive => "切换沉浸预览",
            Self::ModeFrame => "切换到「相框」工作台",
            Self::ModeCollage => "切换到「拼图」工作台",
            Self::ModeDevelop => "切换到「修图」工作台",
            Self::CollageDupText => "拼图 · 复制文字层",
            Self::CollageDelete => "拼图 · 删除层 / 清空格",
            Self::CollageRotate => "拼图 · 旋转当前格 90°",
        }
    }

    pub fn default_binding(self) -> KeyBinding {
        match self {
            Self::OpenFolder => KeyBinding::new(true, false, false, "O"),
            Self::Export => KeyBinding::new(true, false, false, "E"),
            Self::Undo => KeyBinding::new(true, false, false, "Z"),
            Self::Redo => KeyBinding::new(true, false, false, "Y"),
            Self::CompareOrig => KeyBinding::new(false, false, false, "Space"),
            Self::PrevPhoto => KeyBinding::new(false, false, false, "ArrowLeft"),
            Self::NextPhoto => KeyBinding::new(false, false, false, "ArrowRight"),
            Self::PrevTpl => KeyBinding::new(false, false, false, "ArrowUp"),
            Self::NextTpl => KeyBinding::new(false, false, false, "ArrowDown"),
            Self::SearchTpl => KeyBinding::new(true, false, false, "F"),
            Self::Immersive => KeyBinding::new(false, false, false, "Tab"),
            Self::ModeFrame => KeyBinding::new(true, false, false, "Num1"),
            Self::ModeCollage => KeyBinding::new(true, false, false, "Num2"),
            Self::ModeDevelop => KeyBinding::new(true, false, false, "Num3"),
            Self::CollageDupText => KeyBinding::new(true, false, false, "D"),
            Self::CollageDelete => KeyBinding::new(false, false, false, "Delete"),
            Self::CollageRotate => KeyBinding::new(false, false, false, "R"),
        }
    }
}

/// 持久化快捷键表（每个字段带独立 serde 默认值，兼容旧 settings.json）
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutsConfig {
    #[serde(default = "d_open_folder")]
    pub open_folder: KeyBinding,
    #[serde(default = "d_export")]
    pub export: KeyBinding,
    #[serde(default = "d_undo")]
    pub undo: KeyBinding,
    #[serde(default = "d_redo")]
    pub redo: KeyBinding,
    #[serde(default = "d_compare_orig")]
    pub compare_orig: KeyBinding,
    #[serde(default = "d_prev_photo")]
    pub prev_photo: KeyBinding,
    #[serde(default = "d_next_photo")]
    pub next_photo: KeyBinding,
    #[serde(default = "d_prev_tpl")]
    pub prev_tpl: KeyBinding,
    #[serde(default = "d_next_tpl")]
    pub next_tpl: KeyBinding,
    #[serde(default = "d_search_tpl")]
    pub search_tpl: KeyBinding,
    #[serde(default = "d_immersive")]
    pub immersive: KeyBinding,
    #[serde(default = "d_mode_frame")]
    pub mode_frame: KeyBinding,
    #[serde(default = "d_mode_collage")]
    pub mode_collage: KeyBinding,
    #[serde(default = "d_mode_develop")]
    pub mode_develop: KeyBinding,
    #[serde(default = "d_collage_dup_text")]
    pub collage_dup_text: KeyBinding,
    #[serde(default = "d_collage_delete")]
    pub collage_delete: KeyBinding,
    #[serde(default = "d_collage_rotate")]
    pub collage_rotate: KeyBinding,
}

fn d_open_folder() -> KeyBinding { ShortcutAction::OpenFolder.default_binding() }
fn d_export() -> KeyBinding { ShortcutAction::Export.default_binding() }
fn d_undo() -> KeyBinding { ShortcutAction::Undo.default_binding() }
fn d_redo() -> KeyBinding { ShortcutAction::Redo.default_binding() }
fn d_compare_orig() -> KeyBinding { ShortcutAction::CompareOrig.default_binding() }
fn d_prev_photo() -> KeyBinding { ShortcutAction::PrevPhoto.default_binding() }
fn d_next_photo() -> KeyBinding { ShortcutAction::NextPhoto.default_binding() }
fn d_prev_tpl() -> KeyBinding { ShortcutAction::PrevTpl.default_binding() }
fn d_next_tpl() -> KeyBinding { ShortcutAction::NextTpl.default_binding() }
fn d_search_tpl() -> KeyBinding { ShortcutAction::SearchTpl.default_binding() }
fn d_immersive() -> KeyBinding { ShortcutAction::Immersive.default_binding() }
fn d_mode_frame() -> KeyBinding { ShortcutAction::ModeFrame.default_binding() }
fn d_mode_collage() -> KeyBinding { ShortcutAction::ModeCollage.default_binding() }
fn d_mode_develop() -> KeyBinding { ShortcutAction::ModeDevelop.default_binding() }
fn d_collage_dup_text() -> KeyBinding { ShortcutAction::CollageDupText.default_binding() }
fn d_collage_delete() -> KeyBinding { ShortcutAction::CollageDelete.default_binding() }
fn d_collage_rotate() -> KeyBinding { ShortcutAction::CollageRotate.default_binding() }

impl Default for ShortcutsConfig {
    fn default() -> Self {
        Self {
            open_folder: d_open_folder(),
            export: d_export(),
            undo: d_undo(),
            redo: d_redo(),
            compare_orig: d_compare_orig(),
            prev_photo: d_prev_photo(),
            next_photo: d_next_photo(),
            prev_tpl: d_prev_tpl(),
            next_tpl: d_next_tpl(),
            search_tpl: d_search_tpl(),
            immersive: d_immersive(),
            mode_frame: d_mode_frame(),
            mode_collage: d_mode_collage(),
            mode_develop: d_mode_develop(),
            collage_dup_text: d_collage_dup_text(),
            collage_delete: d_collage_delete(),
            collage_rotate: d_collage_rotate(),
        }
    }
}

impl ShortcutsConfig {
    pub fn get(&self, a: ShortcutAction) -> &KeyBinding {
        match a {
            ShortcutAction::OpenFolder => &self.open_folder,
            ShortcutAction::Export => &self.export,
            ShortcutAction::Undo => &self.undo,
            ShortcutAction::Redo => &self.redo,
            ShortcutAction::CompareOrig => &self.compare_orig,
            ShortcutAction::PrevPhoto => &self.prev_photo,
            ShortcutAction::NextPhoto => &self.next_photo,
            ShortcutAction::PrevTpl => &self.prev_tpl,
            ShortcutAction::NextTpl => &self.next_tpl,
            ShortcutAction::SearchTpl => &self.search_tpl,
            ShortcutAction::Immersive => &self.immersive,
            ShortcutAction::ModeFrame => &self.mode_frame,
            ShortcutAction::ModeCollage => &self.mode_collage,
            ShortcutAction::ModeDevelop => &self.mode_develop,
            ShortcutAction::CollageDupText => &self.collage_dup_text,
            ShortcutAction::CollageDelete => &self.collage_delete,
            ShortcutAction::CollageRotate => &self.collage_rotate,
        }
    }

    pub fn get_mut(&mut self, a: ShortcutAction) -> &mut KeyBinding {
        match a {
            ShortcutAction::OpenFolder => &mut self.open_folder,
            ShortcutAction::Export => &mut self.export,
            ShortcutAction::Undo => &mut self.undo,
            ShortcutAction::Redo => &mut self.redo,
            ShortcutAction::CompareOrig => &mut self.compare_orig,
            ShortcutAction::PrevPhoto => &mut self.prev_photo,
            ShortcutAction::NextPhoto => &mut self.next_photo,
            ShortcutAction::PrevTpl => &mut self.prev_tpl,
            ShortcutAction::NextTpl => &mut self.next_tpl,
            ShortcutAction::SearchTpl => &mut self.search_tpl,
            ShortcutAction::Immersive => &mut self.immersive,
            ShortcutAction::ModeFrame => &mut self.mode_frame,
            ShortcutAction::ModeCollage => &mut self.mode_collage,
            ShortcutAction::ModeDevelop => &mut self.mode_develop,
            ShortcutAction::CollageDupText => &mut self.collage_dup_text,
            ShortcutAction::CollageDelete => &mut self.collage_delete,
            ShortcutAction::CollageRotate => &mut self.collage_rotate,
        }
    }

    /// 设置快捷键，并返回被冲突清除的旧动作名（如有）
    pub fn set_binding(&mut self, action: ShortcutAction, binding: KeyBinding) -> Option<&'static str> {
        let mut conflict_label: Option<&'static str> = None;
        if !binding.is_empty() {
            for &other in ShortcutAction::ALL {
                if other != action && *self.get(other) == binding {
                    *self.get_mut(other) = KeyBinding::new(false, false, false, "");
                    conflict_label = Some(other.label());
                }
            }
        }
        *self.get_mut(action) = binding;
        conflict_label
    }
}

const SUPPORTED_KEYS: &[(egui::Key, &str, &str)] = &[
    (egui::Key::A, "A", "A"),
    (egui::Key::B, "B", "B"),
    (egui::Key::C, "C", "C"),
    (egui::Key::D, "D", "D"),
    (egui::Key::E, "E", "E"),
    (egui::Key::F, "F", "F"),
    (egui::Key::G, "G", "G"),
    (egui::Key::H, "H", "H"),
    (egui::Key::I, "I", "I"),
    (egui::Key::J, "J", "J"),
    (egui::Key::K, "K", "K"),
    (egui::Key::L, "L", "L"),
    (egui::Key::M, "M", "M"),
    (egui::Key::N, "N", "N"),
    (egui::Key::O, "O", "O"),
    (egui::Key::P, "P", "P"),
    (egui::Key::Q, "Q", "Q"),
    (egui::Key::R, "R", "R"),
    (egui::Key::S, "S", "S"),
    (egui::Key::T, "T", "T"),
    (egui::Key::U, "U", "U"),
    (egui::Key::V, "V", "V"),
    (egui::Key::W, "W", "W"),
    (egui::Key::X, "X", "X"),
    (egui::Key::Y, "Y", "Y"),
    (egui::Key::Z, "Z", "Z"),
    (egui::Key::Num0, "Num0", "0"),
    (egui::Key::Num1, "Num1", "1"),
    (egui::Key::Num2, "Num2", "2"),
    (egui::Key::Num3, "Num3", "3"),
    (egui::Key::Num4, "Num4", "4"),
    (egui::Key::Num5, "Num5", "5"),
    (egui::Key::Num6, "Num6", "6"),
    (egui::Key::Num7, "Num7", "7"),
    (egui::Key::Num8, "Num8", "8"),
    (egui::Key::Num9, "Num9", "9"),
    (egui::Key::F1, "F1", "F1"),
    (egui::Key::F2, "F2", "F2"),
    (egui::Key::F3, "F3", "F3"),
    (egui::Key::F4, "F4", "F4"),
    (egui::Key::F5, "F5", "F5"),
    (egui::Key::F6, "F6", "F6"),
    (egui::Key::F7, "F7", "F7"),
    (egui::Key::F8, "F8", "F8"),
    (egui::Key::F9, "F9", "F9"),
    (egui::Key::F10, "F10", "F10"),
    (egui::Key::F11, "F11", "F11"),
    (egui::Key::F12, "F12", "F12"),
    (egui::Key::Space, "Space", "空格"),
    (egui::Key::Tab, "Tab", "Tab"),
    (egui::Key::Enter, "Enter", "Enter"),
    (egui::Key::Backspace, "Backspace", "Backspace"),
    (egui::Key::Delete, "Delete", "Del"),
    (egui::Key::Insert, "Insert", "Ins"),
    (egui::Key::Home, "Home", "Home"),
    (egui::Key::End, "End", "End"),
    (egui::Key::PageUp, "PageUp", "PgUp"),
    (egui::Key::PageDown, "PageDown", "PgDn"),
    (egui::Key::ArrowLeft, "ArrowLeft", "←"),
    (egui::Key::ArrowRight, "ArrowRight", "→"),
    (egui::Key::ArrowUp, "ArrowUp", "↑"),
    (egui::Key::ArrowDown, "ArrowDown", "↓"),
    (egui::Key::Minus, "Minus", "-"),
    (egui::Key::Plus, "Plus", "+"),
    (egui::Key::Equals, "Equals", "="),
    (egui::Key::Comma, "Comma", ","),
    (egui::Key::Period, "Period", "."),
    (egui::Key::Slash, "Slash", "/"),
    (egui::Key::Backslash, "Backslash", "\\"),
    (egui::Key::Semicolon, "Semicolon", ";"),
    (egui::Key::OpenBracket, "OpenBracket", "["),
    (egui::Key::CloseBracket, "CloseBracket", "]"),
];

pub fn str_to_key(name: &str) -> Option<egui::Key> {
    SUPPORTED_KEYS
        .iter()
        .find(|(_, k, _)| k.eq_ignore_ascii_case(name))
        .map(|(ek, _, _)| *ek)
}

pub fn key_display_name(name: &str) -> &str {
    SUPPORTED_KEYS
        .iter()
        .find(|(_, k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, _, disp)| *disp)
        .unwrap_or(name)
}

/// 录制模式下捕获当前帧按下的任意支持主键（与当前修饰键组合）
pub fn capture_pressed(i: &egui::InputState) -> Option<KeyBinding> {
    for &(ek, name, _) in SUPPORTED_KEYS {
        if i.key_pressed(ek) {
            return Some(KeyBinding {
                ctrl: i.modifiers.command,
                shift: i.modifiers.shift,
                alt: i.modifiers.alt,
                key: name.to_string(),
            });
        }
    }
    None
}
