use llime_engine::{FuzzyPinyinConfig, PinyinScheme};
use llime_storage::dict_sync::{DEFAULT_CEDICT_URL, DEFAULT_GOOGLE_PINYIN_URL};
use llime_theme::CandidateOrientation;
use llime_translate::TranslationMode;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InputMode {
    Chinese,
    English,
}

impl Default for InputMode {
    fn default() -> Self {
        Self::Chinese
    }
}

fn default_open_clipboard() -> String {
    "Ctrl+Shift+V".to_string()
}

fn default_clipboard_max_items() -> usize {
    50
}

fn default_candidates_per_page() -> usize {
    6
}

/// Fully user-customizable shortcut bindings.
/// Format examples: "Shift", "CapsLock", "Ctrl+Space", "Tab", "Shift+Tab", "Ctrl+T", "Ctrl+.", "Ctrl+Shift+V"
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShortcutConfig {
    pub switch_language: String,
    pub toggle_target_language: String,
    pub toggle_vocab_bookmark: String,
    pub toggle_translation_mode: String,
    pub toggle_expand_candidates: String,
    pub toggle_punctuation: String,
    #[serde(default = "default_open_clipboard")]
    pub open_clipboard: String,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            switch_language: "Shift".to_string(),
            toggle_target_language: "Tab".to_string(),
            toggle_vocab_bookmark: "Shift+Tab".to_string(),
            toggle_translation_mode: "Ctrl+T".to_string(),
            toggle_expand_candidates: "`".to_string(),
            toggle_punctuation: "Ctrl+.".to_string(),
            open_clipboard: default_open_clipboard(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_sync_interval_hours() -> u64 {
    168 // 7 days
}

fn default_google_url() -> String {
    DEFAULT_GOOGLE_PINYIN_URL.to_string()
}

fn default_cedict_url() -> String {
    DEFAULT_CEDICT_URL.to_string()
}

fn default_english_target_lang() -> String {
    "zh-CN".to_string()
}

fn default_ui_language() -> String {
    "system".to_string()
}

/// Persistent application configuration matching all user requirements & defaults.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Interface language for Preferences and IMK menu ("system" | "zh-Hans" | "en" | "ja").
    #[serde(default = "default_ui_language")]
    pub ui_language: String,
    pub input_mode: InputMode,
    /// Enable built-in English input mode & ZH/EN mode-switch shortcut listening (default ON).
    /// When OFF, Keyling stays strictly in Chinese mode and stops listening to the switch shortcut
    /// (useful on macOS versions where the built-in ABC input source cannot be removed).
    #[serde(default = "default_true")]
    pub enable_english_mode: bool,
    /// Target learning/translation language when typing Chinese (e.g. "en", "ja", "ko", "fr", "de", "es", "none").
    pub learning_target_lang: String,
    /// Target translation language when typing English (e.g. "zh-CN", "ja", "ko", "fr", "de", "es", "none").
    #[serde(default = "default_english_target_lang")]
    pub english_target_lang: String,
    /// Enable candidate completions, typo correction & bilingual translation in English mode (default ON).
    #[serde(default = "default_true")]
    pub enable_english_candidates: bool,
    /// Learning Feature 1: Bilingual live input/translation (default ON).
    pub enable_bilingual_input: bool,
    /// Learning Feature 2: Persistent auxiliary learning info card (default OFF).
    pub enable_aux_learning_info: bool,
    /// Learning Feature 3: Auto-record vocabulary book & review features (default OFF).
    pub enable_vocab_book: bool,
    /// Learning Feature 4: AI expression polishing & grammar correction (default OFF).
    pub enable_ai_polish_grammar: bool,
    /// Default Traditional translation mode; switchable to AI mode.
    pub translation_mode: TranslationMode,
    /// Network connectivity switch (default ON; turning OFF enforces pure local offline mode).
    pub network_enabled: bool,
    /// Enable Mozilla Bergamot on-device WASM neural translation (works offline on macOS 13-26, default OFF until enabled).
    #[serde(default)]
    pub enable_bergamot_offline: bool,
    /// Auto-pair brackets/quotes across all languages (default ON).
    pub auto_pair_enabled: bool,
    /// Map ASCII punctuation to Chinese full-width punctuation in Chinese mode (default ON).
    pub chinese_full_width_punctuation: bool,
    /// Candidate layout orientation (Horizontal or Vertical).
    pub candidate_orientation: CandidateOrientation,
    /// Number of candidates displayed per page in normal (non-expanded) mode (3..=9, default 6).
    #[serde(default = "default_candidates_per_page")]
    pub candidates_per_page: usize,
    /// Allow macOS-native-style expandable candidate grid (default ON).
    pub expandable_candidates_enabled: bool,
    /// Active theme ID from `llime-theme`.
    pub active_theme_id: String,
    /// Fuzzy Pinyin rules.
    pub fuzzy_pinyin: FuzzyPinyinConfig,
    /// Active Simplified Chinese Pinyin scheme (FullPinyin / Xiaohe / Microsoft / Ziranma / Sogou / ZhinengAbc).
    #[serde(default)]
    pub pinyin_scheme: PinyinScheme,
    /// Enable Jianpin (initialism) and Mixed Full+Jianpin matching (default ON).
    #[serde(default = "default_true")]
    pub jianpin_enabled: bool,
    /// Customizable shortcut bindings.
    pub shortcuts: ShortcutConfig,
    /// Enable scheduled background sync of Google AOSP Pinyin + CC-CEDICT dictionaries.
    #[serde(default = "default_true")]
    pub dict_auto_sync_enabled: bool,
    /// Sync interval in hours (default 168h = 7 days).
    #[serde(default = "default_sync_interval_hours")]
    pub dict_sync_interval_hours: u64,
    /// Unix timestamp of last successful official dictionary sync.
    #[serde(default)]
    pub dict_last_sync_secs: u64,
    /// Official Google AOSP PinyinIME rawdict URL.
    #[serde(default = "default_google_url")]
    pub dict_google_source_url: String,
    /// Official MDBG CC-CEDICT bilingual dictionary URL.
    #[serde(default = "default_cedict_url")]
    pub dict_cedict_source_url: String,
    /// Enable Win+V-style clipboard history recording (default ON).
    #[serde(default = "default_true")]
    pub clipboard_history_enabled: bool,
    /// Maximum number of unpinned clipboard entries to retain (default 50).
    #[serde(default = "default_clipboard_max_items")]
    pub clipboard_max_items: usize,
    /// Automatically check GitHub Releases for new Keyling versions (default ON).
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    /// Suppress automatic update popup prompts ("不再提示"); Preferences always shows available updates.
    #[serde(default)]
    pub update_suppress_popups: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            ui_language: default_ui_language(),
            input_mode: InputMode::Chinese,
            enable_english_mode: true,
            learning_target_lang: "en".to_string(),
            english_target_lang: "zh-CN".to_string(),
            enable_english_candidates: true,
            enable_bilingual_input: true,
            enable_aux_learning_info: false,
            enable_vocab_book: false,
            enable_ai_polish_grammar: false,
            translation_mode: TranslationMode::Traditional,
            network_enabled: true,
            enable_bergamot_offline: false,
            auto_pair_enabled: true,
            chinese_full_width_punctuation: true,
            candidate_orientation: CandidateOrientation::Horizontal,
            candidates_per_page: default_candidates_per_page(),
            expandable_candidates_enabled: true,
            active_theme_id: "default".to_string(),
            fuzzy_pinyin: FuzzyPinyinConfig::default(),
            pinyin_scheme: PinyinScheme::FullPinyin,
            jianpin_enabled: true,
            shortcuts: ShortcutConfig::default(),
            dict_auto_sync_enabled: true,
            dict_sync_interval_hours: 168,
            dict_last_sync_secs: 0,
            dict_google_source_url: DEFAULT_GOOGLE_PINYIN_URL.to_string(),
            dict_cedict_source_url: DEFAULT_CEDICT_URL.to_string(),
            clipboard_history_enabled: true,
            clipboard_max_items: default_clipboard_max_items(),
            auto_check_updates: true,
            update_suppress_popups: false,
        }
    }
}

