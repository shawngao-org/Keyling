use llime_engine::{FuzzyPinyinConfig, PinyinScheme};
use llime_storage::dict_sync::{
    MultiSourceSyncConfig, DEFAULT_CEDICT_URL, DEFAULT_GOOGLE_PINYIN_URL,
    DEFAULT_PHRASE_PINYIN_URL, DEFAULT_WANXIANG_NIGHTLY_URL, DEFAULT_ZHWIKI_RELEASES_API_URL,
};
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

fn default_wanxiang_url() -> String {
    DEFAULT_WANXIANG_NIGHTLY_URL.to_string()
}

fn default_zhwiki_url() -> String {
    DEFAULT_ZHWIKI_RELEASES_API_URL.to_string()
}

fn default_phrase_pinyin_url() -> String {
    DEFAULT_PHRASE_PINYIN_URL.to_string()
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
    /// Enable mixed English word completions & smart case recognition in Chinese mode (default ON).
    #[serde(default = "default_true")]
    pub enable_chinese_mixed_english: bool,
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
    /// Enable daily-updated Rime Wanxiang Simplified Chinese lexicon sync (CC-BY-4.0, default ON).
    #[serde(default = "default_true")]
    pub dict_sync_wanxiang_enabled: bool,
    /// Enable Chinese Wiktionary & live web-slang lexicon sync (`fcitx5-pinyin-zhwiki`, default ON).
    #[serde(default = "default_true")]
    pub dict_sync_zhwiki_enabled: bool,
    /// Enable MIT `mozillazg/phrase-pinyin-data` phrase lexicon sync (default ON).
    #[serde(default = "default_true")]
    pub dict_sync_phrase_pinyin_enabled: bool,
    /// Rime Wanxiang rolling nightly release zip URL.
    #[serde(default = "default_wanxiang_url")]
    pub dict_wanxiang_source_url: String,
    /// `fcitx5-pinyin-zhwiki` GitHub Releases latest API URL.
    #[serde(default = "default_zhwiki_url")]
    pub dict_zhwiki_source_url: String,
    /// `mozillazg/phrase-pinyin-data` raw file URL.
    #[serde(default = "default_phrase_pinyin_url")]
    pub dict_phrase_pinyin_source_url: String,
    /// User-subscribed custom dictionary URLs (`.dict.yaml`, `.tsv`, `.txt`, `.gz`, `.zip`).
    #[serde(default)]
    pub dict_custom_source_urls: Vec<String>,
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
            enable_chinese_mixed_english: true,
            shortcuts: ShortcutConfig::default(),
            dict_auto_sync_enabled: true,
            dict_sync_interval_hours: 168,
            dict_last_sync_secs: 0,
            dict_google_source_url: DEFAULT_GOOGLE_PINYIN_URL.to_string(),
            dict_cedict_source_url: DEFAULT_CEDICT_URL.to_string(),
            dict_sync_wanxiang_enabled: true,
            dict_sync_zhwiki_enabled: true,
            dict_sync_phrase_pinyin_enabled: true,
            dict_wanxiang_source_url: DEFAULT_WANXIANG_NIGHTLY_URL.to_string(),
            dict_zhwiki_source_url: DEFAULT_ZHWIKI_RELEASES_API_URL.to_string(),
            dict_phrase_pinyin_source_url: DEFAULT_PHRASE_PINYIN_URL.to_string(),
            dict_custom_source_urls: Vec::new(),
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
                cfg.normalize_dict_source_urls();
                if !cfg.enable_english_mode {
                    cfg.input_mode = InputMode::Chinese;
                }
                return cfg;
            }
        }
        Self::default()
    }

    pub fn normalize_dict_source_urls(&mut self) {
        if self.dict_google_source_url.trim().is_empty() {
            self.dict_google_source_url = DEFAULT_GOOGLE_PINYIN_URL.to_string();
        }
        if self.dict_cedict_source_url.trim().is_empty() {
            self.dict_cedict_source_url = DEFAULT_CEDICT_URL.to_string();
        }
        if self.dict_wanxiang_source_url.trim().is_empty() {
            self.dict_wanxiang_source_url = DEFAULT_WANXIANG_NIGHTLY_URL.to_string();
        }
        if self.dict_zhwiki_source_url.trim().is_empty() {
            self.dict_zhwiki_source_url = DEFAULT_ZHWIKI_RELEASES_API_URL.to_string();
        }
        if self.dict_phrase_pinyin_source_url.trim().is_empty() {
            self.dict_phrase_pinyin_source_url = DEFAULT_PHRASE_PINYIN_URL.to_string();
        }
        self.dict_custom_source_urls = self
            .dict_custom_source_urls
            .iter()
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty())
            .collect();
    }

    pub fn multi_source_sync_config(&self) -> MultiSourceSyncConfig {
        let pick = |val: &str, fallback: &str| -> String {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                fallback.to_string()
            } else {
                trimmed.to_string()
            }
        };
        MultiSourceSyncConfig {
            google_url: pick(&self.dict_google_source_url, DEFAULT_GOOGLE_PINYIN_URL),
            cedict_url: pick(&self.dict_cedict_source_url, DEFAULT_CEDICT_URL),
            enable_wanxiang_nightly: self.dict_sync_wanxiang_enabled,
            wanxiang_url: pick(&self.dict_wanxiang_source_url, DEFAULT_WANXIANG_NIGHTLY_URL),
            enable_zhwiki_slang: self.dict_sync_zhwiki_enabled,
            zhwiki_api_url: pick(
                &self.dict_zhwiki_source_url,
                DEFAULT_ZHWIKI_RELEASES_API_URL,
            ),
            enable_phrase_pinyin: self.dict_sync_phrase_pinyin_enabled,
            phrase_pinyin_url: pick(
                &self.dict_phrase_pinyin_source_url,
                DEFAULT_PHRASE_PINYIN_URL,
            ),
            custom_dict_urls: self
                .dict_custom_source_urls
                .iter()
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty())
                .collect(),
        }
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
        assert!(cfg.enable_chinese_mixed_english);

        // Legacy JSON without `ui_language` field must seamlessly default to "system"
        let mut val = serde_json::to_value(&cfg).unwrap();
        val.as_object_mut().unwrap().remove("ui_language");
        let parsed: AppConfig = serde_json::from_value(val).unwrap();
        assert_eq!(parsed.ui_language, "system");

        let mut en_cfg = cfg.clone();
        en_cfg.ui_language = "en".to_string();
        en_cfg.enable_bergamot_offline = true;
        en_cfg.enable_chinese_mixed_english = false;
        let json = serde_json::to_string(&en_cfg).unwrap();
        let roundtrip: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip.ui_language, "en");
        assert!(roundtrip.enable_bergamot_offline);
        assert!(!roundtrip.enable_chinese_mixed_english);

        // Legacy JSON without `enable_bergamot_offline`, `enable_chinese_mixed_english`, or update fields defaults safely
        let mut val2 = serde_json::to_value(&en_cfg).unwrap();
        val2.as_object_mut().unwrap().remove("enable_bergamot_offline");
        val2.as_object_mut().unwrap().remove("enable_english_mode");
        val2.as_object_mut()
            .unwrap()
            .remove("enable_chinese_mixed_english");
        val2.as_object_mut().unwrap().remove("auto_check_updates");
        val2.as_object_mut().unwrap().remove("update_suppress_popups");
        val2.as_object_mut()
            .unwrap()
            .remove("dict_sync_wanxiang_enabled");
        val2.as_object_mut()
            .unwrap()
            .remove("dict_sync_zhwiki_enabled");
        val2.as_object_mut()
            .unwrap()
            .remove("dict_sync_phrase_pinyin_enabled");
        val2.as_object_mut()
            .unwrap()
            .remove("dict_custom_source_urls");
        let parsed2: AppConfig = serde_json::from_value(val2).unwrap();
        assert!(!parsed2.enable_bergamot_offline);
        assert!(parsed2.enable_english_mode);
        assert!(parsed2.enable_chinese_mixed_english);
        assert!(parsed2.auto_check_updates);
        assert!(!parsed2.update_suppress_popups);
        assert!(parsed2.dict_sync_wanxiang_enabled);
        assert!(parsed2.dict_sync_zhwiki_enabled);
        assert!(parsed2.dict_sync_phrase_pinyin_enabled);
        assert!(parsed2.dict_custom_source_urls.is_empty());
    }

    #[test]
    fn legacy_fuzzy_pinyin_config_json_deserializes_and_new_31_rules_plus_custom_roundtrip() {
        use llime_engine::{parse_custom_fuzzy_rules_text, FuzzyRuleScope};

        let base_cfg = AppConfig::default();
        let mut legacy_val = serde_json::to_value(&base_cfg).unwrap();
        // Simulate legacy 12-field `fuzzy_pinyin` JSON object from older Keyling releases
        legacy_val["fuzzy_pinyin"] = serde_json::json!({
            "enabled": true,
            "z_zh": true,
            "c_ch": true,
            "s_sh": true,
            "l_n": false,
            "f_h": true,
            "r_l": false,
            "an_ang": true,
            "en_eng": true,
            "in_ing": true,
            "ian_iang": false,
            "uan_uang": false
        });

        let loaded: AppConfig = serde_json::from_value(legacy_val).unwrap();
        assert!(loaded.fuzzy_pinyin.enabled);
        assert!(loaded.fuzzy_pinyin.z_zh);
        assert!(!loaded.fuzzy_pinyin.l_n);
        assert!(loaded.fuzzy_pinyin.f_h);
        // All 20 newly added built-in rules default to false and custom_rules defaults to empty
        assert!(!loaded.fuzzy_pinyin.r_y);
        assert!(!loaded.fuzzy_pinyin.g_k);
        assert!(!loaded.fuzzy_pinyin.b_p);
        assert!(!loaded.fuzzy_pinyin.d_t);
        assert!(!loaded.fuzzy_pinyin.j_z);
        assert!(!loaded.fuzzy_pinyin.q_c);
        assert!(!loaded.fuzzy_pinyin.x_s);
        assert!(!loaded.fuzzy_pinyin.eng_ong);
        assert!(!loaded.fuzzy_pinyin.un_ong);
        assert!(!loaded.fuzzy_pinyin.in_en);
        assert!(!loaded.fuzzy_pinyin.uo_o);
        assert!(!loaded.fuzzy_pinyin.ai_ei);
        assert!(!loaded.fuzzy_pinyin.ao_ou);
        assert!(!loaded.fuzzy_pinyin.iong_un);
        assert!(!loaded.fuzzy_pinyin.wang_huang);
        assert!(!loaded.fuzzy_pinyin.fei_hui);
        assert!(!loaded.fuzzy_pinyin.fu_hu);
        assert!(!loaded.fuzzy_pinyin.fen_hun);
        assert!(!loaded.fuzzy_pinyin.fa_hua);
        assert!(!loaded.fuzzy_pinyin.feng_hong);
        assert!(loaded.fuzzy_pinyin.custom_rules.is_empty());

        // Round-trip with new dialect toggles and custom rules
        let mut updated = loaded;
        updated.fuzzy_pinyin.eng_ong = true;
        updated.fuzzy_pinyin.uo_o = true;
        updated.fuzzy_pinyin.wang_huang = true;
        updated.fuzzy_pinyin.custom_rules =
            parse_custom_fuzzy_rules_text("^k>q # custom initial\nfong->feng");
        let json = serde_json::to_string_pretty(&updated).unwrap();
        assert!(json.contains("\"scope\": \"initial\""));
        assert!(json.contains("\"scope\": \"auto\""));
        let roundtrip: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip.fuzzy_pinyin, updated.fuzzy_pinyin);
        assert_eq!(
            roundtrip.fuzzy_pinyin.custom_rules[0].scope,
            FuzzyRuleScope::Initial
        );
    }
}
