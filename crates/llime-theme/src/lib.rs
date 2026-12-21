use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use thiserror::Error;
use zip::write::SimpleFileOptions;

pub const DEFAULT_THEME_JSON: &str = include_str!("../../../themes/default.json");
pub const EDITORIAL_THEME_JSON: &str = include_str!("../../../themes/editorial-card.json");

#[derive(Debug, Error)]
pub enum ThemeError {
    #[error("json parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("yaml parse error: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid theme: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeMeta {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub is_builtin: bool,
    #[serde(default)]
    pub source_path: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CandidateOrientation {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgeInsets {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Preedit,
    Candidates,
    TranslationPreview,
    LearningCard,
    StatusFooter,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SlotVisibility {
    Always,
    WhenComposing,
    WhenTranslationAvailable,
    WhenLearningInfoActive,
    Never,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SlotAlignment {
    Leading,
    Center,
    Trailing,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutSlot {
    pub id: String,
    pub kind: SlotKind,
    #[serde(default = "default_visibility")]
    pub visible: SlotVisibility,
    #[serde(default = "default_alignment")]
    pub alignment: SlotAlignment,
    #[serde(default)]
    pub show_mode_badge: bool,
    #[serde(default = "default_true")]
    pub show_index: bool,
    #[serde(default = "default_true")]
    pub show_expand_button: bool,
    #[serde(default = "default_true")]
    pub show_vocab_star: bool,
    #[serde(default = "default_true")]
    pub show_shortcut_hint: bool,
    #[serde(default = "default_true")]
    pub show_ipa: bool,
    #[serde(default = "default_true")]
    pub show_pos: bool,
    #[serde(default = "default_true")]
    pub show_meaning: bool,
    #[serde(default = "default_true")]
    pub show_example: bool,
}

fn default_visibility() -> SlotVisibility {
    SlotVisibility::Always
}

fn default_alignment() -> SlotAlignment {
    SlotAlignment::Leading
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeLayout {
    pub default_orientation: CandidateOrientation,
    pub corner_radius: f64,
    pub border_width: f64,
    pub padding: EdgeInsets,
    pub slot_spacing: f64,
    pub candidate_spacing: f64,
    pub max_candidates_per_page: usize,
    pub expanded_grid_columns: usize,
    pub expanded_grid_max_rows: usize,
    pub slots: Vec<LayoutSlot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeTypography {
    pub font_family: String,
    pub preedit_size: f64,
    pub candidate_size: f64,
    pub index_size: f64,
    pub translation_size: f64,
    pub ipa_font_family: String,
    pub ipa_size: f64,
    pub detail_size: f64,
}

fn default_opacity() -> f64 {
    1.0
}

fn default_bg_image_opacity() -> f64 {
    0.25
}

fn default_gradient_angle() -> f64 {
    135.0
}

fn default_anchor() -> String {
    "top_right".to_string()
}

/// Optional floating anime mascot / corner sticker decoration (can overflow outside card bounds!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeDecoration {
    pub id: String,
    pub image: String,
    #[serde(default = "default_anchor")]
    pub anchor: String,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub offset_x: f64,
    #[serde(default)]
    pub offset_y: f64,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorPalette {
    pub background: String,
    pub vibrancy: String,
    pub border: String,
    pub shadow_color: String,
    pub shadow_radius: f64,
    pub text_primary: String,
    pub text_secondary: String,
    pub text_muted: String,
    pub accent: String,
    pub highlight_bg: String,
    pub highlight_text: String,
    pub target_badge_bg: String,
    pub target_badge_text: String,
    pub ai_badge_bg: String,
    pub ai_badge_text: String,
    pub vocab_star_active: String,
    pub divider: String,
    #[serde(default)]
    pub background_gradient: Option<Vec<String>>,
    #[serde(default = "default_gradient_angle")]
    pub gradient_angle: f64,
    #[serde(default)]
    pub background_image: Option<String>,
    #[serde(default = "default_bg_image_opacity")]
    pub background_image_opacity: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeTokens {
    pub light: ColorPalette,
    pub dark: ColorPalette,
}

/// Complete declarative Theme definition supporting arbitrary slot ordering, flexible layouts,
/// gradients, background textures, and anime-style overlay decorations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeDefinition {
    pub meta: ThemeMeta,
    pub layout: ThemeLayout,
    pub typography: ThemeTypography,
    pub tokens: ThemeTokens,
    #[serde(default)]
    pub decorations: Vec<ThemeDecoration>,
    #[serde(default)]
    pub base_dir: Option<String>,
}

impl ThemeDefinition {
    pub fn from_json(s: &str) -> Result<Self, ThemeError> {
        let theme: Self = serde_json::from_str(s)?;
        theme.validate()?;
        Ok(theme)
    }

    pub fn from_yaml(s: &str) -> Result<Self, ThemeError> {
        let theme: Self = serde_yaml::from_str(s)?;
        theme.validate()?;
        Ok(theme)
    }

    pub fn from_file(path: &Path) -> Result<Self, ThemeError> {
        let text = std::fs::read_to_string(path)?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mut theme = if ext == "yaml" || ext == "yml" {
            Self::from_yaml(&text)?
        } else {
            Self::from_json(&text)?
        };
        theme.meta.is_builtin = false;
        theme.meta.source_path = Some(path.to_string_lossy().to_string());
        if let Some(parent) = path.parent() {
            theme.base_dir = Some(parent.to_string_lossy().to_string());
        }
        Ok(theme)
    }

    pub fn validate(&self) -> Result<(), ThemeError> {
        if self.meta.id.trim().is_empty() || self.meta.id.len() > 64 {
            return Err(ThemeError::Validation(
                "主题 meta.id 不能为空且长度需 ≤ 64 字符".into(),
            ));
        }
        if self.meta.name.trim().is_empty() || self.meta.name.chars().count() > 80 {
            return Err(ThemeError::Validation(
                "主题 meta.name 不能为空且长度需 ≤ 80 字符".into(),
            ));
        }

        // Layout bounds & slot integrity
        if self.layout.slots.is_empty() || self.layout.slots.len() > 12 {
            return Err(ThemeError::Validation(
                "layout.slots 数量需在 1..=12 之间".into(),
            ));
        }
        let mut seen_slot_ids = HashSet::new();
        for slot in &self.layout.slots {
            if slot.id.trim().is_empty() {
                return Err(ThemeError::Validation("layout.slots 中存在空的 slot.id".into()));
            }
            if !seen_slot_ids.insert(slot.id.as_str()) {
                return Err(ThemeError::Validation(format!(
                    "layout.slots 中存在重复的 slot.id: `{}`",
                    slot.id
                )));
            }
        }
        if !self
            .layout
            .slots
            .iter()
            .any(|s| s.kind == SlotKind::Candidates)
        {
            return Err(ThemeError::Validation(
                "layout.slots 必须包含 `candidates` 候选词槽位".into(),
            ));
        }
        validate_f64_range("layout.corner_radius", self.layout.corner_radius, 0.0, 64.0)?;
        validate_f64_range("layout.border_width", self.layout.border_width, 0.0, 12.0)?;
        validate_f64_range("layout.padding.top", self.layout.padding.top, 0.0, 120.0)?;
        validate_f64_range("layout.padding.right", self.layout.padding.right, 0.0, 120.0)?;
        validate_f64_range("layout.padding.bottom", self.layout.padding.bottom, 0.0, 120.0)?;
        validate_f64_range("layout.padding.left", self.layout.padding.left, 0.0, 120.0)?;
        validate_f64_range("layout.slot_spacing", self.layout.slot_spacing, 0.0, 64.0)?;
        validate_f64_range(
            "layout.candidate_spacing",
            self.layout.candidate_spacing,
            0.0,
            64.0,
        )?;
        if !(1..=9).contains(&self.layout.max_candidates_per_page) {
            return Err(ThemeError::Validation(
                "layout.max_candidates_per_page 需在 1..=9 之间".into(),
            ));
        }
        if !(1..=9).contains(&self.layout.expanded_grid_columns) {
            return Err(ThemeError::Validation(
                "layout.expanded_grid_columns 需在 1..=9 之间".into(),
            ));
        }
        if !(1..=12).contains(&self.layout.expanded_grid_max_rows) {
            return Err(ThemeError::Validation(
                "layout.expanded_grid_max_rows 需在 1..=12 之间".into(),
            ));
        }

        // Typography size bounds
        validate_f64_range("typography.preedit_size", self.typography.preedit_size, 6.0, 48.0)?;
        validate_f64_range(
            "typography.candidate_size",
            self.typography.candidate_size,
            6.0,
            48.0,
        )?;
        validate_f64_range("typography.index_size", self.typography.index_size, 6.0, 48.0)?;
        validate_f64_range(
            "typography.translation_size",
            self.typography.translation_size,
            6.0,
            48.0,
        )?;
        validate_f64_range("typography.ipa_size", self.typography.ipa_size, 6.0, 48.0)?;
        validate_f64_range("typography.detail_size", self.typography.detail_size, 6.0, 48.0)?;

        // Light & Dark palettes (HEX colors, vibrancy whitelist, gradients, shadow)
        validate_palette("tokens.light", &self.tokens.light)?;
        validate_palette("tokens.dark", &self.tokens.dark)?;

        // Decorations bounds & whitelist
        if self.decorations.len() > 8 {
            return Err(ThemeError::Validation(
                "decorations 贴纸数量最多支持 8 个".into(),
            ));
        }
        let mut seen_dec_ids = HashSet::new();
        for dec in &self.decorations {
            if dec.id.trim().is_empty() {
                return Err(ThemeError::Validation("decorations 中存在空的 id".into()));
            }
            if !seen_dec_ids.insert(dec.id.as_str()) {
                return Err(ThemeError::Validation(format!(
                    "decorations 中存在重复的 id: `{}`",
                    dec.id
                )));
            }
            if dec.image.trim().is_empty() {
                return Err(ThemeError::Validation(format!(
                    "贴纸 `{}` 的 image 路径不能为空",
                    dec.id
                )));
            }
            if !matches!(
                dec.anchor.as_str(),
                "top_right" | "top_left" | "bottom_right" | "bottom_left" | "right"
            ) {
                return Err(ThemeError::Validation(format!(
                    "贴纸 `{}` 的 anchor `{}` 无效（支持 top_right/top_left/bottom_right/bottom_left/right）",
                    dec.id, dec.anchor
                )));
            }
            validate_f64_range("decoration.width", dec.width, 4.0, 240.0)?;
            validate_f64_range("decoration.height", dec.height, 4.0, 240.0)?;
            validate_f64_range("decoration.offset_x", dec.offset_x, -160.0, 160.0)?;
            validate_f64_range("decoration.offset_y", dec.offset_y, -160.0, 160.0)?;
            validate_f64_range("decoration.opacity", dec.opacity, 0.0, 1.0)?;
        }

        Ok(())
    }
}

fn validate_f64_range(field: &str, val: f64, min: f64, max: f64) -> Result<(), ThemeError> {
    if !val.is_finite() || val < min || val > max {
        return Err(ThemeError::Validation(format!(
            "字段 `{}` 数值无效（当前 {}，允许范围 {}..={}）",
            field, val, min, max
        )));
    }
    Ok(())
}

fn validate_hex_color(field: &str, raw: &str) -> Result<(), ThemeError> {
    let s = raw.trim();
    let Some(hex) = s.strip_prefix('#') else {
        return Err(ThemeError::Validation(format!(
            "颜色字段 `{}` 格式错误：`{}`（需为 #RRGGBB 或 #RRGGBBAA）",
            field, raw
        )));
    };
    if (hex.len() != 6 && hex.len() != 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ThemeError::Validation(format!(
            "颜色字段 `{}` 格式错误：`{}`（需为 6 位或 8 位十六进制 HEX）",
            field, raw
        )));
    }
    Ok(())
}

fn validate_palette(prefix: &str, pal: &ColorPalette) -> Result<(), ThemeError> {
    if !matches!(
        pal.vibrancy.as_str(),
        "none" | "popover" | "hud_window" | "sidebar"
    ) {
        return Err(ThemeError::Validation(format!(
            "{}.vibrancy 值 `{}` 无效（支持 none/popover/hud_window/sidebar）",
            prefix, pal.vibrancy
        )));
    }
    validate_f64_range(&format!("{}.shadow_radius", prefix), pal.shadow_radius, 0.0, 80.0)?;
    validate_f64_range(
        &format!("{}.gradient_angle", prefix),
        pal.gradient_angle,
        -360.0,
        360.0,
    )?;
    validate_f64_range(
        &format!("{}.background_image_opacity", prefix),
        pal.background_image_opacity,
        0.0,
        1.0,
    )?;

    let color_fields = [
        ("background", pal.background.as_str()),
        ("border", pal.border.as_str()),
        ("shadow_color", pal.shadow_color.as_str()),
        ("text_primary", pal.text_primary.as_str()),
        ("text_secondary", pal.text_secondary.as_str()),
        ("text_muted", pal.text_muted.as_str()),
        ("accent", pal.accent.as_str()),
        ("highlight_bg", pal.highlight_bg.as_str()),
        ("highlight_text", pal.highlight_text.as_str()),
        ("target_badge_bg", pal.target_badge_bg.as_str()),
        ("target_badge_text", pal.target_badge_text.as_str()),
        ("ai_badge_bg", pal.ai_badge_bg.as_str()),
        ("ai_badge_text", pal.ai_badge_text.as_str()),
        ("vocab_star_active", pal.vocab_star_active.as_str()),
        ("divider", pal.divider.as_str()),
    ];
    for (name, val) in color_fields {
        validate_hex_color(&format!("{}.{}", prefix, name), val)?;
    }

    if let Some(ref grads) = pal.background_gradient {
        if !(2..=6).contains(&grads.len()) {
            return Err(ThemeError::Validation(format!(
                "{}.background_gradient 需包含 2..=6 个颜色值",
                prefix
            )));
        }
        for (i, c) in grads.iter().enumerate() {
            validate_hex_color(&format!("{}.background_gradient[{}]", prefix, i), c)?;
        }
    }
    Ok(())
}

/// Validate that every image referenced by an imported theme archive:
/// 1. Uses a strictly relative path (no absolute paths, no `..` traversal)
/// 2. Exists inside `theme_root` (no missing files or symlink escapes)
/// 3. Has a valid image signature (PNG / JPEG / WebP / GIF / safe SVG without `<script`)
fn validate_archive_assets(theme: &ThemeDefinition, theme_root: &Path) -> Result<(), ThemeError> {
    let canonical_root = theme_root.canonicalize()?;
    let mut refs: Vec<(&str, &str)> = Vec::new();
    for dec in &theme.decorations {
        refs.push(("decoration.image", dec.image.as_str()));
    }
    if let Some(ref bg) = theme.tokens.light.background_image {
        if !bg.trim().is_empty() {
            refs.push(("tokens.light.background_image", bg.as_str()));
        }
    }
    if let Some(ref bg) = theme.tokens.dark.background_image {
        if !bg.trim().is_empty() {
            refs.push(("tokens.dark.background_image", bg.as_str()));
        }
    }

    for (field, rel_raw) in refs {
        let trimmed = rel_raw.trim();
        if trimmed.starts_with('/') || trimmed.starts_with('~') || trimmed.starts_with('\\') {
            return Err(ThemeError::Validation(format!(
                "主题包内 `{}` 不允许使用绝对路径：`{}`",
                field, trimmed
            )));
        }
        let rel = Path::new(trimmed);
        if rel.is_absolute()
            || rel.components().any(|c| {
                matches!(
                    c,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err(ThemeError::Validation(format!(
                "主题包内 `{}` 包含非法路径：`{}`",
                field, trimmed
            )));
        }
        let full = theme_root.join(rel);
        if !full.is_file() {
            return Err(ThemeError::Validation(format!(
                "主题包缺少引用的图片素材 `{}`（字段 {}）",
                trimmed, field
            )));
        }
        let canonical_file = full.canonicalize()?;
        if !canonical_file.starts_with(&canonical_root) {
            return Err(ThemeError::Validation(format!(
                "图片素材 `{}` 试图越界访问包外文件",
                trimmed
            )));
        }
        validate_image_file_signature(&canonical_file, trimmed)?;
    }
    Ok(())
}

fn validate_image_file_signature(path: &Path, display_name: &str) -> Result<(), ThemeError> {
    let bytes = std::fs::read(path)?;
    if bytes.is_empty() {
        return Err(ThemeError::Validation(format!(
            "图片素材 `{}` 为空文件",
            display_name
        )));
    }
    let is_png = bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n";
    let is_jpeg = bytes.len() >= 3 && &bytes[..3] == b"\xFF\xD8\xFF";
    let is_webp = bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP";
    let is_gif = bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a");
    if is_png || is_jpeg || is_webp || is_gif {
        return Ok(());
    }
    if let Ok(text) = std::str::from_utf8(&bytes) {
        let lower = text.to_ascii_lowercase();
        if lower.contains("<svg") {
            if lower.contains("<script") || lower.contains("javascript:") {
                return Err(ThemeError::Validation(format!(
                    "SVG 素材 `{}` 包含不安全的脚本标签，已拒绝导入",
                    display_name
                )));
            }
            return Ok(());
        }
    }
    Err(ThemeError::Validation(format!(
        "素材 `{}` 不是有效的 PNG / JPEG / WebP / GIF / SVG 图片文件",
        display_name
    )))
}

#[derive(Debug, Clone)]
pub struct ThemeRegistry {
    themes: BTreeMap<String, ThemeDefinition>,
}

impl Default for ThemeRegistry {
    fn default() -> Self {
        Self::with_builtins()
    }
}

const BUILTIN_THEME_IDS: &[&str] = &["default", "editorial-card"];

fn is_builtin_id(id: &str) -> bool {
    BUILTIN_THEME_IDS.contains(&id)
}

fn sanitize_theme_id(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "custom-theme".to_string()
    } else {
        trimmed
    }
}

fn find_manifest_in_dir(dir: &Path) -> Option<PathBuf> {
    for name in ["theme.json", "theme.yaml", "theme.yml"] {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    // Also accept a single top-level *.json / *.yaml / *.yml file in the directory
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut manifests = Vec::new();
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(ext.as_str(), "json" | "yaml" | "yml") {
                    manifests.push(p);
                }
            }
        }
        if manifests.len() == 1 {
            return manifests.pop();
        }
    }
    None
}

/// Locate the effective theme root inside an extracted archive staging directory:
/// supports BOTH flat archives (`theme.json` + `assets/` at root) AND single-folder archives
/// (like macOS Finder's Compress -> `my-theme/theme.json` + `my-theme/assets/`).
fn resolve_extracted_theme_root(staging_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    if let Some(m) = find_manifest_in_dir(staging_dir) {
        return Some((staging_dir.to_path_buf(), m));
    }
    let Ok(rd) = std::fs::read_dir(staging_dir) else {
        return None;
    };
    let subdirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| !n.starts_with('.') && n != "__MACOSX")
                    .unwrap_or(false)
        })
        .collect();
    if subdirs.len() == 1 {
        if let Some(m) = find_manifest_in_dir(&subdirs[0]) {
            return Some((subdirs[0].clone(), m));
        }
    }
    None
}

fn add_dir_to_zip<W: Write + std::io::Seek>(
    zip: &mut zip::ZipWriter<W>,
    base_dir: &Path,
    cur_dir: &Path,
    options: SimpleFileOptions,
) -> std::io::Result<()> {
    for entry in std::fs::read_dir(cur_dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') || name == "__MACOSX" {
            continue;
        }
        let rel = path
            .strip_prefix(base_dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if path.is_dir() {
            add_dir_to_zip(zip, base_dir, &path, options)?;
        } else if path.is_file() {
            zip.start_file(&rel, options)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            let bytes = std::fs::read(&path)?;
            zip.write_all(&bytes)?;
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if src_path.is_file() {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

/// Copy any referenced asset (`background_image` / `decorations[].image`) into `bundle_dir/assets/`
/// and rewrite its path to a clean relative `"assets/<filename>"` path.
fn localize_theme_assets(theme: &mut ThemeDefinition, src_base: Option<&Path>, bundle_dir: &Path) {
    let assets_dir = bundle_dir.join("assets");
    let copy_asset = |img_path: &mut String| {
        let trimmed = img_path.trim();
        if trimmed.is_empty() {
            return;
        }
        let p = PathBuf::from(trimmed);
        let resolved = if p.is_absolute() {
            p
        } else if let Some(base) = src_base {
            base.join(&p)
        } else {
            return;
        };
        if resolved.is_file() {
            if let Some(fname) = resolved.file_name() {
                if std::fs::create_dir_all(&assets_dir).is_ok() {
                    let dst = assets_dir.join(fname);
                    if resolved != dst {
                        let _ = std::fs::copy(&resolved, &dst);
                    }
                    *img_path = format!("assets/{}", fname.to_string_lossy());
                }
            }
        }
    };

    for dec in &mut theme.decorations {
        copy_asset(&mut dec.image);
    }
    if let Some(ref mut bg) = theme.tokens.light.background_image {
        copy_asset(bg);
    }
    if let Some(ref mut bg) = theme.tokens.dark.background_image {
        copy_asset(bg);
    }
}

impl ThemeRegistry {
    pub fn default_user_themes_dir() -> PathBuf {
        let base = dirs::config_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("Keyling").join("themes")
    }

    /// Optional legacy theme directories discovered automatically for seamless upgrades & dotfile setups.
    pub fn legacy_theme_dirs() -> Vec<PathBuf> {
        let mut dirs_list = Vec::new();
        let primary = Self::default_user_themes_dir();
        if let Some(base) = dirs::config_dir() {
            let old_app = base.join("learn-language-ime").join("themes");
            if old_app != primary {
                dirs_list.push(old_app);
            }
        }
        if let Some(home) = dirs::home_dir() {
            for rel in [".config/learn-language-ime/themes", ".config/keyling/themes"] {
                let p = home.join(rel);
                if p != primary && !dirs_list.contains(&p) {
                    dirs_list.push(p);
                }
            }
        }
        dirs_list
    }

    pub fn with_builtins() -> Self {
        let mut reg = Self {
            themes: BTreeMap::new(),
        };
        if let Ok(mut t) = ThemeDefinition::from_json(DEFAULT_THEME_JSON) {
            t.meta.is_builtin = true;
            reg.themes.insert(t.meta.id.clone(), t);
        }
        if let Ok(mut t) = ThemeDefinition::from_json(EDITORIAL_THEME_JSON) {
            t.meta.is_builtin = true;
            reg.themes.insert(t.meta.id.clone(), t);
        }
        reg
    }

    /// Scan both single `.json`/`.yaml`/`.yml` files AND self-contained theme bundle directories
    /// (subdirectories containing `theme.json` / `theme.yaml` + `assets/`).
    pub fn load_directory(&mut self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(manifest) = find_manifest_in_dir(&path) {
                    if let Ok(mut theme) = ThemeDefinition::from_file(&manifest) {
                        if !is_builtin_id(&theme.meta.id) {
                            theme.meta.is_builtin = false;
                            self.themes.insert(theme.meta.id.clone(), theme);
                        }
                    }
                }
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(ext.as_str(), "json" | "yaml" | "yml") {
                if let Ok(mut theme) = ThemeDefinition::from_file(&path) {
                    if !is_builtin_id(&theme.meta.id) {
                        theme.meta.is_builtin = false;
                        self.themes.insert(theme.meta.id.clone(), theme);
                    }
                }
            }
        }
    }

    /// Reload built-in themes + all user theme directories from disk.
    pub fn reload_from_user_dirs(&mut self) {
        *self = Self::with_builtins();
        for legacy in Self::legacy_theme_dirs() {
            self.load_directory(&legacy);
        }
        self.load_directory(&Self::default_user_themes_dir());
    }

    /// Import a theme from a single `.lltheme` / `.zip` archive (recommended),
    /// a theme bundle directory, or a standalone `.json`/`.yaml` file into `user_dir`.
    pub fn import_from_path(
        &mut self,
        src: &Path,
        user_dir: &Path,
    ) -> Result<ThemeMeta, ThemeError> {
        std::fs::create_dir_all(user_dir)?;

        let ext = src
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if src.is_file() && matches!(ext.as_str(), "lltheme" | "zip") {
            return self.import_from_archive(src, user_dir);
        }

        if src.is_dir() {
            let manifest = find_manifest_in_dir(src).ok_or_else(|| {
                ThemeError::Validation(
                    "所选文件夹中未找到 theme.json / theme.yaml 主题清单文件".into(),
                )
            })?;
            let mut theme = ThemeDefinition::from_file(&manifest)?;
            let id = sanitize_theme_id(&theme.meta.id);
            if is_builtin_id(&id) {
                return Err(ThemeError::Validation(format!(
                    "无法覆盖内置主题 ID `{}`，请修改 meta.id 后再导入",
                    id
                )));
            }
            theme.meta.id = id.clone();
            let dst_dir = user_dir.join(&id);
            if dst_dir.exists() && dst_dir != src {
                let _ = std::fs::remove_dir_all(&dst_dir);
            }
            if dst_dir != src {
                copy_dir_recursive(src, &dst_dir)?;
            }
            let dst_manifest = find_manifest_in_dir(&dst_dir).unwrap_or_else(|| dst_dir.join("theme.json"));
            theme.meta.is_builtin = false;
            theme.meta.source_path = Some(dst_manifest.to_string_lossy().to_string());
            theme.base_dir = Some(dst_dir.to_string_lossy().to_string());
            let meta = theme.meta.clone();
            self.themes.insert(id, theme);
            return Ok(meta);
        }

        // Single JSON/YAML theme file
        let mut theme = ThemeDefinition::from_file(src)?;
        let id = sanitize_theme_id(&theme.meta.id);
        if is_builtin_id(&id) {
            return Err(ThemeError::Validation(format!(
                "无法覆盖内置主题 ID `{}`，请修改 meta.id 后再导入",
                id
            )));
        }
        theme.meta.id = id.clone();

        let has_assets = !theme.decorations.is_empty()
            || theme.tokens.light.background_image.is_some()
            || theme.tokens.dark.background_image.is_some();

        let dst_dir = user_dir.join(&id);
        std::fs::create_dir_all(&dst_dir)?;
        if has_assets {
            localize_theme_assets(&mut theme, src.parent(), &dst_dir);
        }

        let dst_manifest = dst_dir.join("theme.json");
        theme.meta.is_builtin = false;
        theme.meta.source_path = None;
        theme.base_dir = None;
        let pretty = serde_json::to_string_pretty(&theme)?;
        std::fs::write(&dst_manifest, pretty)?;

        theme.meta.source_path = Some(dst_manifest.to_string_lossy().to_string());
        theme.base_dir = Some(dst_dir.to_string_lossy().to_string());
        let meta = theme.meta.clone();
        self.themes.insert(id, theme);
        Ok(meta)
    }

    /// Securely extract and import a `.lltheme` or `.zip` theme archive
    /// (streaming anti-ZIP-bomb byte cap, entry count cap, zip-slip guard, schema + asset signature validation).
    pub fn import_from_archive(
        &mut self,
        archive_path: &Path,
        user_dir: &Path,
    ) -> Result<ThemeMeta, ThemeError> {
        const MAX_ARCHIVE_BYTES: u64 = 25 * 1024 * 1024;
        const MAX_SINGLE_FILE_BYTES: u64 = 10 * 1024 * 1024;
        const MAX_ARCHIVE_ENTRIES: usize = 64;

        let file = std::fs::File::open(archive_path)?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| ThemeError::Validation(format!("无效的主题压缩包（需为 .lltheme / .zip 格式）：{}", e)))?;

        if archive.len() > MAX_ARCHIVE_ENTRIES {
            return Err(ThemeError::Validation(format!(
                "主题压缩包内文件数过多（{} > {}），已拒绝导入",
                archive.len(),
                MAX_ARCHIVE_ENTRIES
            )));
        }

        let staging = std::env::temp_dir().join(format!(
            "llime_theme_import_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging)?;

        let mut total_bytes = 0u64;
        let extract_result: Result<(), ThemeError> = (|| {
            for i in 0..archive.len() {
                let entry = archive
                    .by_index(i)
                    .map_err(|e| ThemeError::Validation(format!("读取压缩包条目失败：{}", e)))?;
                let Some(enclosed) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                    return Err(ThemeError::Validation(
                        "主题压缩包包含非法路径穿越条目（..），已拒绝导入".into(),
                    ));
                };
                let enclosed_str = enclosed.to_string_lossy();
                if enclosed_str.starts_with("__MACOSX")
                    || enclosed
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n == ".DS_Store" || n.starts_with("._"))
                        .unwrap_or(false)
                {
                    continue;
                }
                let out_path = staging.join(&enclosed);
                if entry.is_dir() {
                    std::fs::create_dir_all(&out_path)?;
                } else {
                    if let Some(parent) = out_path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    // Streaming byte limit prevents single-entry ZIP bombs from exhausting RAM!
                    let remaining = MAX_ARCHIVE_BYTES.saturating_sub(total_bytes);
                    let entry_limit = remaining.min(MAX_SINGLE_FILE_BYTES);
                    let mut buf = Vec::new();
                    entry.take(entry_limit + 1).read_to_end(&mut buf)?;
                    if (buf.len() as u64) > MAX_SINGLE_FILE_BYTES {
                        return Err(ThemeError::Validation(
                            "主题压缩包中单个文件超过 10MB 上限，已拒绝导入".into(),
                        ));
                    }
                    total_bytes = total_bytes.saturating_add(buf.len() as u64);
                    if total_bytes > MAX_ARCHIVE_BYTES {
                        return Err(ThemeError::Validation(
                            "主题压缩包解压后超过 25MB 上限，已拒绝导入".into(),
                        ));
                    }
                    std::fs::write(&out_path, &buf)?;
                }
            }
            Ok(())
        })();

        if let Err(e) = extract_result {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }

        let Some((theme_root, manifest_path)) = resolve_extracted_theme_root(&staging) else {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(ThemeError::Validation(
                "主题压缩包中未找到 theme.json / theme.yaml 清单文件".into(),
            ));
        };

        let mut theme = match ThemeDefinition::from_file(&manifest_path) {
            Ok(t) => t,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(e);
            }
        };

        if let Err(e) = validate_archive_assets(&theme, &theme_root) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }

        let id = sanitize_theme_id(&theme.meta.id);
        if is_builtin_id(&id) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(ThemeError::Validation(format!(
                "无法覆盖内置主题 ID `{}`，请修改 meta.id 后再导入",
                id
            )));
        }
        theme.meta.id = id.clone();

        std::fs::create_dir_all(user_dir)?;
        let dst_dir = user_dir.join(&id);
        if dst_dir.exists() {
            let _ = std::fs::remove_dir_all(&dst_dir);
        }
        copy_dir_recursive(&theme_root, &dst_dir)?;
        localize_theme_assets(&mut theme, Some(&dst_dir), &dst_dir);

        let dst_manifest = dst_dir.join("theme.json");
        theme.meta.is_builtin = false;
        theme.meta.source_path = None;
        theme.base_dir = None;
        std::fs::write(&dst_manifest, serde_json::to_string_pretty(&theme)?)?;

        let _ = std::fs::remove_dir_all(&staging);

        theme.meta.source_path = Some(dst_manifest.to_string_lossy().to_string());
        theme.base_dir = Some(dst_dir.to_string_lossy().to_string());
        let meta = theme.meta.clone();
        self.themes.insert(id, theme);
        Ok(meta)
    }

    /// Package any installed theme (manifest + all local assets) into a single `.lltheme` ZIP archive.
    pub fn export_to_archive(&self, id: &str, dest_archive: &Path) -> Result<(), ThemeError> {
        let Some(orig) = self.themes.get(id) else {
            return Err(ThemeError::Validation(format!("未找到主题 `{}`", id)));
        };
        let mut export_theme = orig.clone();
        export_theme.meta.is_builtin = false;
        export_theme.meta.source_path = None;
        export_theme.base_dir = None;

        if let Some(parent) = dest_archive.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = std::fs::File::create(dest_archive)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("theme.json", options)
            .map_err(|e| ThemeError::Validation(format!("写入主题清单失败：{}", e)))?;
        let manifest_json = serde_json::to_string_pretty(&export_theme)?;
        zip.write_all(manifest_json.as_bytes())?;

        // Include bundled `assets/` directory if present
        if let Some(ref base) = orig.base_dir {
            let base_path = Path::new(base);
            let assets_dir = base_path.join("assets");
            if assets_dir.is_dir() {
                add_dir_to_zip(&mut zip, base_path, &assets_dir, options)?;
            }
        }

        zip.finish()
            .map_err(|e| ThemeError::Validation(format!("打包主题压缩包失败：{}", e)))?;
        Ok(())
    }

    /// Create or update a custom theme from Preferences UI and persist as a self-contained bundle under `user_dir`.
    pub fn save_custom_theme(
        &mut self,
        mut theme: ThemeDefinition,
        user_dir: &Path,
    ) -> Result<ThemeMeta, ThemeError> {
        let id = sanitize_theme_id(&theme.meta.id);
        if is_builtin_id(&id) {
            return Err(ThemeError::Validation(format!(
                "内置主题 `{}` 不可直接修改，请使用新的主题 ID",
                id
            )));
        }
        theme.meta.id = id.clone();
        theme.validate()?;

        std::fs::create_dir_all(user_dir)?;
        let dst_dir = user_dir.join(&id);
        std::fs::create_dir_all(&dst_dir)?;

        let existing_base = theme.base_dir.clone().map(PathBuf::from);
        localize_theme_assets(&mut theme, existing_base.as_deref(), &dst_dir);

        let dst_manifest = dst_dir.join("theme.json");
        theme.meta.is_builtin = false;
        theme.meta.source_path = None;
        theme.base_dir = None;
        let pretty = serde_json::to_string_pretty(&theme)?;
        std::fs::write(&dst_manifest, pretty)?;

        theme.meta.source_path = Some(dst_manifest.to_string_lossy().to_string());
        theme.base_dir = Some(dst_dir.to_string_lossy().to_string());
        let meta = theme.meta.clone();
        self.themes.insert(id, theme);
        Ok(meta)
    }

    /// Delete a user-installed/custom theme from disk and memory (built-in themes are protected).
    pub fn delete_theme(&mut self, id: &str, user_dir: &Path) -> Result<(), ThemeError> {
        if is_builtin_id(id) {
            return Err(ThemeError::Validation("内置主题不可删除".into()));
        }
        let Some(existing) = self.themes.get(id).cloned() else {
            return Err(ThemeError::Validation(format!("未找到主题 `{}`", id)));
        };
        if existing.meta.is_builtin {
            return Err(ThemeError::Validation("内置主题不可删除".into()));
        }

        // Safely remove the theme bundle folder or standalone file inside allowed theme directories
        let mut allowed_roots = vec![user_dir.to_path_buf()];
        allowed_roots.extend(Self::legacy_theme_dirs());

        if let Some(ref sp) = existing.meta.source_path {
            let p = PathBuf::from(sp);
            let under_allowed = allowed_roots.iter().any(|root| p.starts_with(root));
            if under_allowed {
                let is_bundle_manifest = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| matches!(n, "theme.json" | "theme.yaml" | "theme.yml"))
                    .unwrap_or(false);
                if is_bundle_manifest {
                    if let Some(bundle_dir) = p.parent() {
                        if allowed_roots
                            .iter()
                            .any(|root| bundle_dir.starts_with(root) && bundle_dir != root)
                        {
                            let _ = std::fs::remove_dir_all(bundle_dir);
                        }
                    }
                } else if p.is_file() {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
        // Also remove user_dir/<id> or user_dir/<id>.json if present
        let by_id_dir = user_dir.join(id);
        if by_id_dir.is_dir() {
            let _ = std::fs::remove_dir_all(by_id_dir);
        }
        for ext in ["json", "yaml", "yml"] {
            let by_id_file = user_dir.join(format!("{}.{}", id, ext));
            if by_id_file.is_file() {
                let _ = std::fs::remove_file(by_id_file);
            }
        }

        self.themes.remove(id);
        Ok(())
    }

    pub fn contains(&self, id: &str) -> bool {
        self.themes.contains_key(id)
    }

    pub fn get(&self, id: &str) -> &ThemeDefinition {
        self.themes
            .get(id)
            .or_else(|| self.themes.get("default"))
            .expect("built-in default theme must exist")
    }

    pub fn list(&self) -> Vec<ThemeMeta> {
        self.themes.values().map(|t| t.meta.clone()).collect()
    }

    pub fn list_definitions(&self) -> Vec<ThemeDefinition> {
        self.themes.values().cloned().collect()
    }

    pub fn register(&mut self, theme: ThemeDefinition) -> Result<(), ThemeError> {
        theme.validate()?;
        self.themes.insert(theme.meta.id.clone(), theme);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_builtin_flexible_themes_and_yaml() {
        let reg = ThemeRegistry::with_builtins();
        assert_eq!(reg.list().len(), 2);

        let def = reg.get("default");
        assert_eq!(def.layout.default_orientation, CandidateOrientation::Horizontal);
        assert_eq!(def.layout.slots[1].kind, SlotKind::Candidates);

        let ed = reg.get("editorial-card");
        assert_eq!(ed.layout.default_orientation, CandidateOrientation::Vertical);
        // Flexible layout verified: translation banner placed BEFORE candidates!
        assert_eq!(ed.layout.slots[1].kind, SlotKind::TranslationPreview);
        assert_eq!(ed.layout.slots[2].kind, SlotKind::Candidates);

        // YAML roundtrip
        let yaml_str = serde_yaml::to_string(def).unwrap();
        let from_yaml = ThemeDefinition::from_yaml(&yaml_str).unwrap();
        assert_eq!(from_yaml.meta.id, "default");
    }

    #[test]
    fn theme_crud_import_with_assets_save_delete_and_builtin_protection() {
        let tmp = std::env::temp_dir().join(format!(
            "llime_theme_crud_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let src_dir = tmp.join("src");
        let user_dir = tmp.join("user_themes");
        std::fs::create_dir_all(src_dir.join("imgs")).unwrap();
        // Valid PNG magic header
        std::fs::write(src_dir.join("imgs/mascot.png"), b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR").unwrap();

        let mut custom = ThemeDefinition::from_json(DEFAULT_THEME_JSON).unwrap();
        custom.meta.id = "my-anime".to_string();
        custom.meta.name = "My Anime".to_string();
        custom.decorations.push(ThemeDecoration {
            id: "mascot".to_string(),
            image: "imgs/mascot.png".to_string(),
            anchor: "top_right".to_string(),
            width: 56.0,
            height: 72.0,
            offset_x: 10.0,
            offset_y: -18.0,
            opacity: 0.95,
        });
        let src_file = src_dir.join("my-anime.json");
        std::fs::write(&src_file, serde_json::to_string_pretty(&custom).unwrap()).unwrap();

        let mut reg = ThemeRegistry::with_builtins();
        // Built-in delete MUST fail
        assert!(reg.delete_theme("default", &user_dir).is_err());

        // Import single JSON file -> auto-bundles referenced asset into user_dir/my-anime/assets/mascot.png!
        let meta = reg.import_from_path(&src_file, &user_dir).unwrap();
        assert_eq!(meta.id, "my-anime");
        assert!(!meta.is_builtin);
        assert!(user_dir.join("my-anime/theme.json").is_file());
        assert!(user_dir.join("my-anime/assets/mascot.png").is_file());
        let loaded = reg.get("my-anime");
        assert_eq!(loaded.decorations[0].image, "assets/mascot.png");

        // Save custom theme directly
        let mut created = ThemeDefinition::from_json(EDITORIAL_THEME_JSON).unwrap();
        created.meta.id = "Mint Fresh".to_string();
        created.meta.name = "Mint Fresh".to_string();
        let saved = reg.save_custom_theme(created, &user_dir).unwrap();
        assert_eq!(saved.id, "mint-fresh");
        assert!(reg.contains("mint-fresh"));

        // Export custom theme to single `.lltheme` archive -> delete -> re-import archive!
        let archive_file = tmp.join("my-anime.lltheme");
        reg.export_to_archive("my-anime", &archive_file).unwrap();
        assert!(archive_file.is_file());

        // Delete custom theme removes both in-memory & disk bundle
        reg.delete_theme("my-anime", &user_dir).unwrap();
        assert!(!reg.contains("my-anime"));
        assert!(!user_dir.join("my-anime").exists());

        // Re-import from single `.lltheme` archive -> restores manifest AND assets cleanly!
        let reimported = reg.import_from_path(&archive_file, &user_dir).unwrap();
        assert_eq!(reimported.id, "my-anime");
        assert!(user_dir.join("my-anime/theme.json").is_file());
        assert!(user_dir.join("my-anime/assets/mascot.png").is_file());
        assert_eq!(reg.get("my-anime").decorations[0].image, "assets/mascot.png");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rejects_malformed_colors_bounds_missing_assets_and_unsafe_archives() {
        let base = ThemeDefinition::from_json(DEFAULT_THEME_JSON).unwrap();

        // 1. Invalid HEX color rejected
        let mut bad_hex = base.clone();
        bad_hex.tokens.light.background = "not-a-color".into();
        assert!(bad_hex.validate().is_err());

        let mut short_hex = base.clone();
        short_hex.tokens.dark.accent = "#12345".into();
        assert!(short_hex.validate().is_err());

        // 2. Invalid numeric bounds / NaN / 0 grid columns rejected
        let mut bad_radius = base.clone();
        bad_radius.layout.corner_radius = -5.0;
        assert!(bad_radius.validate().is_err());

        let mut bad_font = base.clone();
        bad_font.typography.candidate_size = 500.0;
        assert!(bad_font.validate().is_err());

        let mut bad_cols = base.clone();
        bad_cols.layout.expanded_grid_columns = 0;
        assert!(bad_cols.validate().is_err());

        let mut too_many_cols = base.clone();
        too_many_cols.layout.expanded_grid_columns = 10;
        assert!(too_many_cols.validate().is_err());

        let mut too_many_per_page = base.clone();
        too_many_per_page.layout.max_candidates_per_page = 10;
        assert!(too_many_per_page.validate().is_err());

        let mut bad_nan = base.clone();
        bad_nan.layout.border_width = f64::NAN;
        assert!(bad_nan.validate().is_err());

        // 3. Invalid vibrancy / anchor / duplicate slot.id rejected
        let mut bad_vib = base.clone();
        bad_vib.tokens.light.vibrancy = "acrylic_hack".into();
        assert!(bad_vib.validate().is_err());

        let mut dup_slot = base.clone();
        dup_slot.layout.slots[1].id = dup_slot.layout.slots[0].id.clone();
        assert!(dup_slot.validate().is_err());

        let mut bad_anchor = base.clone();
        bad_anchor.decorations.push(ThemeDecoration {
            id: "d1".into(),
            image: "assets/a.png".into(),
            anchor: "center_floating".into(),
            width: 50.0,
            height: 50.0,
            offset_x: 0.0,
            offset_y: 0.0,
            opacity: 1.0,
        });
        assert!(bad_anchor.validate().is_err());

        // 4. Archive validations: missing asset, fake image, absolute path, unsafe SVG <script>
        let tmp = std::env::temp_dir().join(format!(
            "llime_theme_sec_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let user_dir = tmp.join("user_themes");
        std::fs::create_dir_all(&tmp).unwrap();

        let make_zip = |name: &str, theme: &ThemeDefinition, extra: &[(&str, &[u8])]| -> PathBuf {
            let p = tmp.join(name);
            let f = std::fs::File::create(&p).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opt = SimpleFileOptions::default();
            z.start_file("theme.json", opt).unwrap();
            z.write_all(serde_json::to_string_pretty(theme).unwrap().as_bytes())
                .unwrap();
            for (k, v) in extra {
                z.start_file(*k, opt).unwrap();
                z.write_all(v).unwrap();
            }
            z.finish().unwrap();
            p
        };

        let mut reg = ThemeRegistry::with_builtins();

        // Missing asset in archive
        let mut t_missing = base.clone();
        t_missing.meta.id = "t-missing".into();
        t_missing.decorations.push(ThemeDecoration {
            id: "m".into(),
            image: "assets/missing.png".into(),
            anchor: "top_right".into(),
            width: 48.0,
            height: 48.0,
            offset_x: 0.0,
            offset_y: 0.0,
            opacity: 1.0,
        });
        let z_missing = make_zip("missing.lltheme", &t_missing, &[]);
        assert!(reg.import_from_archive(&z_missing, &user_dir).is_err());

        // Fake image (plain text disguised as .png)
        let z_fake = make_zip("fake.lltheme", &t_missing, &[("assets/missing.png", b"not a png")]);
        assert!(reg.import_from_archive(&z_fake, &user_dir).is_err());

        // Absolute path reference rejected
        let mut t_abs = base.clone();
        t_abs.meta.id = "t-abs".into();
        t_abs.decorations.push(ThemeDecoration {
            id: "m".into(),
            image: "/etc/passwd".into(),
            anchor: "top_right".into(),
            width: 48.0,
            height: 48.0,
            offset_x: 0.0,
            offset_y: 0.0,
            opacity: 1.0,
        });
        let z_abs = make_zip("abs.lltheme", &t_abs, &[]);
        assert!(reg.import_from_archive(&z_abs, &user_dir).is_err());

        // Unsafe SVG containing <script> rejected
        let mut t_svg = base.clone();
        t_svg.meta.id = "t-svg".into();
        t_svg.decorations.push(ThemeDecoration {
            id: "m".into(),
            image: "assets/evil.svg".into(),
            anchor: "top_right".into(),
            width: 48.0,
            height: 48.0,
            offset_x: 0.0,
            offset_y: 0.0,
            opacity: 1.0,
        });
        let z_svg = make_zip(
            "evil_svg.lltheme",
            &t_svg,
            &[("assets/evil.svg", b"<svg><script>alert(1)</script></svg>")],
        );
        assert!(reg.import_from_archive(&z_svg, &user_dir).is_err());

        // Real packaged `themes/sakura-anime.lltheme` passes ALL strict validations!
        let real_pkg = Path::new("../../themes/sakura-anime.lltheme");
        if real_pkg.is_file() {
            let meta = reg.import_from_archive(real_pkg, &user_dir).unwrap();
            assert_eq!(meta.id, "sakura-anime");
            assert!(user_dir.join("sakura-anime/assets/anime_mascot.png").is_file());
            assert!(user_dir.join("sakura-anime/assets/sakura_blossom.svg").is_file());
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