impl AppConfig {
    pub fn default_config_path() -> PathBuf {
        let base = dirs::config_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let target = base.join("Keyling").join("config.json");
        if !target.exists() {
            let legacy = base.join("learn-language-ime").join("config.json");
            if legacy.exists() {
                if let Some(parent) = target.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::copy(&legacy, &target);
            }
        }
        target
    }

    pub fn load_or_default(path: &Path) -> Self {
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(mut cfg) = serde_json::from_str::<Self>(&text) {
                cfg.candidates_per_page = cfg.candidates_per_page.clamp(3, 9);
                if !cfg.enable_english_mode {
                    cfg.input_mode = InputMode::Chinese;
                }
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(path, json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_language_defaults_to_system_and_persists() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.ui_language, "system");

        // Legacy JSON without `ui_language` field must seamlessly default to "system"
        let mut val = serde_json::to_value(&cfg).unwrap();
        val.as_object_mut().unwrap().remove("ui_language");
        let parsed: AppConfig = serde_json::from_value(val).unwrap();
        assert_eq!(parsed.ui_language, "system");

        let mut en_cfg = cfg.clone();
        en_cfg.ui_language = "en".to_string();
        en_cfg.enable_bergamot_offline = true;
        let json = serde_json::to_string(&en_cfg).unwrap();
        let roundtrip: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip.ui_language, "en");
        assert!(roundtrip.enable_bergamot_offline);

        // Legacy JSON without `enable_bergamot_offline` or update fields defaults safely
        let mut val2 = serde_json::to_value(&en_cfg).unwrap();
        val2.as_object_mut().unwrap().remove("enable_bergamot_offline");
        val2.as_object_mut().unwrap().remove("enable_english_mode");
        val2.as_object_mut().unwrap().remove("auto_check_updates");
        val2.as_object_mut().unwrap().remove("update_suppress_popups");
        let parsed2: AppConfig = serde_json::from_value(val2).unwrap();
        assert!(!parsed2.enable_bergamot_offline);
        assert!(parsed2.enable_english_mode);
        assert!(parsed2.auto_check_updates);
        assert!(!parsed2.update_suppress_popups);
    }
}
