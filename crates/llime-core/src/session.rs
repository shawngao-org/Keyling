use crate::config::{AppConfig, InputMode, ShortcutConfig};
use crate::punctuation::{PunctuationAndPairState, PunctuationOutcome};
use llime_engine::{
    chinese_to_pinyin_from_map, Candidate, CandidateKind, DisambiguatedQuery, LanguageEngine,
    PinyinScheme, StaticLexicon,
};
use llime_plugin::PluginManifest;
use llime_storage::dict_sync::{
    default_dicts_dir, resolve_all_dictionary_paths, sync_multi_source_dictionaries,
    MultiSourceSyncConfig,
};
use llime_storage::{
    export_vocab_anki_tsv, export_vocab_csv, AsyncStorage, ClipboardItem, VocabEntry,
};
use llime_theme::{CandidateOrientation, ThemeDefinition, ThemeMeta, ThemeRegistry};
use llime_translate::{TranslationCoordinator, TranslationMode, TranslationResult};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyEvent {
    pub key: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub cmd: bool,
    #[serde(default)]
    pub is_modifier_tap: bool,
}

impl KeyEvent {
    pub fn matches_binding(&self, binding: &str) -> bool {
        let binding = binding.trim();
        if binding.is_empty() {
            return false;
        }
        let has_plus = binding.contains('+');
        let mut req_ctrl = false;
        let mut req_shift = false;
        let mut req_alt = false;
        let mut req_cmd = false;
        let mut req_key: &str = "";

        for part in binding.split('+') {
            let p = part.trim();
            if p.eq_ignore_ascii_case("ctrl") || p.eq_ignore_ascii_case("control") {
                req_ctrl = true;
            } else if has_plus && p.eq_ignore_ascii_case("shift") {
                req_shift = true;
            } else if p.eq_ignore_ascii_case("alt")
                || p.eq_ignore_ascii_case("option")
                || p.eq_ignore_ascii_case("opt")
            {
                req_alt = true;
            } else if p.eq_ignore_ascii_case("cmd")
                || p.eq_ignore_ascii_case("command")
                || p.eq_ignore_ascii_case("meta")
            {
                req_cmd = true;
            } else {
                req_key = p;
            }
        }

        if !has_plus
            && (req_key.eq_ignore_ascii_case("shift") || req_key.eq_ignore_ascii_case("capslock"))
        {
            return self.key.eq_ignore_ascii_case(req_key)
                && (self.is_modifier_tap || req_key.eq_ignore_ascii_case("capslock"))
                && !self.ctrl
                && !self.alt
                && !self.cmd;
        }

        if self.ctrl != req_ctrl
            || self.shift != req_shift
            || self.alt != req_alt
            || self.cmd != req_cmd
        {
            return false;
        }

        self.key.eq_ignore_ascii_case(req_key)
            || (!self.text.is_empty() && self.text.eq_ignore_ascii_case(req_key))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiCandidate {
    pub index: usize,
    pub text: String,
    pub annotation: String,
    pub is_target_language: bool,
    pub is_in_vocab: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiTranslationPreview {
    pub source_word: String,
    pub primary_translation: String,
    pub all_translations: Vec<String>,
    pub ipa: String,
    pub pos: String,
    pub meaning: String,
    pub example: String,
    pub polished: Option<String>,
    pub grammar_note: Option<String>,
    pub provider_id: String,
    pub is_offline_fallback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiSnapshot {
    pub visible: bool,
    pub preedit: String,
    pub display_preedit: String,
    pub preedit_cursor: usize,
    pub display_preedit_cursor: usize,
    pub input_mode: InputMode,
    pub source_lang: String,
    pub translation_mode: TranslationMode,
    pub learning_target_lang: String,
    pub target_language_focused: bool,
    pub expanded: bool,
    pub orientation: CandidateOrientation,
    pub candidates: Vec<UiCandidate>,
    pub all_candidate_count: usize,
    pub selected_index: usize,
    pub page: usize,
    pub page_size: usize,
    pub grid_columns: usize,
    pub total_pages: usize,
    pub translation_preview: Option<UiTranslationPreview>,
    /// One of: "disabled", "ready", "loading", "not_found", "offline_not_found"
    pub translation_status: String,
    pub pinyin_scheme: PinyinScheme,
    pub show_learning_card: bool,
    pub is_current_in_vocab: bool,
    pub network_enabled: bool,
    pub active_theme_id: String,
    pub status_toast: Option<String>,
    pub tab_shortcut_label: String,
    pub vocab_shortcut_label: String,
    /// Normalized Pinyin reading of the currently selected candidate (e.g. `"yue"` vs `"le"` for `乐`).
    #[serde(default)]
    pub selected_candidate_reading: String,
    /// Disambiguated query text for external on-device neural engines (`"音乐"` for `乐 (yue)`, or candidate text).
    #[serde(default)]
    pub selected_translation_query: String,
    /// Source language for `selected_translation_query` (`"zh-CN"` or `"en"`).
    #[serde(default)]
    pub selected_translation_query_lang: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyResponse {
    pub handled: bool,
    pub commit_text: Option<String>,
    pub move_cursor_left: u32,
    pub delete_forward: u32,
    pub snapshot: UiSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictStats {
    pub lexicon_entries: usize,
    pub bilingual_entries: usize,
    #[serde(default)]
    pub bigram_entries: usize,
    pub last_sync_secs: u64,
    pub auto_sync_enabled: bool,
    pub sync_interval_hours: u64,
    pub sync_status_message: String,
}

#[derive(Debug, Clone)]
struct LiveSyncSettings {
    auto_sync_enabled: bool,
    interval_hours: u64,
    last_sync_secs: u64,
    sources: MultiSourceSyncConfig,
}

impl LiveSyncSettings {
    fn from_config(cfg: &AppConfig) -> Self {
        Self {
            auto_sync_enabled: cfg.dict_auto_sync_enabled,
            interval_hours: cfg.dict_sync_interval_hours.max(1),
            last_sync_secs: cfg.dict_last_sync_secs,
            sources: cfg.multi_source_sync_config(),
        }
    }
}

#[derive(Debug, Clone)]
enum AsyncTranslationState {
    Idle,
    Loading {
        source_text: String,
        source_reading: String,
        gen_id: u64,
    },
    Ready {
        result: TranslationResult,
    },
    NotFound {
        source_text: String,
        source_reading: String,
        gen_id: u64,
    },
}

struct PendingAsyncTranslation {
    gen_id: u64,
    source_text: String,
    source_reading: String,
    disambiguated: Option<DisambiguatedQuery>,
    source_lang: String,
    target_lang: String,
    mode: TranslationMode,
    local_fallback: Option<TranslationResult>,
}

pub type AsyncSnapshotCallback = Arc<dyn Fn(UiSnapshot) + Send + Sync>;

/// Main cross-platform IME runtime combining Engine, Async Storage, Themes, Translation,
/// Plugins, and Scheduled Official Dictionary Auto-Sync.
pub struct ImeRuntime {
    pub config: AppConfig,
    config_path: Option<PathBuf>,
    plugin_settings_path: Option<PathBuf>,
    pub engine: LanguageEngine,
    pub storage: AsyncStorage,
    pub themes: ThemeRegistry,
    pub translator: Arc<TranslationCoordinator>,
    tokio_rt: tokio::runtime::Runtime,

    // Active composing session state (pure in-memory)
    preedit: String,
    /// Caret position inside `self.preedit` (0..=self.preedit.len()) for mid-Pinyin editing.
    preedit_cursor: usize,
    source_candidates: Vec<Candidate>,
    selected_source_idx: usize,
    target_language_focused: bool,
    selected_target_idx: usize,
    expanded: bool,
    page: usize,
    prev_committed_word: Option<String>,
    pending_phrase_pinyin: String,
    pending_phrase_text: String,
    punct_state: PunctuationAndPairState,
    vocab_keys: HashSet<(String, String)>,
    clipboard_items: Vec<ClipboardItem>,

    // Async translation state with generation counter to prevent stale updates
    translation_gen: Arc<AtomicU64>,
    async_translation: Arc<Mutex<AsyncTranslationState>>,
    async_callback: Option<AsyncSnapshotCallback>,
    pending_async_task: Option<PendingAsyncTranslation>,

    // Background-loaded / synced lexicon hot-swap slot (ZERO main-thread disk IO!)
    pending_lexicon: Arc<Mutex<Option<(StaticLexicon, Option<u64>)>>>,
    pending_lexicon_ready: Arc<AtomicBool>,
    live_sync_settings: Arc<Mutex<LiveSyncSettings>>,
    sync_status_message: Arc<Mutex<String>>,
    status_toast: Option<String>,
}

impl ImeRuntime {
    /// Production initializer using standard macOS/user config & data directories.
    /// Loads full Google 65k + CC-CEDICT lexicon asynchronously in background and starts
    /// the scheduled official dictionary auto-sync timer.
    pub fn new_default() -> Self {
        let cfg_path = AppConfig::default_config_path();
        let config = AppConfig::load_or_default(&cfg_path);
        let db_path = AsyncStorage::default_db_path();
        let storage = AsyncStorage::open_file(&db_path)
            .unwrap_or_else(|_| AsyncStorage::open_in_memory().expect("in-memory sqlite"));

        let mut themes = ThemeRegistry::with_builtins();
        themes.reload_from_user_dirs();

        let mut plugins = llime_plugin::PluginManager::with_builtins();
        plugins.load_directory(&llime_plugin::PluginManager::default_plugins_dir());
        let plugin_settings_path = llime_plugin::PluginManager::default_settings_path();
        plugins.load_settings_file(&plugin_settings_path);

        let rt = Self::build(
            config,
            Some(cfg_path),
            Some(plugin_settings_path),
            storage,
            themes,
            plugins,
            true,
        );
        rt.spawn_background_lexicon_and_scheduler();
        rt
    }

    /// Isolated in-memory initializer for automated tests & benchmarks (zero filesystem/network IO).
    pub fn new_in_memory(config: AppConfig) -> Self {
        let storage = AsyncStorage::open_in_memory().expect("in-memory sqlite");
        let themes = ThemeRegistry::with_builtins();
        let plugins = llime_plugin::PluginManager::with_builtins();
        Self::build(config, None, None, storage, themes, plugins, false)
    }

    fn build(
        config: AppConfig,
        config_path: Option<PathBuf>,
        plugin_settings_path: Option<PathBuf>,
        storage: AsyncStorage,
        themes: ThemeRegistry,
        plugins: llime_plugin::PluginManager,
        _enable_bg_sync: bool,
    ) -> Self {
        let mut engine = LanguageEngine::with_mock_data();
        let mut vocab_keys = HashSet::new();
        let mut clipboard_items = Vec::new();

        if let Ok(loaded) = storage.load_all() {
            engine.overlay.load_stats(loaded.user_words);
            for (p, n, c) in loaded.learned_bigrams {
                engine.overlay.insert_learned_bigram(p, n, c);
            }
            for v in loaded.vocab_entries {
                vocab_keys.insert((v.source_word, v.target_lang));
            }
            clipboard_items = loaded.clipboard_items;
        }

        let translator = Arc::new(TranslationCoordinator::new(config.network_enabled, plugins));
        let tokio_rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("failed to start tokio background runtime");
        let live_sync_settings = Arc::new(Mutex::new(LiveSyncSettings::from_config(&config)));

        Self {
            config,
            config_path,
            plugin_settings_path,
            engine,
            storage,
            themes,
            translator,
            tokio_rt,
            preedit: String::new(),
            preedit_cursor: 0,
            source_candidates: Vec::new(),
            selected_source_idx: 0,
            target_language_focused: false,
            selected_target_idx: 0,
            expanded: false,
            page: 0,
            prev_committed_word: None,
            pending_phrase_pinyin: String::new(),
            pending_phrase_text: String::new(),
            punct_state: PunctuationAndPairState::default(),
            vocab_keys,
            clipboard_items,
            translation_gen: Arc::new(AtomicU64::new(0)),
            async_translation: Arc::new(Mutex::new(AsyncTranslationState::Idle)),
            async_callback: None,
            pending_async_task: None,
            pending_lexicon: Arc::new(Mutex::new(None)),
            pending_lexicon_ready: Arc::new(AtomicBool::new(false)),
            live_sync_settings,
            sync_status_message: Arc::new(Mutex::new("已就绪".to_string())),
            status_toast: None,
        }
    }

    fn spawn_background_lexicon_and_scheduler(&self) {
        let pending = Arc::clone(&self.pending_lexicon);
        let pending_ready = Arc::clone(&self.pending_lexicon_ready);
        let status_msg = Arc::clone(&self.sync_status_message);
        let translator = Arc::clone(&self.translator);
        let live_settings = Arc::clone(&self.live_sync_settings);

        self.tokio_rt.spawn(async move {
            // 1. Immediately hydrate full embedded 360k+ Chinese lexicon + 130k+ bigrams + cached multi-source dicts off-thread
            let paths = resolve_all_dictionary_paths();
            if let Ok(mut s) = status_msg.lock() {
                *s = "正在后台加载现代词库与二元语法模型...".to_string();
            }
            let lex = tokio::task::spawn_blocking(move || {
                StaticLexicon::load_with_all_dicts(
                    paths.google_path.as_deref(),
                    paths.cedict_path.as_deref(),
                    paths.community_path.as_deref(),
                )
            })
            .await;
            if let Ok(loaded_lex) = lex {
                let count = loaded_lex.entries.len();
                let bi_count = loaded_lex.zh_to_en.len();
                let bg_count = loaded_lex.packed_bigrams.len();
                if let Ok(mut slot) = pending.lock() {
                    *slot = Some((loaded_lex, None));
                    pending_ready.store(true, Ordering::Release);
                }
                if let Ok(mut s) = status_msg.lock() {
                    *s = format!(
                        "已加载 {} 拼音词条 · {} 双语词条 · {} 组词搭配",
                        count, bi_count, bg_count
                    );
                }
            }

            // 2. Periodic scheduled multi-source dictionary sync (live-reactive to config edits & network_enabled gate)
            let mut backoff_until_secs: u64 = 0;
            loop {
                let now = now_unix_secs();
                let snapshot_cfg = live_settings.lock().ok().map(|g| g.clone());
                if let Some(cfg_now) = snapshot_cfg {
                    let due_secs = cfg_now
                        .last_sync_secs
                        .saturating_add(cfg_now.interval_hours.max(1) * 3600)
                        .max(backoff_until_secs);
                    if cfg_now.auto_sync_enabled && translator.is_network_enabled() && now >= due_secs
                    {
                        if let Ok(mut s) = status_msg.lock() {
                            *s = "正在定时增量同步多源现代词库与热词...".to_string();
                        }
                        let target_dir = default_dicts_dir();
                        match sync_multi_source_dictionaries(&cfg_now.sources, &target_dir).await {
                            Ok(st) => {
                                let resolved = resolve_all_dictionary_paths();
                                let lex = tokio::task::spawn_blocking(move || {
                                    StaticLexicon::load_with_all_dicts(
                                        resolved.google_path.as_deref(),
                                        resolved.cedict_path.as_deref(),
                                        resolved.community_path.as_deref(),
                                    )
                                })
                                .await;
                                if let Ok(loaded_lex) = lex {
                                    let count = loaded_lex.entries.len();
                                    let bi_count = loaded_lex.zh_to_en.len();
                                    let synced_ts = st.synced_at_secs.max(now_unix_secs());
                                    if let Ok(mut g) = live_settings.lock() {
                                        g.last_sync_secs = synced_ts;
                                    }
                                    if let Ok(mut slot) = pending.lock() {
                                        *slot = Some((loaded_lex, Some(synced_ts)));
                                        pending_ready.store(true, Ordering::Release);
                                    }
                                    if let Ok(mut s) = status_msg.lock() {
                                        *s = format!(
                                            "定时同步完成（{}/{} 源）：{} 词条 · {} 双语词条",
                                            st.updated_sources, st.total_sources, count, bi_count
                                        );
                                    }
                                    backoff_until_secs = 0;
                                }
                            }
                            Err(err) => {
                                if let Ok(mut s) = status_msg.lock() {
                                    *s = format!("词库定时同步暂缓（保留本地词库）：{}", err);
                                }
                                // Retry after 1 hour on transient network failure
                                backoff_until_secs = now.saturating_add(3600);
                            }
                        }
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(900)).await;
            }
        });
    }

    /// Manually trigger a background incremental sync of all enabled open-source & custom dictionary feeds.
    pub fn trigger_dict_sync_now(&self) -> bool {
        if !self.config.network_enabled {
            if let Ok(mut s) = self.sync_status_message.lock() {
                *s = "当前处于纯本地离线模式，请先开启联网开关".to_string();
            }
            return false;
        }
        let pending = Arc::clone(&self.pending_lexicon);
        let pending_ready = Arc::clone(&self.pending_lexicon_ready);
        let status_msg = Arc::clone(&self.sync_status_message);
        let live_settings = Arc::clone(&self.live_sync_settings);
        let sync_cfg = self.config.multi_source_sync_config();

        if let Ok(mut s) = status_msg.lock() {
            *s = "正在增量同步多源现代词库与 CC-CEDICT...".to_string();
        }
        self.tokio_rt.spawn(async move {
            let target_dir = default_dicts_dir();
            match sync_multi_source_dictionaries(&sync_cfg, &target_dir).await {
                Ok(st) => {
                    let resolved = resolve_all_dictionary_paths();
                    let lex = tokio::task::spawn_blocking(move || {
                        StaticLexicon::load_with_all_dicts(
                            resolved.google_path.as_deref(),
                            resolved.cedict_path.as_deref(),
                            resolved.community_path.as_deref(),
                        )
                    })
                    .await;
                    if let Ok(loaded_lex) = lex {
                        let count = loaded_lex.entries.len();
                        let bi_count = loaded_lex.zh_to_en.len();
                        let synced_ts = st.synced_at_secs.max(now_unix_secs());
                        if let Ok(mut g) = live_settings.lock() {
                            g.last_sync_secs = synced_ts;
                        }
                        if let Ok(mut slot) = pending.lock() {
                            *slot = Some((loaded_lex, Some(synced_ts)));
                            pending_ready.store(true, Ordering::Release);
                        }
                        if let Ok(mut s) = status_msg.lock() {
                            *s = format!(
                                "同步完成（{}/{} 源）：{} 词条 · {} 双语词条",
                                st.updated_sources, st.total_sources, count, bi_count
                            );
                        }
                    }
                }
                Err(err) => {
                    if let Ok(mut s) = status_msg.lock() {
                        *s = format!("拉取失败：{}", err);
                    }
                }
            }
        });
        true
    }

    /// Atomically swap in any lexicon freshly loaded or synced on the background thread (O(1), non-blocking).
    fn apply_pending_lexicon_if_ready(&mut self) {
        if !self.pending_lexicon_ready.load(Ordering::Acquire) {
            return;
        }
        if let Ok(mut guard) = self.pending_lexicon.try_lock() {
            if let Some((new_lex, synced_ts)) = guard.take() {
                self.pending_lexicon_ready.store(false, Ordering::Release);
                self.engine.lexicon = new_lex;
                if let Some(ts) = synced_ts {
                    self.config.dict_last_sync_secs = ts;
                    if let Some(ref p) = self.config_path {
                        let _ = self.config.save(p);
                    }
                }
            }
        }
    }

    pub fn dict_stats(&mut self) -> DictStats {
        self.apply_pending_lexicon_if_ready();
        let msg = self
            .sync_status_message
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        DictStats {
            lexicon_entries: self.engine.lexicon.entries.len(),
            bilingual_entries: self.engine.lexicon.zh_to_en.len(),
            bigram_entries: self.engine.lexicon.packed_bigrams.len(),
            last_sync_secs: self.config.dict_last_sync_secs,
            auto_sync_enabled: self.config.dict_auto_sync_enabled,
            sync_interval_hours: self.config.dict_sync_interval_hours,
            sync_status_message: msg,
        }
    }

    pub fn set_async_callback(&mut self, cb: AsyncSnapshotCallback) {
        self.async_callback = Some(cb);
    }

    pub fn clear_pending_auto_pair(&mut self) {
        self.punct_state.clear_pending_pair();
    }

    /// Inject a platform-native on-device offline neural translation (e.g. Apple Translation.framework / Bergamot)
    /// into the reading-isolated cache and refresh the active snapshot if the source word & reading match.
    pub fn inject_external_translation(
        &mut self,
        source_text: &str,
        source_lang: &str,
        target_lang: &str,
        translation: &str,
        provider_id: &str,
    ) -> UiSnapshot {
        let trimmed = translation.trim();
        if !trimmed.is_empty() {
            let active_cand = self
                .source_candidates
                .get(self.selected_source_idx)
                .filter(|c| c.text == source_text);
            let active_reading = active_cand
                .map(|c| StaticLexicon::normalize_reading_key(&c.reading_pinyin))
                .unwrap_or_default();
            let dq = if source_lang.starts_with("zh") {
                Some(self.engine.disambiguate_zh_query(
                    source_text,
                    if active_reading.is_empty() {
                        None
                    } else {
                        Some(active_reading.as_str())
                    },
                ))
            } else {
                None
            };
            let is_chinese_mixed_en = self.config.input_mode == InputMode::Chinese
                && active_cand
                    .map(|c| c.kind == CandidateKind::English)
                    .unwrap_or_else(|| source_lang.starts_with("en"));
            let phonetic = if is_chinese_mixed_en && target_lang.starts_with("zh") {
                let en_ipa = self.engine.english_to_ipa(source_text);
                if !en_ipa.is_empty() {
                    en_ipa
                } else {
                    self.engine.chinese_to_pinyin(trimmed)
                }
            } else if target_lang.starts_with("zh") {
                self.engine.chinese_to_pinyin(trimmed)
            } else if target_lang.starts_with("en") {
                self.engine.english_to_ipa(trimmed)
            } else {
                String::new()
            };
            let pos = dq
                .as_ref()
                .map(|d| d.pos_hint.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "phrase".to_string());
            let meaning = dq
                .as_ref()
                .map(|d| d.meaning_hint.clone())
                .unwrap_or_default();
            let res = TranslationResult {
                source_text: source_text.to_string(),
                source_reading: active_reading,
                source_lang: source_lang.to_string(),
                target_lang: target_lang.to_string(),
                translations: vec![trimmed.to_string()],
                ipa: phonetic,
                pos,
                meaning,
                example: String::new(),
                polished: None,
                grammar_note: None,
                provider_id: provider_id.to_string(),
                mode: self.config.translation_mode,
                from_cache: false,
                is_offline_fallback: !self.config.network_enabled,
            };
            self.translator.insert_cached_translation(res.clone());
            if active_cand.is_some()
                && !(self.config.translation_mode == TranslationMode::Ai && self.config.network_enabled)
            {
                // Bump generation counter only when offline or rescuing a failed online request
                if !self.config.network_enabled {
                    self.translation_gen.fetch_add(1, Ordering::SeqCst);
                }
                if let Ok(mut guard) = self.async_translation.lock() {
                    *guard = AsyncTranslationState::Ready { result: res };
                }
            }
        }
        self.snapshot()
    }

    /// Process a single keystroke completely in memory (< 2ms typical, < 10ms hard budget).
    pub fn handle_key(&mut self, ev: &KeyEvent) -> KeyResponse {
        self.apply_pending_lexicon_if_ready();
        self.status_toast = None;

        // 1. Global shortcuts (always evaluated first, customizable)
        if self.config.enable_english_mode
            && ev.matches_binding(&self.config.shortcuts.switch_language)
        {
            return self.handle_switch_language();
        }
        if ev.matches_binding(&self.config.shortcuts.toggle_translation_mode) {
            self.config.translation_mode = match self.config.translation_mode {
                TranslationMode::Traditional => TranslationMode::Ai,
                TranslationMode::Ai => TranslationMode::Traditional,
            };
            self.status_toast = Some(match (self.config.input_mode, self.config.translation_mode) {
                (InputMode::English, TranslationMode::Traditional) => "Translation: Standard".to_string(),
                (InputMode::English, TranslationMode::Ai) => "Translation: AI".to_string(),
                (InputMode::Chinese, TranslationMode::Traditional) => "翻译模式：传统".to_string(),
                (InputMode::Chinese, TranslationMode::Ai) => "翻译模式：AI".to_string(),
            });
            self.refresh_async_translation_if_needed();
            return self.response(true, None, 0, 0);
        }
        if ev.matches_binding(&self.config.shortcuts.toggle_punctuation) {
            self.config.chinese_full_width_punctuation =
                !self.config.chinese_full_width_punctuation;
            self.status_toast = Some(if self.config.chinese_full_width_punctuation {
                "标点：中文全角".to_string()
            } else {
                "标点：英文半角".to_string()
            });
            return self.response(true, None, 0, 0);
        }

        // 2. Shortcuts & navigation active while composing
        if !self.preedit.is_empty() {
            // Shift+Tab -> Toggle Vocabulary Book bookmark for current word
            if ev.matches_binding(&self.config.shortcuts.toggle_vocab_bookmark) {
                self.toggle_current_vocab_bookmark();
                return self.response(true, None, 0, 0);
            }

            // Tab -> Toggle between source candidates and target learning language candidates
            if ev.matches_binding(&self.config.shortcuts.toggle_target_language) {
                if self.is_learning_active() && self.current_translation_preview().is_some() {
                    self.target_language_focused = !self.target_language_focused;
                    self.selected_target_idx = 0;
                    self.page = 0;
                    return self.response(true, None, 0, 0);
                }
            }

            // Expand/Collapse macOS-native-style candidate grid
            if self.config.expandable_candidates_enabled
                && ev.matches_binding(&self.config.shortcuts.toggle_expand_candidates)
            {
                self.set_expanded(!self.expanded);
                return self.response(true, None, 0, 0);
            }

            match ev.key.as_str() {
                "Escape" => {
                    self.reset_composition();
                    return self.response(true, None, 0, 0);
                }
                "Backspace" => {
                    if self.preedit_cursor > 0 && self.preedit_cursor <= self.preedit.len() {
                        self.preedit.remove(self.preedit_cursor - 1);
                        self.preedit_cursor -= 1;
                    }
                    self.target_language_focused = false;
                    self.selected_target_idx = 0;
                    self.page = 0;
                    if self.preedit.is_empty() {
                        self.reset_composition();
                    } else {
                        self.recompute_candidates();
                    }
                    return self.response(true, None, 0, 0);
                }
                "Space" => {
                    // English whole-sentence mode:
                    // - When target translation is focused (after Tab), Space commits the translation.
                    // - Otherwise, Space inserts a space into the English sentence (or accepts an explicitly
                    //   highlighted completion + space) so users can type & translate full English sentences!
                    if self.config.input_mode == InputMode::English && !self.target_language_focused {
                        if self.selected_source_idx > 0 {
                            if let Some(cand) = self.source_candidates.get(self.selected_source_idx).cloned() {
                                self.preedit = format!("{} ", cand.text);
                                self.preedit_cursor = self.preedit.len();
                            }
                        } else {
                            let pos = self.preedit_cursor.min(self.preedit.len());
                            self.preedit.insert(pos, ' ');
                            self.preedit_cursor = pos + 1;
                        }
                        self.target_language_focused = false;
                        self.selected_target_idx = 0;
                        self.page = 0;
                        self.recompute_candidates();
                        return self.response(true, None, 0, 0);
                    }
                    return self.commit_selected();
                }
                "Return" | "Enter" => {
                    // In English mode (or when target language is focused), Enter confirms the selected candidate!
                    if self.target_language_focused || self.config.input_mode == InputMode::English {
                        return self.commit_selected();
                    }
                    let raw = self.preedit.clone();
                    self.reset_composition();
                    self.prev_committed_word = None;
                    self.punct_state.record_committed(&raw);
                    return self.response(true, Some(raw), 0, 0);
                }
                "Left" => {
                    // When at the first candidate (index 0) or already editing preedit,
                    // move the Pinyin cursor left instead of wrapping to the last candidate!
                    if !self.target_language_focused
                        && (self.selected_source_idx == 0
                            || self.preedit_cursor < self.preedit.len())
                    {
                        self.preedit_cursor = self.preedit_cursor.saturating_sub(1);
                    } else {
                        self.move_selection_clamped(-1);
                    }
                    return self.response(true, None, 0, 0);
                }
                "Right" => {
                    // If editing mid-Pinyin, advance Pinyin cursor right until reaching the end;
                    // once at the end of Pinyin, step right through candidates cleanly.
                    if !self.target_language_focused && self.preedit_cursor < self.preedit.len() {
                        self.preedit_cursor = (self.preedit_cursor + 1).min(self.preedit.len());
                    } else {
                        self.move_selection_clamped(1);
                    }
                    return self.response(true, None, 0, 0);
                }
                "Down" => {
                    if self.expanded {
                        let cols = self.row_columns() as isize;
                        self.move_selection_clamped(cols);
                    } else if self.config.candidate_orientation == CandidateOrientation::Vertical {
                        self.move_selection_clamped(1);
                    } else if self.config.expandable_candidates_enabled
                        && self.active_candidate_total() > self.page_size()
                    {
                        // macOS-native horizontal gesture: press Down Arrow to expand candidate grid!
                        self.set_expanded(true);
                    } else {
                        self.change_page(1);
                    }
                    return self.response(true, None, 0, 0);
                }
                "Up" => {
                    if self.expanded {
                        let cols = self.row_columns();
                        let cur_sel = if self.target_language_focused {
                            self.selected_target_idx
                        } else {
                            self.selected_source_idx
                        };
                        let rel_idx = cur_sel % self.page_size();
                        if self.page == 0
                            && rel_idx < cols
                            && self.config.candidate_orientation == CandidateOrientation::Horizontal
                        {
                            // Press Up Arrow on top row of expanded grid -> collapse back to compact bar
                            self.set_expanded(false);
                        } else {
                            self.move_selection_clamped(-(cols as isize));
                        }
                    } else if self.config.candidate_orientation == CandidateOrientation::Vertical {
                        self.move_selection_clamped(-1);
                    } else {
                        self.change_page(-1);
                    }
                    return self.response(true, None, 0, 0);
                }
                "=" | "]" => {
                    self.change_page(1);
                    return self.response(true, None, 0, 0);
                }
                "-" | "[" => {
                    // In English mode on page 0, `-` types a hyphen (e.g. `well-known`, `:date-fr`)
                    // instead of being a no-op page-up; `[` always pages up.
                    if ev.key == "-"
                        && self.config.input_mode == InputMode::English
                        && !self.target_language_focused
                        && self.page == 0
                    {
                        // fall through to printable character insertion
                    } else {
                        self.change_page(-1);
                        return self.response(true, None, 0, 0);
                    }
                }
                _ => {}
            }

            // Digit selection (1..=9), with natural inline-number support in English sentences (e.g. "I have 2 apples")
            if !ev.ctrl && !ev.alt && !ev.cmd && ev.text.len() == 1 {
                if let Some(ch) = ev.text.chars().next() {
                    if let Some(d) = ch.to_digit(10) {
                        if self.config.input_mode == InputMode::English && !self.target_language_focused {
                            let abs_idx = if (1..=9).contains(&d) {
                                self.resolve_digit_abs_index((d - 1) as usize)
                            } else {
                                None
                            };
                            let prev_char = self.preedit.chars().last();
                            let typing_number_inline = matches!(prev_char, Some(' ') | Some('0'..='9'));
                            if let Some(idx) = abs_idx {
                                if !typing_number_inline && idx < self.source_candidates.len() {
                                    return self.commit_by_page_index((d - 1) as usize);
                                }
                            }
                            let pos = self.preedit_cursor.min(self.preedit.len());
                            self.preedit.insert(pos, ch);
                            self.preedit_cursor = pos + 1;
                            self.page = 0;
                            self.recompute_candidates();
                            return self.response(true, None, 0, 0);
                        } else if (1..=9).contains(&d) {
                            return self.commit_by_page_index((d - 1) as usize);
                        }
                    }
                }
            }
        } else {
            // Not composing: handle Backspace for paired-deletion if auto-pair just inserted
            if ev.key == "Backspace" && !ev.ctrl && !ev.alt && !ev.cmd {
                if let PunctuationOutcome::DeleteAutoPair =
                    self.punct_state.handle_backspace(self.config.auto_pair_enabled)
                {
                    return self.response(false, None, 0, 1);
                }
            }
        }

        if ev.cmd || ev.ctrl || ev.alt || ev.is_modifier_tap {
            return self.response(false, None, 0, 0);
        }

        // 3. Printable character handling
        if let Some(ch) = ev.text.chars().next() {
            if ev.text.chars().count() == 1 {
                // Support Microsoft & Sogou Shuangpin semicolon `;` = `ing` when composing
                let is_shuangpin_semi = ch == ';'
                    && !self.preedit.is_empty()
                    && matches!(
                        self.config.pinyin_scheme,
                        PinyinScheme::Microsoft | PinyinScheme::Sogou
                    );
                if self.config.input_mode == InputMode::Chinese
                    && (ch.is_ascii_alphabetic()
                        || (ch == '\'' && !self.preedit.is_empty())
                        || is_shuangpin_semi)
                {
                    let pos = self.preedit_cursor.min(self.preedit.len());
                    self.preedit.insert(pos, ch);
                    self.preedit_cursor = pos + 1;
                    self.target_language_focused = false;
                    self.selected_target_idx = 0;
                    self.page = 0;
                    self.recompute_candidates();
                    return self.response(true, None, 0, 0);
                }

                // English mode: full-sentence composition, candidate completion, `:emoji` search, typo tolerance & translation!
                if self.config.input_mode == InputMode::English {
                    if self.config.enable_english_candidates
                        && (ch.is_ascii_alphabetic()
                            || (ch == ':' && self.preedit.is_empty())
                            || ((ch == '\'' || ch == '-' || ch == ',' || ch == '_' || (ch == '.' && self.preedit.starts_with(':')))
                                && !self.preedit.is_empty()))
                    {
                        let pos = self.preedit_cursor.min(self.preedit.len());
                        self.preedit.insert(pos, ch);
                        self.preedit_cursor = pos + 1;
                        self.target_language_focused = false;
                        self.selected_target_idx = 0;
                        self.page = 0;
                        self.recompute_candidates();
                        return self.response(true, None, 0, 0);
                    }
                    // Punctuation while composing in English mode: commit selected English word + punctuation
                    if !self.preedit.is_empty() && !ch.is_ascii_alphanumeric() {
                        let committed = self.take_selected_commit_text();
                        let punct_out = self.punct_state.handle_char(
                            ch,
                            false,
                            false,
                            self.config.auto_pair_enabled,
                        );
                        let mut combined = committed.unwrap_or_default();
                        let mut move_left = 0u32;
                        match punct_out {
                            PunctuationOutcome::Insert {
                                text,
                                move_cursor_left,
                            } => {
                                combined.push_str(&text);
                                move_left = move_cursor_left;
                            }
                            PunctuationOutcome::SkipClosing { closing } => {
                                combined.push(closing);
                            }
                            _ => combined.push(ch),
                        }
                        return self.response(true, Some(combined), move_left, 0);
                    }
                    if !ch.is_ascii_alphanumeric() && !ch.is_whitespace() {
                        return self.apply_punctuation_or_pair(ch, false);
                    }
                    self.punct_state.record_committed(&ev.text);
                    return self.response(false, None, 0, 0);
                }

                if !self.preedit.is_empty() && !ch.is_ascii_alphanumeric() {
                    let committed = self.take_selected_commit_text();
                    self.prev_committed_word = None;
                    let punct_out = self.punct_state.handle_char(
                        ch,
                        true,
                        self.config.chinese_full_width_punctuation,
                        self.config.auto_pair_enabled,
                    );
                    let mut combined = committed.unwrap_or_default();
                    let mut move_left = 0u32;
                    match punct_out {
                        PunctuationOutcome::Insert {
                            text,
                            move_cursor_left,
                        } => {
                            combined.push_str(&text);
                            move_left = move_cursor_left;
                        }
                        PunctuationOutcome::SkipClosing { closing } => {
                            combined.push(closing);
                        }
                        _ => combined.push(ch),
                    }
                    return self.response(true, Some(combined), move_left, 0);
                }

                if !ch.is_ascii_alphanumeric() && !ch.is_whitespace() {
                    self.prev_committed_word = None;
                    return self.apply_punctuation_or_pair(ch, true);
                }

                self.punct_state.record_committed(&ev.text);
            }
        }

        self.response(false, None, 0, 0)
    }

    fn apply_punctuation_or_pair(&mut self, ch: char, is_chinese: bool) -> KeyResponse {
        match self.punct_state.handle_char(
            ch,
            is_chinese,
            self.config.chinese_full_width_punctuation,
            self.config.auto_pair_enabled,
        ) {
            PunctuationOutcome::Insert {
                text,
                move_cursor_left,
            } => self.response(true, Some(text), move_cursor_left, 0),
            PunctuationOutcome::SkipClosing { .. } => self.response(true, None, 0, 0),
            PunctuationOutcome::DeleteAutoPair => self.response(false, None, 0, 1),
            PunctuationOutcome::PassThrough => self.response(false, None, 0, 0),
        }
    }

    fn handle_switch_language(&mut self) -> KeyResponse {
        let mut commit_text = None;
        if !self.preedit.is_empty() {
            commit_text = Some(self.preedit.clone());
            self.reset_composition();
        }
        self.config.input_mode = match self.config.input_mode {
            InputMode::Chinese => InputMode::English,
            InputMode::English => InputMode::Chinese,
        };
        self.status_toast = Some(match self.config.input_mode {
            InputMode::Chinese => "中文".to_string(),
            InputMode::English => "EN".to_string(),
        });
        self.response(true, commit_text, 0, 0)
    }

    fn active_source_lang(&self) -> &'static str {
        match self.config.input_mode {
            InputMode::Chinese => "zh-CN",
            InputMode::English => "en",
        }
    }

    fn active_target_lang(&self) -> &str {
        match self.config.input_mode {
            InputMode::Chinese => &self.config.learning_target_lang,
            InputMode::English => &self.config.english_target_lang,
        }
    }

    fn effective_langs_for_candidate(&self, cand: Option<&Candidate>) -> (&'static str, String) {
        if self.config.input_mode == InputMode::Chinese
            && cand.map(|c| c.kind == CandidateKind::English).unwrap_or(false)
        {
            let target = if !self.config.english_target_lang.is_empty()
                && !self.config.english_target_lang.eq_ignore_ascii_case("none")
            {
                self.config.english_target_lang.clone()
            } else if !self.config.learning_target_lang.is_empty()
                && !self.config.learning_target_lang.eq_ignore_ascii_case("none")
                && !self.config.learning_target_lang.eq_ignore_ascii_case("en")
            {
                self.config.learning_target_lang.clone()
            } else if self.config.learning_target_lang.eq_ignore_ascii_case("en") {
                "zh-CN".to_string()
            } else {
                "none".to_string()
            };
            return ("en", target);
        }
        (self.active_source_lang(), self.active_target_lang().to_string())
    }

    fn effective_langs_for_selected(&self) -> (&'static str, String) {
        self.effective_langs_for_candidate(self.source_candidates.get(self.selected_source_idx))
    }

    fn recompute_candidates(&mut self) {
        let now = now_unix_secs();
        let target_lang = self.active_target_lang().to_string();
        let target_opt = if target_lang.is_empty() || target_lang.eq_ignore_ascii_case("none") {
            None
        } else {
            Some(target_lang.as_str())
        };
        self.source_candidates = match self.config.input_mode {
            InputMode::Chinese => self.engine.query_chinese_with_options(
                &self.preedit,
                self.config.pinyin_scheme,
                self.config.jianpin_enabled,
                self.config.enable_chinese_mixed_english,
                &self.config.fuzzy_pinyin,
                self.prev_committed_word.as_deref(),
                target_opt,
                now,
                200,
            ),
            InputMode::English => self
                .engine
                .query_english_with_target(&self.preedit, target_opt, now, 80),
        };
        self.selected_source_idx = 0;
        self.selected_target_idx = 0;
        self.page = 0;
        self.refresh_async_translation_if_needed();
    }

    fn refresh_async_translation_if_needed(&mut self) {
        self.pending_async_task = None;
        let gen_id = self.translation_gen.fetch_add(1, Ordering::SeqCst) + 1;
        if !self.is_learning_active() {
            if let Ok(mut guard) = self.async_translation.lock() {
                *guard = AsyncTranslationState::Idle;
            }
            return;
        }
        let Some(top) = self.source_candidates.get(self.selected_source_idx) else {
            if let Ok(mut guard) = self.async_translation.lock() {
                *guard = AsyncTranslationState::Idle;
            }
            return;
        };
        if matches!(top.kind, CandidateKind::Emoji | CandidateKind::QuickInput(_))
            || !top.text.chars().any(|c| c.is_alphanumeric())
        {
            if let Ok(mut guard) = self.async_translation.lock() {
                *guard = AsyncTranslationState::Idle;
            }
            return;
        }

        let (eff_source, eff_target) = self.effective_langs_for_selected();
        let source_text = top.text.clone();
        let source_reading = StaticLexicon::normalize_reading_key(&top.reading_pinyin);
        let source_lang = eff_source.to_string();
        let target_lang = eff_target;
        let mode = self.config.translation_mode;
        let mut local_fallback = self.translator.translate_local_sync_with_reading(
            &self.engine,
            &source_text,
            if source_reading.is_empty() {
                None
            } else {
                Some(source_reading.as_str())
            },
            &source_lang,
            &target_lang,
            mode,
        );
        if local_fallback.is_none()
            && source_lang == "en"
            && target_lang.eq_ignore_ascii_case("zh-CN")
        {
            if let Some(ref bi) = top.bilingual {
                if !bi.translations.is_empty() {
                    local_fallback = Some(TranslationResult {
                        source_text: source_text.clone(),
                        source_reading: source_reading.clone(),
                        source_lang: source_lang.clone(),
                        target_lang: target_lang.clone(),
                        translations: bi.translations.clone(),
                        ipa: bi.ipa.clone(),
                        pos: bi.pos.clone(),
                        meaning: bi.meaning.clone(),
                        example: bi.example.clone(),
                        polished: None,
                        grammar_note: None,
                        provider_id: "local-dict".to_string(),
                        mode,
                        from_cache: false,
                        is_offline_fallback: !self.config.network_enabled,
                    });
                }
            }
        }

        // If local dictionary/cache already has an instant translation in Traditional mode, done!
        if mode == TranslationMode::Traditional && local_fallback.is_some() {
            if let Ok(mut guard) = self.async_translation.lock() {
                *guard = AsyncTranslationState::Idle;
            }
            return;
        }

        // Offline mode: never dispatch network calls
        if !self.config.network_enabled {
            if let Ok(mut guard) = self.async_translation.lock() {
                *guard = AsyncTranslationState::Idle;
            }
            return;
        }

        let disambiguated = if source_lang.starts_with("zh") {
            Some(self.engine.disambiguate_zh_query(
                &source_text,
                if top.reading_pinyin.is_empty() {
                    None
                } else {
                    Some(top.reading_pinyin.as_str())
                },
            ))
        } else {
            None
        };

        // Mark explicitly as Loading so UI shows deterministic "正在查询翻译..." indicator
        if let Ok(mut guard) = self.async_translation.lock() {
            *guard = AsyncTranslationState::Loading {
                source_text: source_text.clone(),
                source_reading: source_reading.clone(),
                gen_id,
            };
        }

        // Defer spawning until `response()` builds the single `UiSnapshot` so we NEVER build `snapshot()` twice per keystroke!
        self.pending_async_task = Some(PendingAsyncTranslation {
            gen_id,
            source_text,
            source_reading,
            disambiguated,
            source_lang,
            target_lang,
            mode,
            local_fallback,
        });
    }

    fn spawn_pending_async_translation(&mut self, base_snapshot: &UiSnapshot) {
        let Some(pending) = self.pending_async_task.take() else {
            return;
        };
        let translator = Arc::clone(&self.translator);
        let slot = Arc::clone(&self.async_translation);
        let gen_counter = Arc::clone(&self.translation_gen);
        let pinyin_map = Arc::clone(&self.engine.lexicon.zh_to_pinyin);
        let cb = self.async_callback.clone();
        let base_snapshot = base_snapshot.clone();
        let enable_ai_polish = self.config.enable_ai_polish_grammar;
        let is_chinese_mode = self.config.input_mode == InputMode::Chinese;
        let PendingAsyncTranslation {
            gen_id,
            source_text,
            source_reading,
            disambiguated,
            source_lang,
            target_lang,
            mode,
            local_fallback,
        } = pending;
        let is_chinese_mixed_en = is_chinese_mode && source_lang.starts_with("en");

        self.tokio_rt.spawn(async move {
            // 140ms debounce avoids churning background sockets/workers during rapid burst typing (~60-110ms/key)
            // while remaining visually instantaneous the moment the user pauses.
            tokio::time::sleep(std::time::Duration::from_millis(140)).await;
            if gen_counter.load(Ordering::SeqCst) != gen_id {
                return;
            }
            let res_opt = translator
                .translate_with_reading_async(
                    local_fallback,
                    &source_text,
                    &source_reading,
                    disambiguated.as_ref(),
                    &source_lang,
                    &target_lang,
                    mode,
                )
                .await;
            if gen_counter.load(Ordering::SeqCst) != gen_id {
                return;
            }

            let mut snap = base_snapshot;
            if let Some(mut res) = res_opt {
                if !res.translations.is_empty() {
                    if is_chinese_mixed_en && target_lang.starts_with("zh") {
                        let en_ipa = llime_engine::lookup_english_ipa(&source_text);
                        if !en_ipa.is_empty() {
                            res.ipa = en_ipa;
                        } else if res.ipa.is_empty() {
                            res.ipa = chinese_to_pinyin_from_map(&pinyin_map, &res.translations[0]);
                        }
                    } else if res.ipa.is_empty() {
                        if target_lang.starts_with("zh") {
                            res.ipa = chinese_to_pinyin_from_map(&pinyin_map, &res.translations[0]);
                        } else if target_lang.starts_with("en") {
                            res.ipa = llime_engine::lookup_english_ipa_from_translations(&res.translations);
                        }
                    }
                    if let Ok(mut guard) = slot.lock() {
                        *guard = AsyncTranslationState::Ready {
                            result: res.clone(),
                        };
                    }
                    snap.translation_status = "ready".to_string();
                    snap.translation_preview = Some(UiTranslationPreview {
                        source_word: res.source_text.clone(),
                        primary_translation: res.translations[0].clone(),
                        all_translations: res.translations,
                        ipa: res.ipa,
                        pos: res.pos,
                        meaning: res.meaning,
                        example: res.example,
                        polished: if enable_ai_polish { res.polished } else { None },
                        grammar_note: if enable_ai_polish {
                            res.grammar_note
                        } else {
                            None
                        },
                        provider_id: res.provider_id,
                        is_offline_fallback: res.is_offline_fallback,
                    });
                } else {
                    if let Ok(mut guard) = slot.lock() {
                        *guard = AsyncTranslationState::NotFound {
                            source_text: source_text.clone(),
                            source_reading: source_reading.clone(),
                            gen_id,
                        };
                    }
                    snap.translation_status = "not_found".to_string();
                    snap.translation_preview = None;
                }
            } else {
                if let Ok(mut guard) = slot.lock() {
                    *guard = AsyncTranslationState::NotFound {
                        source_text: source_text.clone(),
                        source_reading: source_reading.clone(),
                        gen_id,
                    };
                }
                snap.translation_status = "not_found".to_string();
                snap.translation_preview = None;
            }

            if let Some(callback) = cb {
                callback(snap);
            }
        });
    }

    fn is_learning_active(&self) -> bool {
        let (_, target) = self.effective_langs_for_selected();
        self.config.enable_bilingual_input
            && !target.is_empty()
            && !target.eq_ignore_ascii_case("none")
    }

    /// Resolve current translation preview AND deterministic status string.
    fn resolve_translation(&self) -> (Option<UiTranslationPreview>, String) {
        if !self.is_learning_active() {
            return (None, "disabled".to_string());
        }
        let Some(cand) = self.source_candidates.get(self.selected_source_idx) else {
            return (None, "disabled".to_string());
        };
        if matches!(cand.kind, CandidateKind::Emoji | CandidateKind::QuickInput(_))
            || !cand.text.chars().any(|c| c.is_alphanumeric())
        {
            return (None, "disabled".to_string());
        }

        let (eff_source, eff_target) = self.effective_langs_for_selected();
        let is_chinese_mixed_en =
            self.config.input_mode == InputMode::Chinese && cand.kind == CandidateKind::English;
        let resolve_phonetic = |raw_ipa: &str, translations: &[String]| -> String {
            if is_chinese_mixed_en && eff_target.starts_with("zh") {
                let en_ipa = self.engine.english_to_ipa(&cand.text);
                if !en_ipa.is_empty() {
                    en_ipa
                } else if !raw_ipa.is_empty() {
                    raw_ipa.to_string()
                } else {
                    self.engine.chinese_to_pinyin(&translations[0])
                }
            } else if raw_ipa.is_empty() {
                if eff_target.starts_with("zh") {
                    self.engine.chinese_to_pinyin(&translations[0])
                } else if eff_target.starts_with("en") {
                    llime_engine::lookup_english_ipa_from_translations(translations)
                } else {
                    String::new()
                }
            } else {
                raw_ipa.to_string()
            }
        };

        let cand_reading_norm = StaticLexicon::normalize_reading_key(&cand.reading_pinyin);

        // 1. Check async enriched / loading / not_found state (strictly matched by word, Pinyin reading, and effective lang pair!)
        let cur_gen = self.translation_gen.load(Ordering::SeqCst);
        if let Ok(guard) = self.async_translation.lock() {
            match &*guard {
                AsyncTranslationState::Ready { result, .. }
                    if result.source_text == cand.text
                        && StaticLexicon::normalize_reading_key(&result.source_reading)
                            == cand_reading_norm
                        && result.source_lang.eq_ignore_ascii_case(eff_source)
                        && result.target_lang.eq_ignore_ascii_case(&eff_target)
                        && !result.translations.is_empty() =>
                {
                    let phonetic = resolve_phonetic(&result.ipa, &result.translations);
                    return (
                        Some(UiTranslationPreview {
                            source_word: result.source_text.clone(),
                            primary_translation: result.translations[0].clone(),
                            all_translations: result.translations.clone(),
                            ipa: phonetic,
                            pos: result.pos.clone(),
                            meaning: result.meaning.clone(),
                            example: result.example.clone(),
                            polished: if self.config.enable_ai_polish_grammar {
                                result.polished.clone()
                            } else {
                                None
                            },
                            grammar_note: if self.config.enable_ai_polish_grammar {
                                result.grammar_note.clone()
                            } else {
                                None
                            },
                            provider_id: result.provider_id.clone(),
                            is_offline_fallback: result.is_offline_fallback,
                        }),
                        "ready".to_string(),
                    );
                }
                AsyncTranslationState::Loading {
                    source_text,
                    source_reading,
                    gen_id,
                } if source_text == &cand.text
                    && source_reading == &cand_reading_norm
                    && *gen_id == cur_gen =>
                {
                    return (None, "loading".to_string());
                }
                AsyncTranslationState::NotFound {
                    source_text,
                    source_reading,
                    gen_id,
                } if source_text == &cand.text
                    && source_reading == &cand_reading_norm
                    && *gen_id == cur_gen =>
                {
                    return (None, "not_found".to_string());
                }
                _ => {}
            }
        }

        // 2. Synchronous reading-aware local bilingual/multilingual dictionary lookup (<0.05ms)
        if let Some(tr) = self.translator.translate_local_sync_with_reading(
            &self.engine,
            &cand.text,
            if cand_reading_norm.is_empty() {
                None
            } else {
                Some(cand_reading_norm.as_str())
            },
            eff_source,
            &eff_target,
            self.config.translation_mode,
        ) {
            if !tr.translations.is_empty() {
                let phonetic = resolve_phonetic(&tr.ipa, &tr.translations);
                return (
                    Some(UiTranslationPreview {
                        source_word: tr.source_text,
                        primary_translation: tr.translations[0].clone(),
                        all_translations: tr.translations,
                        ipa: phonetic,
                        pos: tr.pos,
                        meaning: tr.meaning,
                        example: tr.example,
                        polished: None,
                        grammar_note: None,
                        provider_id: tr.provider_id,
                        is_offline_fallback: tr.is_offline_fallback,
                    }),
                    "ready".to_string(),
                );
            }
        }

        // 3. Pre-attached `en_to_zh` bilingual info on English candidates (ONLY when target is `zh-CN` or `zh-TW`)
        if eff_source == "en" {
            let norm_tgt = StaticLexicon::normalize_target_lang(&eff_target);
            if norm_tgt == "zh-cn" || norm_tgt == "zh-tw" {
                let bi_opt = if norm_tgt == "zh-tw" {
                    self.engine
                        .lookup_bilingual(&cand.text, "en", &eff_target)
                        .or_else(|| {
                            cand.bilingual.as_ref().map(|b| {
                                let mut cloned = b.clone();
                                cloned.translations = cloned
                                    .translations
                                    .iter()
                                    .map(|s| self.engine.lexicon.to_traditional_chinese(s))
                                    .collect();
                                if !cloned.meaning.is_empty() {
                                    cloned.meaning =
                                        self.engine.lexicon.to_traditional_chinese(&cloned.meaning);
                                }
                                cloned
                            })
                        })
                } else {
                    cand.bilingual.clone()
                };
                if let Some(bi) = bi_opt.filter(|b| !b.translations.is_empty()) {
                    let phonetic = resolve_phonetic(&bi.ipa, &bi.translations);
                    return (
                        Some(UiTranslationPreview {
                            source_word: cand.text.clone(),
                            primary_translation: bi.translations[0].clone(),
                            all_translations: bi.translations,
                            ipa: phonetic,
                            pos: bi.pos,
                            meaning: bi.meaning,
                            example: bi.example,
                            polished: None,
                            grammar_note: None,
                            provider_id: "local-dict".to_string(),
                            is_offline_fallback: !self.config.network_enabled,
                        }),
                        "ready".to_string(),
                    );
                }
            }
        }

        if self.config.network_enabled {
            (None, "not_found".to_string())
        } else {
            (None, "offline_not_found".to_string())
        }
    }

    fn current_translation_preview(&self) -> Option<UiTranslationPreview> {
        self.resolve_translation().0
    }

    fn toggle_current_vocab_bookmark(&mut self) {
        let is_en = self.config.input_mode == InputMode::English;
        let Some(preview) = self.current_translation_preview() else {
            self.status_toast = Some(if is_en {
                "No translation to save".to_string()
            } else {
                "当前词条暂无可收藏释义".to_string()
            });
            return;
        };
        let (eff_source, target_lang) = self.effective_langs_for_selected();
        let source_lang = eff_source.to_string();
        let key = (preview.source_word.clone(), target_lang.clone());

        if self.vocab_keys.contains(&key) {
            self.vocab_keys.remove(&key);
            self.storage
                .delete_vocab_async(preview.source_word, target_lang);
            self.status_toast = Some(if is_en {
                "Removed from Vocabulary ☆".to_string()
            } else {
                "已从生词本移除 ☆".to_string()
            });
        } else {
            let target_word = if self.target_language_focused {
                preview
                    .all_translations
                    .get(self.selected_target_idx)
                    .cloned()
                    .unwrap_or_else(|| preview.primary_translation.clone())
            } else {
                preview.primary_translation.clone()
            };
            self.vocab_keys.insert(key);
            self.storage.upsert_vocab_async(VocabEntry {
                source_word: preview.source_word,
                target_word,
                source_lang,
                target_lang,
                ipa: preview.ipa,
                pos: preview.pos,
                meaning: preview.meaning,
                example: preview.example,
                added_at_secs: now_unix_secs(),
                review_count: 0,
            });
            self.status_toast = Some(if is_en {
                "Saved to Vocabulary ★".to_string()
            } else {
                "已加入生词本 ★".to_string()
            });
        }
    }

    /// Clamped candidate selection movement (never silently wraps from index 0 to the end).
    fn move_selection_clamped(&mut self, delta: isize) {
        let total = self.active_candidate_total();
        if total == 0 {
            return;
        }
        let max_idx = (total - 1) as isize;
        let page_size = self.page_size();
        if self.target_language_focused {
            let next = (self.selected_target_idx as isize + delta).clamp(0, max_idx) as usize;
            self.selected_target_idx = next;
            self.page = next / page_size;
        } else {
            let next = (self.selected_source_idx as isize + delta).clamp(0, max_idx) as usize;
            if next != self.selected_source_idx {
                self.selected_source_idx = next;
                self.page = next / page_size;
                self.refresh_async_translation_if_needed();
            }
        }
    }

    fn change_page(&mut self, delta: isize) {
        let total = self.active_candidate_total();
        if total == 0 {
            return;
        }
        let page_size = self.page_size();
        let total_pages = total.div_ceil(page_size);
        let next_page = (self.page as isize + delta).clamp(0, (total_pages as isize) - 1) as usize;
        self.page = next_page;
        let first_on_page = next_page * page_size;
        if self.target_language_focused {
            self.selected_target_idx = first_on_page.min(total - 1);
        } else {
            self.selected_source_idx = first_on_page.min(total - 1);
            self.refresh_async_translation_if_needed();
        }
    }

    fn commit_selected(&mut self) -> KeyResponse {
        let committed = self.take_selected_commit_text();
        self.response(true, committed, 0, 0)
    }

    fn resolve_digit_abs_index(&self, zero_based_digit: usize) -> Option<usize> {
        let row_cols = self.row_columns();
        if zero_based_digit >= row_cols {
            return None;
        }
        let page_start = self.page * self.page_size();
        if self.expanded {
            let cur_abs = if self.target_language_focused {
                self.selected_target_idx
            } else {
                self.selected_source_idx
            };
            let active_row = cur_abs.saturating_sub(page_start) / row_cols;
            Some(page_start + active_row * row_cols + zero_based_digit)
        } else {
            Some(page_start + zero_based_digit)
        }
    }

    fn commit_by_page_index(&mut self, idx_on_page: usize) -> KeyResponse {
        let Some(abs_idx) = self.resolve_digit_abs_index(idx_on_page) else {
            return self.response(true, None, 0, 0);
        };
        if self.target_language_focused {
            let count = self
                .current_translation_preview()
                .map(|p| p.all_translations.len())
                .unwrap_or(0);
            if abs_idx >= count {
                return self.response(true, None, 0, 0);
            }
            self.selected_target_idx = abs_idx;
        } else {
            if abs_idx >= self.source_candidates.len() {
                return self.response(true, None, 0, 0);
            }
            self.selected_source_idx = abs_idx;
        }
        self.commit_selected()
    }

    fn take_selected_commit_text(&mut self) -> Option<String> {
        let now = now_unix_secs();
        if self.target_language_focused {
            if let Some(preview) = self.current_translation_preview() {
                let chosen = preview
                    .all_translations
                    .get(self.selected_target_idx)
                    .cloned()
                    .unwrap_or(preview.primary_translation.clone());
                if self.config.enable_vocab_book {
                    let (eff_source, target_lang) = self.effective_langs_for_selected();
                    let key = (preview.source_word.clone(), target_lang.clone());
                    if !self.vocab_keys.contains(&key) {
                        self.vocab_keys.insert(key);
                        self.storage.upsert_vocab_async(VocabEntry {
                            source_word: preview.source_word.clone(),
                            target_word: chosen.clone(),
                            source_lang: eff_source.to_string(),
                            target_lang,
                            ipa: preview.ipa,
                            pos: preview.pos,
                            meaning: preview.meaning,
                            example: preview.example,
                            added_at_secs: now,
                            review_count: 0,
                        });
                    }
                }
                self.punct_state.record_committed(&chosen);
                self.reset_composition();
                return Some(chosen);
            }
        }

        if let Some(cand) = self.source_candidates.get(self.selected_source_idx).cloned() {
            let is_special_kind = matches!(
                cand.kind,
                CandidateKind::Emoji | CandidateKind::Stroke | CandidateKind::QuickInput(_)
            );
            if !is_special_kind {
                let prev = self.prev_committed_word.clone();
                let stats = self
                    .engine
                    .record_commit(&cand.pinyin, &cand.text, prev.as_deref(), now);
                self.storage.record_word_async(stats);
                if let Some(ref p) = prev {
                    self.storage
                        .record_bigram_async(p.clone(), cand.text.clone());
                }
            }

            let clean_preedit = self.preedit.replace('\'', "");
            let remaining_pinyin = if !is_special_kind
                && cand.kind != CandidateKind::English
                && clean_preedit
                    .to_ascii_lowercase()
                    .starts_with(&cand.pinyin.to_ascii_lowercase())
                && cand.pinyin.len() < clean_preedit.len()
            {
                Some(clean_preedit[cand.pinyin.len()..].to_string())
            } else {
                None
            };

            if let Some(rem) = remaining_pinyin {
                self.pending_phrase_pinyin.push_str(&cand.pinyin);
                self.pending_phrase_text.push_str(&cand.text);
                self.prev_committed_word = Some(cand.text.clone());
                self.punct_state.record_committed(&cand.text);
                self.preedit = rem;
                self.preedit_cursor = self.preedit.len();
                self.target_language_focused = false;
                self.recompute_candidates();
                return Some(cand.text);
            } else if !self.pending_phrase_text.is_empty() {
                self.pending_phrase_pinyin.push_str(&cand.pinyin);
                self.pending_phrase_text.push_str(&cand.text);
                if !is_special_kind && cand.kind != CandidateKind::English {
                    let coined = self.engine.record_commit(
                        &self.pending_phrase_pinyin,
                        &self.pending_phrase_text,
                        None,
                        now,
                    );
                    self.storage.record_word_async(coined);
                }
                self.pending_phrase_pinyin.clear();
                self.pending_phrase_text.clear();
            }

            if !is_special_kind {
                self.prev_committed_word = Some(cand.text.clone());
            }
            self.punct_state.record_committed(&cand.text);
            self.reset_composition();
            return Some(cand.text);
        }

        let raw = self.preedit.clone();
        self.reset_composition();
        if raw.is_empty() { None } else { Some(raw) }
    }

    pub fn reset_composition(&mut self) {
        self.preedit.clear();
        self.preedit_cursor = 0;
        self.source_candidates.clear();
        self.selected_source_idx = 0;
        self.target_language_focused = false;
        self.selected_target_idx = 0;
        self.expanded = false;
        self.page = 0;
        self.pending_phrase_pinyin.clear();
        self.pending_phrase_text.clear();
        self.pending_async_task = None;
        self.translation_gen.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = self.async_translation.lock() {
            *guard = AsyncTranslationState::Idle;
        }
    }

    fn set_expanded(&mut self, expanded: bool) {
        self.expanded = expanded;
        let new_page_size = self.page_size();
        let cur_sel = if self.target_language_focused {
            self.selected_target_idx
        } else {
            self.selected_source_idx
        };
        self.page = cur_sel / new_page_size;
    }

    pub fn toggle_expand_candidates(&mut self) -> UiSnapshot {
        if self.config.expandable_candidates_enabled && !self.preedit.is_empty() {
            self.set_expanded(!self.expanded);
        }
        self.snapshot()
    }

    pub fn select_candidate_by_index(&mut self, abs_idx: usize) -> KeyResponse {
        if self.target_language_focused {
            self.selected_target_idx = abs_idx;
        } else if abs_idx < self.source_candidates.len() {
            self.selected_source_idx = abs_idx;
        }
        self.commit_selected()
    }

    /// Candidates per row — strictly capped to `3..=9` so every item on the active row
    /// maps cleanly to a single digit key (`1`–`9`), matching Apple macOS Pinyin.
    fn row_columns(&self) -> usize {
        self.config.candidates_per_page.clamp(3, 9)
    }

    fn page_size(&self) -> usize {
        let row_cols = self.row_columns();
        if self.expanded {
            let theme = self.themes.get(&self.config.active_theme_id);
            let rows = theme.layout.expanded_grid_max_rows.clamp(2, 6);
            row_cols * rows
        } else {
            row_cols
        }
    }

    fn active_candidate_total(&self) -> usize {
        if self.target_language_focused {
            self.current_translation_preview()
                .map(|p| p.all_translations.len())
                .unwrap_or(0)
        } else {
            self.source_candidates.len()
        }
    }

    pub fn snapshot(&self) -> UiSnapshot {
        let (preview, translation_status) = self.resolve_translation();
        let (eff_source, active_target) = self.effective_langs_for_selected();
        let is_current_in_vocab = preview
            .as_ref()
            .map(|p| self.vocab_keys.contains(&(p.source_word.clone(), active_target.clone())))
            .unwrap_or(false);

        let row_cols = self.row_columns();
        let page_size = self.page_size();
        let (all_count, selected_abs, ui_cands) = if self.target_language_focused {
            if let Some(ref p) = preview {
                let total = p.all_translations.len();
                let start = self.page * page_size;
                let end = (start + page_size).min(total);
                let sel_rel = self.selected_target_idx.saturating_sub(start);
                let active_row = sel_rel / row_cols;
                let list = p.all_translations[start..end]
                    .iter()
                    .enumerate()
                    .map(|(i, tr)| {
                        let annotation = if active_target.starts_with("zh") {
                            self.engine.chinese_to_pinyin(tr)
                        } else if active_target.starts_with("en") {
                            let per_word = self.engine.english_to_ipa(tr);
                            if !per_word.is_empty() {
                                per_word
                            } else if i == 0 && !p.ipa.is_empty() {
                                p.ipa.clone()
                            } else {
                                p.pos.clone()
                            }
                        } else if i == 0 && !p.ipa.is_empty() {
                            p.ipa.clone()
                        } else {
                            p.pos.clone()
                        };
                        let display_index = if self.expanded {
                            if i / row_cols == active_row {
                                (i % row_cols) + 1
                            } else {
                                0
                            }
                        } else {
                            i + 1
                        };
                        UiCandidate {
                            index: display_index,
                            text: tr.clone(),
                            annotation,
                            is_target_language: true,
                            is_in_vocab: is_current_in_vocab,
                        }
                    })
                    .collect();
                (total, sel_rel, list)
            } else {
                (0, 0, Vec::new())
            }
        } else {
            let total = self.source_candidates.len();
            let start = self.page * page_size;
            let end = (start + page_size).min(total);
            let sel_rel = self.selected_source_idx.saturating_sub(start);
            let active_row = sel_rel / row_cols;
            let list = self.source_candidates[start..end]
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let (_, cand_target) = self.effective_langs_for_candidate(Some(c));
                    let in_v = self.vocab_keys.contains(&(c.text.clone(), cand_target));
                    let annotation = match c.kind {
                        CandidateKind::Stroke => self.engine.chinese_to_pinyin(&c.text),
                        CandidateKind::QuickInput(badge) => badge.as_str().to_string(),
                        _ => String::new(),
                    };
                    let display_index = if self.expanded {
                        if i / row_cols == active_row {
                            (i % row_cols) + 1
                        } else {
                            0
                        }
                    } else {
                        i + 1
                    };
                    UiCandidate {
                        index: display_index,
                        text: c.text.clone(),
                        annotation,
                        is_target_language: false,
                        is_in_vocab: in_v,
                    }
                })
                .collect();
            (total, sel_rel, list)
        };

        let total_pages = all_count.max(1).div_ceil(page_size);
        let show_learning_card = preview.is_some()
            && (self.target_language_focused || self.config.enable_aux_learning_info);

        let sel_is_english = self
            .source_candidates
            .get(self.selected_source_idx)
            .map(|c| c.kind == CandidateKind::English)
            .unwrap_or(false);
        let (display_preedit, display_preedit_cursor) = if self.preedit.is_empty() {
            (String::new(), 0)
        } else if self.config.input_mode == InputMode::English || sel_is_english {
            (
                self.preedit.clone(),
                self.preedit_cursor.min(self.preedit.len()),
            )
        } else {
            self.engine.format_preedit_with_scheme_and_fuzzy(
                &self.preedit,
                self.preedit_cursor,
                self.config.pinyin_scheme,
                &self.config.fuzzy_pinyin,
            )
        };

        let (selected_candidate_reading, selected_translation_query, selected_translation_query_lang) =
            if let Some(sel_cand) = self.source_candidates.get(self.selected_source_idx) {
                let r_norm = StaticLexicon::normalize_reading_key(&sel_cand.reading_pinyin);
                if eff_source.starts_with("zh") {
                    let dq = self.engine.disambiguate_zh_query(
                        &sel_cand.text,
                        if r_norm.is_empty() {
                            None
                        } else {
                            Some(sel_cand.reading_pinyin.as_str())
                        },
                    );
                    (r_norm, dq.nmt_query_text, dq.nmt_query_lang)
                } else {
                    (r_norm, sel_cand.text.clone(), eff_source.to_string())
                }
            } else {
                (String::new(), String::new(), eff_source.to_string())
            };

        UiSnapshot {
            visible: !self.preedit.is_empty() || self.status_toast.is_some(),
            preedit: self.preedit.clone(),
            display_preedit,
            preedit_cursor: self.preedit_cursor,
            display_preedit_cursor,
            input_mode: self.config.input_mode,
            source_lang: eff_source.to_string(),
            translation_mode: self.config.translation_mode,
            learning_target_lang: active_target,
            target_language_focused: self.target_language_focused,
            expanded: self.expanded,
            orientation: self.config.candidate_orientation,
            candidates: ui_cands,
            all_candidate_count: all_count,
            selected_index: selected_abs,
            page: self.page,
            page_size,
            grid_columns: row_cols,
            total_pages,
            translation_preview: preview,
            translation_status,
            pinyin_scheme: self.config.pinyin_scheme,
            show_learning_card,
            is_current_in_vocab,
            network_enabled: self.config.network_enabled,
            active_theme_id: self.config.active_theme_id.clone(),
            status_toast: self.status_toast.clone(),
            tab_shortcut_label: self.config.shortcuts.toggle_target_language.clone(),
            vocab_shortcut_label: self.config.shortcuts.toggle_vocab_bookmark.clone(),
            selected_candidate_reading,
            selected_translation_query,
            selected_translation_query_lang,
        }
    }

    fn response(
        &mut self,
        handled: bool,
        commit_text: Option<String>,
        move_cursor_left: u32,
        delete_forward: u32,
    ) -> KeyResponse {
        let snap = self.snapshot();
        self.spawn_pending_async_translation(&snap);
        KeyResponse {
            handled,
            commit_text,
            move_cursor_left,
            delete_forward,
            snapshot: snap,
        }
    }

    // --- Settings / Preferences Management APIs ---

    pub fn update_config(&mut self, mut new_cfg: AppConfig) {
        new_cfg.candidates_per_page = new_cfg.candidates_per_page.clamp(3, 9);
        new_cfg.normalize_dict_source_urls();
        if new_cfg.dict_last_sync_secs == 0 && self.config.dict_last_sync_secs > 0 {
            new_cfg.dict_last_sync_secs = self.config.dict_last_sync_secs;
        }
        let disabling_english_mode = !new_cfg.enable_english_mode;
        if disabling_english_mode {
            new_cfg.input_mode = InputMode::Chinese;
        }
        self.translator.set_network_enabled(new_cfg.network_enabled);
        let should_reset_en_preedit = !self.preedit.is_empty()
            && ((disabling_english_mode && self.config.input_mode == InputMode::English)
                || (new_cfg.input_mode == InputMode::English && !new_cfg.enable_english_candidates));
        if let Ok(mut live) = self.live_sync_settings.lock() {
            *live = LiveSyncSettings::from_config(&new_cfg);
        }
        self.config = new_cfg;
        if should_reset_en_preedit {
            self.reset_composition();
        }
        if let Some(ref p) = self.config_path {
            let _ = self.config.save(p);
        }
    }

    pub fn update_shortcuts(&mut self, shortcuts: ShortcutConfig) {
        self.config.shortcuts = shortcuts;
        if let Some(ref p) = self.config_path {
            let _ = self.config.save(p);
        }
    }

    pub fn active_theme(&self) -> &ThemeDefinition {
        self.themes.get(&self.config.active_theme_id)
    }

    pub fn list_themes(&self) -> Vec<ThemeMeta> {
        self.themes.list()
    }

    pub fn list_themes_full(&self) -> Vec<ThemeDefinition> {
        self.themes.list_definitions()
    }

    pub fn themes_dir_path(&self) -> String {
        let dir = ThemeRegistry::default_user_themes_dir();
        let _ = std::fs::create_dir_all(&dir);
        dir.to_string_lossy().to_string()
    }

    pub fn reload_themes(&mut self) -> Vec<ThemeDefinition> {
        self.themes.reload_from_user_dirs();
        if !self.themes.contains(&self.config.active_theme_id) {
            self.config.active_theme_id = "default".to_string();
            if let Some(ref p) = self.config_path {
                let _ = self.config.save(p);
            }
        }
        self.themes.list_definitions()
    }

    pub fn import_theme_from_path(&mut self, src_path: &str) -> Result<ThemeMeta, String> {
        let user_dir = ThemeRegistry::default_user_themes_dir();
        self.themes
            .import_from_path(std::path::Path::new(src_path), &user_dir)
            .map_err(|e| e.to_string())
    }

    pub fn save_custom_theme(&mut self, theme: ThemeDefinition) -> Result<ThemeMeta, String> {
        let user_dir = ThemeRegistry::default_user_themes_dir();
        self.themes
            .save_custom_theme(theme, &user_dir)
            .map_err(|e| e.to_string())
    }

    pub fn delete_theme(&mut self, theme_id: &str) -> Result<(), String> {
        let user_dir = ThemeRegistry::default_user_themes_dir();
        self.themes
            .delete_theme(theme_id, &user_dir)
            .map_err(|e| e.to_string())?;
        if self.config.active_theme_id == theme_id {
            self.config.active_theme_id = "default".to_string();
            if let Some(ref p) = self.config_path {
                let _ = self.config.save(p);
            }
        }
        Ok(())
    }

    pub fn export_theme_archive(&self, theme_id: &str, dest_path: &str) -> Result<(), String> {
        self.themes
            .export_to_archive(theme_id, std::path::Path::new(dest_path))
            .map_err(|e| e.to_string())
    }

    pub fn list_plugins(&self) -> Vec<PluginManifest> {
        self.translator
            .plugins()
            .read()
            .map(|pm| pm.list().to_vec())
            .unwrap_or_default()
    }

    pub fn set_plugin_enabled(&self, plugin_id: &str, enabled: bool) -> bool {
        let changed = self
            .translator
            .plugins()
            .write()
            .map(|mut pm| {
                let ok = pm.set_enabled(plugin_id, enabled);
                if ok {
                    if let Some(ref sp) = self.plugin_settings_path {
                        let _ = pm.save_settings_file(sp);
                    }
                }
                ok
            })
            .unwrap_or(false);
        changed
    }

    pub fn set_plugin_secret(&self, plugin_id: &str, key: &str, value: &str) {
        if let Ok(mut pm) = self.translator.plugins().write() {
            pm.set_plugin_secret(plugin_id, key, value);
            if let Some(ref sp) = self.plugin_settings_path {
                let _ = pm.save_settings_file(sp);
            }
        }
    }

    /// Reload config, themes, plugin states/secrets, and user SQLite overlay from disk.
    /// Used for instant cross-process synchronization between the standalone Preferences app
    /// and the background IMK daemon without restarting either process.
    pub fn reload_from_disk(&mut self) {
        self.apply_pending_lexicon_if_ready();

        let prev_sync_secs = self.config.dict_last_sync_secs;
        let live_input_mode = self.config.input_mode;
        if let Some(ref cfg_path) = self.config_path {
            let mut new_cfg = AppConfig::load_or_default(cfg_path);
            // Preserve the live IMK typing session's ZH/EN mode (toggled in-memory via Shift)
            // unless English input mode has been explicitly disabled (force Chinese).
            new_cfg.input_mode = if new_cfg.enable_english_mode {
                live_input_mode
            } else {
                InputMode::Chinese
            };
            self.translator.set_network_enabled(new_cfg.network_enabled);
            let should_reset_preedit = !self.preedit.is_empty()
                && ((!new_cfg.enable_english_mode && live_input_mode == InputMode::English)
                    || (new_cfg.input_mode == InputMode::English
                        && !new_cfg.enable_english_candidates));
            if let Ok(mut live) = self.live_sync_settings.lock() {
                *live = LiveSyncSettings::from_config(&new_cfg);
            }
            self.config = new_cfg;
            if should_reset_preedit {
                self.reset_composition();
            }
        }

        // Reload themes from user dirs and ensure active_theme_id remains valid
        self.themes.reload_from_user_dirs();
        if !self.themes.contains(&self.config.active_theme_id) {
            self.config.active_theme_id = "default".to_string();
        }

        // Reload plugins & persisted enabled/secret overrides
        if let Some(ref sp) = self.plugin_settings_path {
            if let Ok(mut pm) = self.translator.plugins().write() {
                pm.reload_from_disk(&llime_plugin::PluginManager::default_plugins_dir(), sp);
            }
        }

        // Reload SQLite user overlay (Gboard imports, vocab bookmarks, learned bigrams)
        if let Ok(loaded) = self.storage.load_all() {
            self.engine.overlay.load_stats(loaded.user_words);
            self.engine.overlay.clear_learned_bigrams();
            for (p, n, c) in loaded.learned_bigrams {
                self.engine.overlay.insert_learned_bigram(p, n, c);
            }
            self.vocab_keys.clear();
            for v in loaded.vocab_entries {
                self.vocab_keys.insert((v.source_word, v.target_lang));
            }
            self.clipboard_items = loaded.clipboard_items;
        }

        // If the Preferences process synced newer dictionaries, hydrate all sources off-thread
        if self.config.dict_last_sync_secs > prev_sync_secs {
            let pending = Arc::clone(&self.pending_lexicon);
            let pending_ready = Arc::clone(&self.pending_lexicon_ready);
            let status_msg = Arc::clone(&self.sync_status_message);
            self.tokio_rt.spawn(async move {
                let resolved = resolve_all_dictionary_paths();
                if resolved.google_path.is_some()
                    || resolved.cedict_path.is_some()
                    || resolved.community_path.is_some()
                {
                    let lex = tokio::task::spawn_blocking(move || {
                        StaticLexicon::load_with_all_dicts(
                            resolved.google_path.as_deref(),
                            resolved.cedict_path.as_deref(),
                            resolved.community_path.as_deref(),
                        )
                    })
                    .await;
                    if let Ok(loaded_lex) = lex {
                        let count = loaded_lex.entries.len();
                        let bi_count = loaded_lex.zh_to_en.len();
                        if let Ok(mut slot) = pending.lock() {
                            *slot = Some((loaded_lex, None));
                            pending_ready.store(true, Ordering::Release);
                        }
                        if let Ok(mut s) = status_msg.lock() {
                            *s = format!("已同步 {} 拼音词条 · {} 双语词条", count, bi_count);
                        }
                    }
                }
            });
        }
    }

    pub fn list_vocab(&self) -> Vec<VocabEntry> {
        self.storage.list_vocab().unwrap_or_default()
    }

    pub fn export_vocab_anki(&self) -> String {
        export_vocab_anki_tsv(&self.list_vocab())
    }

    pub fn export_vocab_csv(&self) -> String {
        export_vocab_csv(&self.list_vocab())
    }

    pub fn import_gboard_tsv(&mut self, content: &str) -> usize {
        let now = now_unix_secs();
        let entries = self.storage.import_gboard_tsv_async(content, now);
        let count = entries.len();
        self.engine.overlay.load_gboard_entries(&entries, now);
        count
    }

    pub fn export_gboard_tsv(&self) -> String {
        self.storage.export_gboard_tsv().unwrap_or_default()
    }

    // MARK: - Win+V-style Clipboard History (in-memory read, async SQLite WAL write)

    fn sort_clipboard_items(&mut self) {
        self.clipboard_items.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.updated_at_secs.cmp(&a.updated_at_secs))
        });
    }

    pub fn list_clipboard(&self) -> Vec<ClipboardItem> {
        self.clipboard_items.clone()
    }

    pub fn record_clipboard(
        &mut self,
        content_type: &str,
        text_content: &str,
        image_path: &str,
        source_app: &str,
    ) -> Vec<ClipboardItem> {
        if !self.config.clipboard_history_enabled {
            return self.clipboard_items.clone();
        }
        let kind = if content_type == "image" { "image" } else { "text" };
        if kind == "text" && text_content.trim().is_empty() {
            return self.clipboard_items.clone();
        }
        if kind == "image" && image_path.trim().is_empty() {
            return self.clipboard_items.clone();
        }
        let now = now_unix_secs();
        let hash_input = if kind == "image" {
            format!("image:{}", image_path)
        } else {
            format!("text:{}", text_content)
        };
        let id = fnv1a_64_hex(hash_input.as_bytes());
        let max_items = self.config.clipboard_max_items.clamp(10, 500);

        let updated_item = if let Some(existing) = self.clipboard_items.iter_mut().find(|x| x.id == id) {
            existing.text_content = text_content.to_string();
            if !image_path.is_empty() {
                existing.image_path = image_path.to_string();
            }
            if !source_app.is_empty() {
                existing.source_app = source_app.to_string();
            }
            existing.updated_at_secs = now;
            existing.clone()
        } else {
            let item = ClipboardItem {
                id: id.clone(),
                content_type: kind.to_string(),
                text_content: text_content.to_string(),
                image_path: image_path.to_string(),
                source_app: source_app.to_string(),
                pinned: false,
                created_at_secs: now,
                updated_at_secs: now,
            };
            self.clipboard_items.push(item.clone());
            item
        };

        self.sort_clipboard_items();
        // Enforce max unpinned count in memory (storage worker mirrors this in SQLite)
        let mut unpinned_seen = 0usize;
        self.clipboard_items.retain(|item| {
            if item.pinned {
                true
            } else {
                unpinned_seen += 1;
                unpinned_seen <= max_items
            }
        });

        self.storage.upsert_clipboard_async(updated_item, max_items);
        self.clipboard_items.clone()
    }

    pub fn toggle_clipboard_pin(&mut self, id: &str) -> Vec<ClipboardItem> {
        if let Some(item) = self.clipboard_items.iter_mut().find(|x| x.id == id) {
            item.pinned = !item.pinned;
            let new_pin = item.pinned;
            self.storage.set_clipboard_pinned_async(id.to_string(), new_pin);
            self.sort_clipboard_items();
        }
        self.clipboard_items.clone()
    }

    pub fn delete_clipboard_item(&mut self, id: &str) -> Vec<ClipboardItem> {
        self.clipboard_items.retain(|x| x.id != id);
        self.storage.delete_clipboard_async(id.to_string());
        self.clipboard_items.clone()
    }

    pub fn clear_clipboard(&mut self, include_pinned: bool) -> Vec<ClipboardItem> {
        if include_pinned {
            self.clipboard_items.clear();
        } else {
            self.clipboard_items.retain(|x| x.pinned);
        }
        self.storage.clear_clipboard_async(include_pinned);
        self.clipboard_items.clone()
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn fnv1a_64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:016x}", hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_char(c: &str) -> KeyEvent {
        KeyEvent {
            key: c.to_string(),
            text: c.to_string(),
            shift: false,
            ctrl: false,
            alt: false,
            cmd: false,
            is_modifier_tap: false,
        }
    }

    fn key_special(name: &str, shift: bool, ctrl: bool) -> KeyEvent {
        KeyEvent {
            key: name.to_string(),
            text: String::new(),
            shift,
            ctrl,
            alt: false,
            cmd: false,
            is_modifier_tap: name == "Shift",
        }
    }

    #[test]
    fn bilingual_tab_toggle_ipa_and_shift_tab_vocab_bookmark_flow() {
        let mut rt = ImeRuntime::new_in_memory(AppConfig::default());
        assert!(rt.config.enable_bilingual_input);
        assert!(!rt.config.enable_aux_learning_info);
        assert!(!rt.config.enable_vocab_book);
        assert!(!rt.config.enable_ai_polish_grammar);

        for ch in ["x", "u", "e", "x", "i"] {
            let r = rt.handle_key(&key_char(ch));
            assert!(r.handled);
        }
        let snap1 = rt.snapshot();
        assert_eq!(snap1.candidates[0].text, "学习");
        assert_eq!(snap1.translation_status, "ready");
        assert!(!snap1.target_language_focused);
        assert!(!snap1.show_learning_card);
        assert_eq!(
            snap1.translation_preview.as_ref().unwrap().primary_translation,
            "study"
        );

        // Press Tab -> switch to English candidates & show IPA/phonetics!
        let r_tab1 = rt.handle_key(&key_special("Tab", false, false));
        assert!(r_tab1.handled);
        assert!(r_tab1.snapshot.target_language_focused);
        assert!(r_tab1.snapshot.show_learning_card);
        assert_eq!(r_tab1.snapshot.candidates[0].text, "study");
        assert_eq!(
            r_tab1.snapshot.translation_preview.as_ref().unwrap().ipa,
            "/ˈstʌdi/"
        );

        // Press Shift+Tab -> Add to Vocabulary Book!
        let r_add = rt.handle_key(&key_special("Tab", true, false));
        assert!(r_add.snapshot.is_current_in_vocab);
        rt.storage.flush();
        assert_eq!(rt.list_vocab().len(), 1);
        assert_eq!(rt.list_vocab()[0].target_word, "study");

        // Press Shift+Tab again -> Remove from Vocabulary Book!
        let r_rem = rt.handle_key(&key_special("Tab", true, false));
        assert!(!r_rem.snapshot.is_current_in_vocab);
        rt.storage.flush();
        assert!(rt.list_vocab().is_empty());

        // Press Tab again -> Switch back to Chinese candidates!
        let r_tab2 = rt.handle_key(&key_special("Tab", false, false));
        assert!(!r_tab2.snapshot.target_language_focused);
        assert_eq!(r_tab2.snapshot.candidates[0].text, "学习");

        // Press Tab once more & Space -> Commit English "study"!
        rt.handle_key(&key_special("Tab", false, false));
        let r_commit = rt.handle_key(&key_special("Space", false, false));
        assert_eq!(r_commit.commit_text.as_deref(), Some("study"));
    }

    #[test]
    fn left_at_first_candidate_moves_pinyin_cursor_for_mid_editing() {
        let mut rt = ImeRuntime::new_in_memory(AppConfig::default());
        // Type "zongguo" (missing 'h' in zhong)
        for ch in ["z", "o", "n", "g", "g", "u", "o"] {
            rt.handle_key(&key_char(ch));
        }
        assert_eq!(rt.snapshot().selected_index, 0);
        assert_eq!(rt.snapshot().preedit_cursor, 7);

        // Press Left 6 times -> MUST stay at candidate 0 and move preedit_cursor to 1 (right after 'z')!
        for _ in 0..6 {
            rt.handle_key(&key_special("Left", false, false));
        }
        let s = rt.snapshot();
        assert_eq!(s.selected_index, 0);
        assert_eq!(s.preedit_cursor, 1);

        // Insert 'h' at cursor -> becomes "zhongguo" -> "中国"
        rt.handle_key(&key_char("h"));
        let s2 = rt.snapshot();
        assert_eq!(s2.preedit, "zhongguo");
        assert_eq!(s2.display_preedit, "zhong guo");
        assert_eq!(s2.preedit_cursor, 2);
        assert_eq!(s2.candidates[0].text, "中国");

        // Press Right back to end of preedit, then Right again moves to candidate #2 (index 1)
        for _ in 0..6 {
            rt.handle_key(&key_special("Right", false, false));
        }
        assert_eq!(rt.snapshot().preedit_cursor, 8);
        assert_eq!(rt.snapshot().selected_index, 0);

        rt.handle_key(&key_special("Right", false, false));
        assert_eq!(rt.snapshot().selected_index, 1);

        // Press Left -> returns to candidate 0 (not preedit yet)
        rt.handle_key(&key_special("Left", false, false));
        assert_eq!(rt.snapshot().selected_index, 0);
        assert_eq!(rt.snapshot().preedit_cursor, 8);

        // Press Left again at candidate 0 -> enters Pinyin cursor editing!
        rt.handle_key(&key_special("Left", false, false));
        assert_eq!(rt.snapshot().selected_index, 0);
        assert_eq!(rt.snapshot().preedit_cursor, 7);
    }

    #[test]
    fn translation_status_reports_offline_not_found_explicitly() {
        let mut cfg = AppConfig::default();
        cfg.network_enabled = false;
        let mut rt = ImeRuntime::new_in_memory(cfg);
        // "我来试试" hits curated idiomatic phrasebook -> "Let me try" (NEVER awkward word-by-word!)
        for ch in ["w", "o", "l", "a", "i", "s", "h", "i", "s", "h", "i"] {
            rt.handle_key(&key_char(ch));
        }
        let s_idiom = rt.snapshot();
        assert_eq!(s_idiom.candidates[0].text, "我来试试");
        assert_eq!(s_idiom.translation_status, "ready");
        assert_eq!(
            s_idiom.translation_preview.as_ref().unwrap().primary_translation,
            "Let me try"
        );

        // Novel unindexed sentence offline reports explicit "offline_not_found" and accepts Apple offline neural injection!
        rt.reset_composition();
        for ch in ["q", "u", "h", "e", "k", "a", "f", "e", "i"] {
            rt.handle_key(&key_char(ch));
        }
        let s = rt.snapshot();
        assert!(!s.candidates.is_empty());
        assert_eq!(s.translation_status, "offline_not_found");

        let top_text = s.candidates[0].text.clone();
        let injected = rt.inject_external_translation(
            &top_text,
            "zh-CN",
            "en",
            "Go grab a coffee",
            "apple-offline-neural",
        );
        assert_eq!(injected.translation_status, "ready");
        assert_eq!(
            injected.translation_preview.as_ref().unwrap().primary_translation,
            "Go grab a coffee"
        );
    }

    #[test]
    fn custom_shortcuts_language_switch_and_auto_pair_work() {
        let mut cfg = AppConfig::default();
        cfg.shortcuts.switch_language = "Ctrl+Space".to_string();
        cfg.shortcuts.toggle_target_language = "Ctrl+J".to_string();
        let mut rt = ImeRuntime::new_in_memory(cfg);

        let r_shift = rt.handle_key(&key_special("Shift", false, false));
        assert!(!r_shift.handled);
        assert_eq!(rt.config.input_mode, InputMode::Chinese);

        let r_cs = rt.handle_key(&key_special("Space", false, true));
        assert!(r_cs.handled);
        assert_eq!(rt.config.input_mode, InputMode::English);

        let r_pair = rt.handle_key(&key_char("("));
        assert!(r_pair.handled);
        assert_eq!(r_pair.commit_text.as_deref(), Some("()"));
        assert_eq!(r_pair.move_cursor_left, 1);
    }

    #[test]
    fn english_mode_candidates_tab_translation_and_custom_target_lang_work() {
        let mut cfg = AppConfig::default();
        cfg.input_mode = InputMode::English;
        cfg.english_target_lang = "zh-CN".to_string();
        let mut rt = ImeRuntime::new_in_memory(cfg);

        // Type "Stu" -> mirrors capitalization "Study", shows Chinese translation "学习", IPA "/ˈstʌdi/"
        for ch in ["S", "t", "u"] {
            let r = rt.handle_key(&key_char(ch));
            assert!(r.handled);
        }
        let s = rt.snapshot();
        assert_eq!(s.candidates[0].text, "Study");
        assert_eq!(s.source_lang, "en");
        assert_eq!(s.learning_target_lang, "zh-CN");
        assert_eq!(s.translation_status, "ready");
        assert_eq!(
            s.translation_preview.as_ref().unwrap().primary_translation,
            "学习"
        );

        // Press Tab -> switches to Chinese candidates ("学习", "研究"), Space commits "学习"!
        let r_tab = rt.handle_key(&key_special("Tab", false, false));
        assert!(r_tab.snapshot.target_language_focused);
        assert_eq!(r_tab.snapshot.candidates[0].text, "学习");

        let r_commit = rt.handle_key(&key_special("Space", false, false));
        assert_eq!(r_commit.commit_text.as_deref(), Some("学习"));

        // Change English target language to Japanese ("ja")
        let mut cfg_ja = rt.config.clone();
        cfg_ja.english_target_lang = "ja".to_string();
        cfg_ja.network_enabled = false;
        rt.update_config(cfg_ja);
        for ch in ["h", "e", "l", "l", "o"] {
            rt.handle_key(&key_char(ch));
        }
        let s_ja = rt.snapshot();
        assert_eq!(s_ja.learning_target_lang, "ja");
        assert_eq!(s_ja.translation_status, "offline_not_found");
    }

    #[test]
    fn english_whole_sentence_space_in_preedit_enter_commit_and_toggle_off() {
        let mut cfg = AppConfig::default();
        cfg.input_mode = InputMode::English;
        cfg.english_target_lang = "zh-CN".to_string();
        cfg.network_enabled = false;
        let mut rt = ImeRuntime::new_in_memory(cfg);

        // Type "what can i say" using real Space keystrokes — MUST stay composing in preedit!
        for ch in "what can i say".chars() {
            let ev = if ch == ' ' {
                key_special("Space", false, false)
            } else {
                key_char(&ch.to_string())
            };
            let r = rt.handle_key(&ev);
            assert!(r.handled);
            assert!(r.commit_text.is_none(), "Space in English sentence must not prematurely commit");
        }
        let snap = rt.snapshot();
        assert_eq!(snap.preedit, "what can i say");
        assert_eq!(snap.candidates[0].text, "what can i say");
        assert_eq!(snap.translation_status, "ready");
        assert_eq!(
            snap.translation_preview.as_ref().unwrap().primary_translation,
            "我能说什么"
        );
        // English -> Chinese phonetic guide MUST be Pinyin (never English IPA like /wʌt.../)!
        let zh_pinyin = &snap.translation_preview.as_ref().unwrap().ipa;
        assert!(!zh_pinyin.is_empty() && !zh_pinyin.starts_with('/'), "expected Chinese Pinyin, got {:?}", zh_pinyin);

        // Press Enter -> commits the full English sentence cleanly!
        let r_enter = rt.handle_key(&key_special("Return", false, false));
        assert_eq!(r_enter.commit_text.as_deref(), Some("what can i say"));
        assert!(r_enter.snapshot.preedit.is_empty());

        // Type "what can i say", press Tab -> focuses "我能说什么", press Enter -> commits Chinese translation!
        for ch in "what can i say".chars() {
            let ev = if ch == ' ' {
                key_special("Space", false, false)
            } else {
                key_char(&ch.to_string())
            };
            rt.handle_key(&ev);
        }
        let r_tab = rt.handle_key(&key_special("Tab", false, false));
        assert!(r_tab.snapshot.target_language_focused);
        assert_eq!(r_tab.snapshot.candidates[0].text, "我能说什么");
        let r_tr_commit = rt.handle_key(&key_special("Return", false, false));
        assert_eq!(r_tr_commit.commit_text.as_deref(), Some("我能说什么"));

        // Trailing-word completion in multi-word sentence: "what can i st" -> Right -> Space accepts completion + space!
        for ch in "what can i st".chars() {
            let ev = if ch == ' ' {
                key_special("Space", false, false)
            } else {
                key_char(&ch.to_string())
            };
            rt.handle_key(&ev);
        }
        let s_comp = rt.snapshot();
        assert_eq!(s_comp.candidates[0].text, "what can i st");
        assert!(s_comp.candidates.iter().any(|c| c.text == "what can i study"));
        // Select candidate #2 via Right + Space -> continues composing with completion + trailing space
        rt.handle_key(&key_special("Right", false, false));
        let chosen_next = rt.snapshot().candidates[1].text.clone();
        let r_acc = rt.handle_key(&key_special("Space", false, false));
        assert!(r_acc.commit_text.is_none());
        assert_eq!(r_acc.snapshot.preedit, format!("{} ", chosen_next));
        // Enter commits trimmed sentence cleanly without leaking trailing space into preedit!
        let r_done = rt.handle_key(&key_special("Return", false, false));
        assert_eq!(r_done.commit_text.as_deref(), Some(chosen_next.as_str()));
        assert!(r_done.snapshot.preedit.is_empty());

        // Numbers inside English sentences ("I have 2 apples") work seamlessly after space!
        for ch in "I have 2 apples".chars() {
            let ev = if ch == ' ' {
                key_special("Space", false, false)
            } else {
                key_char(&ch.to_string())
            };
            rt.handle_key(&ev);
        }
        let r_num = rt.handle_key(&key_special("Return", false, false));
        assert_eq!(r_num.commit_text.as_deref(), Some("I have 2 apples"));

        // Turning off enable_english_candidates restores direct pass-through mode!
        let mut cfg_off = rt.config.clone();
        cfg_off.enable_english_candidates = false;
        rt.update_config(cfg_off);
        let r_pass = rt.handle_key(&key_char("h"));
        assert!(!r_pass.handled);
        assert!(r_pass.snapshot.preedit.is_empty());
    }

    #[test]
    fn shuangpin_session_and_microsoft_semicolon_work() {
        let mut cfg = AppConfig::default();
        cfg.pinyin_scheme = PinyinScheme::Xiaohe;
        let mut rt = ImeRuntime::new_in_memory(cfg);

        // Xiaohe: "vsgo" -> "中国" with spaced preedit "vs go"
        for ch in ["v", "s", "g", "o"] {
            rt.handle_key(&key_char(ch));
        }
        let s = rt.snapshot();
        assert_eq!(s.display_preedit, "vs go");
        assert_eq!(s.candidates[0].text, "中国");
        assert_eq!(s.pinyin_scheme, PinyinScheme::Xiaohe);

        // Microsoft Shuangpin: "y;yu" -> "y;" = "ying", "yu" = "yu" -> "英语"
        let mut ms_cfg = AppConfig::default();
        ms_cfg.pinyin_scheme = PinyinScheme::Microsoft;
        let mut rt_ms = ImeRuntime::new_in_memory(ms_cfg);
        for ch in ["y", ";", "y", "u"] {
            let r = rt_ms.handle_key(&key_char(ch));
            assert!(r.handled);
        }
        assert_eq!(rt_ms.snapshot().candidates[0].text, "英语");
    }

    #[test]
    fn gboard_tsv_import_works_immediately_in_session() {
        let mut rt = ImeRuntime::new_in_memory(AppConfig::default());
        let imported = rt.import_gboard_tsv("llime\t语言学习输入法\tzh-CN\n");
        assert_eq!(imported, 1);

        for ch in ["l", "l", "i", "m", "e"] {
            rt.handle_key(&key_char(ch));
        }
        assert_eq!(rt.snapshot().candidates[0].text, "语言学习输入法");
    }

    #[test]
    fn reload_from_disk_preserves_live_english_mode_when_disabling_candidates() {
        let tmp_path = std::env::temp_dir().join(format!(
            "keyling_test_reload_cfg_{}.json",
            now_unix_secs()
        ));
        let mut initial = AppConfig::default();
        initial.input_mode = InputMode::Chinese;
        initial.enable_english_candidates = true;
        initial.save(&tmp_path).unwrap();

        let mut rt = ImeRuntime::new_in_memory(initial.clone());
        rt.config_path = Some(tmp_path.clone());

        // User taps Shift -> switches live IMK session into English mode (without writing disk)
        let r_shift = rt.handle_key(&key_special("Shift", false, false));
        assert!(r_shift.handled);
        assert_eq!(rt.config.input_mode, InputMode::English);

        // Standalone Preferences saves enable_english_candidates = false while config.json still has input_mode = chinese
        let mut prefs_cfg = initial;
        prefs_cfg.enable_english_candidates = false;
        prefs_cfg.save(&tmp_path).unwrap();

        rt.reload_from_disk();
        let _ = std::fs::remove_file(&tmp_path);

        // Live English mode MUST be preserved and English candidates MUST be OFF!
        assert_eq!(rt.config.input_mode, InputMode::English);
        assert!(!rt.config.enable_english_candidates);
        for ch in ["h", "e", "l", "l", "o"] {
            let r = rt.handle_key(&key_char(ch));
            assert!(!r.handled);
            assert!(!r.snapshot.visible);
            assert!(r.snapshot.preedit.is_empty());
        }
    }

    #[test]
    fn emoji_and_u_stroke_and_mouse_select_candidate_work_end_to_end() {
        let mut rt = ImeRuntime::new_in_memory(AppConfig::default());

        // 1. u-mode five-stroke input: `uhspn` -> `木` with visual stroke preedit `u 一丨丿丶`
        for ch in ["u", "h", "s", "p", "n"] {
            let r = rt.handle_key(&key_char(ch));
            assert!(r.handled);
        }
        let snap_stroke = rt.snapshot();
        assert_eq!(snap_stroke.display_preedit, "u 一丨丿丶");
        assert_eq!(snap_stroke.candidates[0].text, "木");
        // Mouse-select candidate #0 -> commits `木`
        let r_click_mu = rt.select_candidate_by_index(0);
        assert_eq!(r_click_mu.commit_text.as_deref(), Some("木"));
        assert!(r_click_mu.snapshot.preedit.is_empty());

        // 2. u-mode radical-split input: `uhuohuohuo` -> `焱`
        for ch in "uhuohuohuo".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        assert_eq!(rt.snapshot().candidates[0].text, "焱");
        let r_yan = rt.select_candidate_by_index(0);
        assert_eq!(r_yan.commit_text.as_deref(), Some("焱"));

        // 3. Emoji in Chinese mode: `emoji` puts emojis at #1 and disables "no translation" clutter
        for ch in "emoji".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        let snap_em = rt.snapshot();
        assert_eq!(snap_em.translation_status, "disabled");
        assert!(snap_em.candidates.iter().any(|c| c.text == "😄"));
        let r_em = rt.select_candidate_by_index(0);
        assert!(r_em.commit_text.is_some());

        // 4. Bare `:` in English mode commits literal `:` on Enter and `::` on double colon,
        //    while keeping emojis selectable as #2+ and `:fire` -> `🔥` as #1!
        rt.handle_key(&key_special("Shift", false, false));
        let r_colon = rt.handle_key(&key_char(":"));
        assert!(r_colon.handled);
        assert_eq!(r_colon.snapshot.candidates[0].text, ":");
        assert_eq!(r_colon.snapshot.translation_status, "disabled");
        assert!(r_colon.snapshot.candidates.len() >= 2);
        let r_enter = rt.handle_key(&key_special("Return", false, false));
        assert_eq!(r_enter.commit_text.as_deref(), Some(":"));

        // Double colon `::` commits literal `::` instead of emoji + colon
        rt.handle_key(&key_char(":"));
        let r_double = rt.handle_key(&key_char(":"));
        assert_eq!(r_double.commit_text.as_deref(), Some("::"));

        // Explicit `:fire` -> `🔥` still works as #1
        for ch in ":fire".chars() {
            let r = rt.handle_key(&key_char(&ch.to_string()));
            assert!(r.handled);
        }
        let snap_en_em = rt.snapshot();
        assert_eq!(snap_en_em.candidates[0].text, "🔥");
        assert_eq!(snap_en_em.translation_status, "disabled");
        let r_fire = rt.select_candidate_by_index(0);
        assert_eq!(r_fire.commit_text.as_deref(), Some("🔥"));
    }

    #[test]
    fn chinese_to_english_always_populates_ipa_for_dict_and_external_translations() {
        let mut cfg = AppConfig::default();
        cfg.network_enabled = false;
        let mut rt = ImeRuntime::new_in_memory(cfg);

        // 1. External / Apple Offline Neural translation (`zh-CN` -> `en`) automatically gets IPA
        for ch in "zhongguo".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        let first_word = rt.snapshot().candidates[0].text.clone();
        let snap_ext = rt.inject_external_translation(
            &first_word,
            "zh-CN",
            "en",
            "twist",
            "apple-offline-neural",
        );
        let tr = snap_ext
            .translation_preview
            .expect("external translation preview present");
        assert_eq!(tr.primary_translation, "twist");
        assert_eq!(tr.ipa, "/twɪst/");

        // 2. Multi-word phrase external translation also receives clean IPA
        let snap_phrase = rt.inject_external_translation(
            &first_word,
            "zh-CN",
            "en",
            "good morning",
            "apple-offline-neural",
        );
        assert_eq!(
            snap_phrase.translation_preview.unwrap().ipa,
            "/ɡʊd ˈmɔːrnɪŋ/"
        );

        // 3. Real CC-CEDICT word without hand-written IPA (`扭曲` -> `twist / warp / distort`)
        let cedict_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/synced/cedict_ts.u8.gz");
        if cedict_path.exists() {
            let lex = StaticLexicon::load_with_external_dicts(None, Some(&cedict_path));
            let eng = LanguageEngine::from_lexicon(lex);
            let bi = eng
                .lookup_bilingual("扭曲", "zh-CN", "en")
                .expect("CC-CEDICT entry for 扭曲");
        assert!(
            !bi.ipa.is_empty() && bi.ipa.starts_with('/'),
            "expected offline IPA for 扭曲 ({:?}), got {:?}",
            bi.translations,
            bi.ipa
        );
        }
    }

    #[test]
    fn multilingual_quick_inputs_work_across_chinese_english_and_colon_commands() {
        let mut cfg = AppConfig::default();
        cfg.network_enabled = false;
        cfg.learning_target_lang = "ja".to_string();
        cfg.english_target_lang = "de".to_string();
        let mut rt = ImeRuntime::new_in_memory(cfg);

        // 1. Chinese `rq` keeps `日期` at #1, shows Chinese date at #2, plus Japanese target date!
        for ch in "rq".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        let snap_rq = rt.snapshot();
        assert_eq!(snap_rq.candidates[0].text, "日期");
        assert!(snap_rq.candidates.iter().any(|c| c.text.contains('年') && c.text.contains('月') && c.text.contains('日')));
        assert!(snap_rq.candidates.iter().any(|c| c.text.contains("令和") || c.annotation == "日本語"));
        rt.reset_composition();

        // 2. Chinese `rqsj` puts formatted datetime directly at #1 with translation disabled
        for ch in "rqsj".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        let snap_rqsj = rt.snapshot();
        assert!(snap_rqsj.candidates[0].text.contains('年') && snap_rqsj.candidates[0].text.contains(':'));
        assert_eq!(snap_rqsj.translation_status, "disabled");
        rt.reset_composition();

        // 3. Chinese locale-qualified shortcut `sjde` -> German time (`HH:MM Uhr`) at #1
        for ch in "sjde".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        let snap_sjde = rt.snapshot();
        assert!(snap_sjde.candidates[0].text.ends_with(" Uhr"));
        assert_eq!(snap_sjde.candidates[0].annotation, "DE");
        rt.reset_composition();

        // 4. Switch to English mode: `date` keeps `date` at #1, shows English date & German target date
        rt.handle_key(&key_special("Shift", false, false));
        for ch in "date".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        let snap_date = rt.snapshot();
        assert_eq!(snap_date.candidates[0].text, "date");
        assert!(snap_date.candidates.iter().any(|c| c.text.contains(", 20")));
        assert!(snap_date.candidates.iter().any(|c| c.annotation == "DE"));
        rt.reset_composition();

        // 5. English `datetime` puts formatted English datetime at #1
        for ch in "datetime".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        let snap_dt = rt.snapshot();
        assert!(snap_dt.candidates[0].text.contains("AM") || snap_dt.candidates[0].text.contains("PM"));
        assert_eq!(snap_dt.translation_status, "disabled");
        rt.reset_composition();

        // 6. Native multilingual trigger `fecha` (Spanish) & colon command `:date-fr` (French)
        for ch in "fecha".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        let snap_es = rt.snapshot();
        assert!(snap_es.candidates.iter().any(|c| c.text.contains(" de ") && c.annotation == "ES"));
        rt.reset_composition();

        for ch in ":date-fr".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        let snap_fr = rt.snapshot();
        assert_eq!(snap_fr.candidates[0].annotation, "FR");
        assert_eq!(snap_fr.translation_status, "disabled");
    }

    #[test]
    fn clipboard_history_records_dedups_pins_and_clears_unpinned() {
        let mut cfg = AppConfig::default();
        cfg.clipboard_history_enabled = true;
        cfg.clipboard_max_items = 10;
        let mut rt = ImeRuntime::new_in_memory(cfg);

        let l1 = rt.record_clipboard("text", "Hello Keyling", "", "Safari");
        assert_eq!(l1.len(), 1);
        let id1 = l1[0].id.clone();

        let l2 = rt.record_clipboard("text", "Second snippet", "", "WeChat");
        assert_eq!(l2.len(), 2);

        // Deduplicate identical text
        let l3 = rt.record_clipboard("text", "Hello Keyling", "", "Notes");
        assert_eq!(l3.len(), 2);

        // Pin first item -> floats to top and survives clear_unpinned
        let pinned_list = rt.toggle_clipboard_pin(&id1);
        assert_eq!(pinned_list[0].id, id1);
        assert!(pinned_list[0].pinned);

        let cleared = rt.clear_clipboard(false);
        assert_eq!(cleared.len(), 1);
        assert_eq!(cleared[0].id, id1);

        // Delete pinned explicitly
        let empty = rt.delete_clipboard_item(&id1);
        assert!(empty.is_empty());

        // Disabled toggle ignores new recordings
        let mut disabled_cfg = rt.config.clone();
        disabled_cfg.clipboard_history_enabled = false;
        rt.update_config(disabled_cfg);
        assert!(rt.record_clipboard("text", "ignored", "", "Test").is_empty());
    }

    #[test]
    fn candidates_per_page_and_down_arrow_or_backtick_expand_work() {
        let mut cfg = AppConfig::default();
        cfg.network_enabled = false;
        cfg.candidates_per_page = 4;
        let mut rt = ImeRuntime::new_in_memory(cfg);

        // Single consonant `s` yields plenty of candidates (> 4)
        rt.handle_key(&key_char("s"));
        let s1 = rt.snapshot();
        assert_eq!(s1.page_size, 4);
        assert_eq!(s1.candidates.len(), 4);
        assert!(!s1.expanded);

        // Press Down Arrow in horizontal mode -> immediately expands candidate grid
        let r_down = rt.handle_key(&key_special("Down", false, false));
        assert!(r_down.snapshot.expanded);
        assert_eq!(r_down.snapshot.grid_columns, 4);
        assert!(r_down.snapshot.candidates.len() > 4);

        // Apple-style expanded grid: ONLY active Row 0 has indices 1..=4; Row 1+ have index 0!
        let row0_indices: Vec<usize> = r_down.snapshot.candidates[..4]
            .iter()
            .map(|c| c.index)
            .collect();
        assert_eq!(row0_indices, vec![1, 2, 3, 4]);
        assert!(r_down.snapshot.candidates[4..].iter().all(|c| c.index == 0));

        // Pressing digit `9` when row_columns == 4 must NOT commit an out-of-row candidate
        let r_oob = rt.handle_key(&key_char("9"));
        assert!(r_oob.commit_text.is_none());
        assert!(r_oob.snapshot.expanded);

        // Press Down Arrow again while expanded -> moves focus to Row 1 and shifts 1..=4 onto Row 1!
        let r_row1 = rt.handle_key(&key_special("Down", false, false));
        assert!(r_row1.snapshot.expanded);
        assert_eq!(r_row1.snapshot.selected_index, 4);
        assert!(r_row1.snapshot.candidates[..4].iter().all(|c| c.index == 0));
        let row1_end = r_row1.snapshot.candidates.len().min(8);
        let row1_indices: Vec<usize> = r_row1.snapshot.candidates[4..row1_end]
            .iter()
            .map(|c| c.index)
            .collect();
        assert_eq!(row1_indices, (1..=(row1_end - 4)).collect::<Vec<_>>());
        let expected_row1_col2 = r_row1.snapshot.candidates[5].text.clone();

        // Press Up Arrow from Row 1 -> returns to Row 0 (still expanded), then Up again -> collapses
        let r_back_row0 = rt.handle_key(&key_special("Up", false, false));
        assert!(r_back_row0.snapshot.expanded);
        assert_eq!(r_back_row0.snapshot.selected_index, 0);
        let r_up = rt.handle_key(&key_special("Up", false, false));
        assert!(!r_up.snapshot.expanded);
        assert_eq!(r_up.snapshot.candidates.len(), 4);

        // Default backtick shortcut `` ` `` toggles expand/collapse cleanly
        let r_bt_on = rt.handle_key(&key_char("`"));
        assert!(r_bt_on.snapshot.expanded);
        let r_bt_off = rt.handle_key(&key_char("`"));
        assert!(!r_bt_off.snapshot.expanded);

        // Expand, move to Row 1, and press digit `2` -> commits Row 1 Col 2!
        rt.handle_key(&key_special("Down", false, false));
        rt.handle_key(&key_special("Down", false, false));
        let r_pick_row1 = rt.handle_key(&key_char("2"));
        assert_eq!(r_pick_row1.commit_text.as_deref(), Some(expected_row1_col2.as_str()));

        // Reconfigure candidates_per_page > 9 -> strictly clamped to 9
        rt.handle_key(&key_char("s"));
        let mut cfg15 = rt.config.clone();
        cfg15.candidates_per_page = 15;
        rt.update_config(cfg15);
        let s9 = rt.snapshot();
        assert_eq!(s9.page_size, 9);
        assert_eq!(s9.grid_columns, 9);
        assert_eq!(s9.candidates.len(), 9.min(s9.all_candidate_count));
        assert!(s9.candidates.iter().all(|c| c.index <= 9));
    }

    #[test]
    fn disabling_english_mode_forces_chinese_and_ignores_switch_shortcut() {
        let mut cfg = AppConfig::default();
        cfg.network_enabled = false;
        cfg.input_mode = InputMode::English;
        let mut rt = ImeRuntime::new_in_memory(cfg);
        assert_eq!(rt.config.input_mode, InputMode::English);

        // Turn off English input mode -> immediately forces Chinese mode
        let mut zh_only = rt.config.clone();
        zh_only.enable_english_mode = false;
        rt.update_config(zh_only);
        assert_eq!(rt.config.input_mode, InputMode::Chinese);

        // Shift tap must NOT be intercepted and must NOT toggle into English
        let r_shift = rt.handle_key(&key_special("Shift", false, false));
        assert!(!r_shift.handled);
        assert_eq!(rt.config.input_mode, InputMode::Chinese);
        assert!(r_shift.snapshot.status_toast.is_none());

        // Custom switch shortcut (e.g. Ctrl+Space) is also passed through untouched
        let mut custom_cfg = rt.config.clone();
        custom_cfg.shortcuts.switch_language = "Ctrl+Space".to_string();
        rt.update_config(custom_cfg);
        let r_cs = rt.handle_key(&key_special("Space", false, true));
        assert!(!r_cs.handled);
        assert_eq!(rt.config.input_mode, InputMode::Chinese);

        // Normal Chinese typing continues working seamlessly
        for ch in "zhongguo".chars() {
            let r = rt.handle_key(&key_char(&ch.to_string()));
            assert!(r.handled);
        }
        assert_eq!(rt.snapshot().candidates[0].text, "中国");
    }

    #[test]
    fn polyphone_reading_disambiguates_live_session_preview_across_languages_and_shuangpin() {
        let mut cfg = AppConfig::default();
        cfg.network_enabled = false;
        cfg.learning_target_lang = "en".to_string();
        let mut rt = ImeRuntime::new_in_memory(cfg);

        // Helper: navigate candidate bar until `target_char` is highlighted
        let select_word = |rt: &mut ImeRuntime, target_word: &str| {
            for _ in 0..30 {
                let s = rt.snapshot();
                if s.candidates
                    .get(s.selected_index)
                    .map(|c| c.text == target_word)
                    .unwrap_or(false)
                {
                    return;
                }
                let before_page = s.page;
                let before_sel = s.selected_index;
                rt.handle_key(&key_special("Right", false, false));
                let after = rt.snapshot();
                if after.selected_index == before_sel && after.page == before_page {
                    rt.handle_key(&key_char("=")); // next page
                }
            }
            panic!("could not locate '{}' in session candidates", target_word);
        };

        // 1. Type `yue` -> navigate to `乐` -> preview MUST be `music` (with `selected_translation_query == "音乐"`), NEVER `happy`!
        for ch in "yue".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        select_word(&mut rt, "乐");
        let snap_yue_en = rt.snapshot();
        assert_eq!(snap_yue_en.selected_candidate_reading, "yue");
        assert_eq!(snap_yue_en.selected_translation_query, "音乐");
        let prev_yue_en = snap_yue_en.translation_preview.expect("乐(yue) preview");
        assert_eq!(prev_yue_en.primary_translation, "music");
        assert_eq!(prev_yue_en.ipa, "/ˈmjuːzɪk/");
        assert!(prev_yue_en.meaning.contains("yuè"));

        // Switch target language to Japanese (`ja`) on the fly -> `音楽` (`ongaku`)!
        let mut ja_cfg = rt.config.clone();
        ja_cfg.learning_target_lang = "ja".to_string();
        rt.update_config(ja_cfg);
        for ch in "yue".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        select_word(&mut rt, "乐");
        let prev_yue_ja = rt.snapshot().translation_preview.expect("乐(yue) -> ja");
        assert_eq!(prev_yue_ja.primary_translation, "音楽");
        assert_eq!(prev_yue_ja.ipa, "ongaku");
        rt.reset_composition();

        // 2. Now type `le` -> navigate to `乐` -> preview MUST be `楽しい` in Japanese & `happy` in English (zero cache bleed!)
        for ch in "le".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        select_word(&mut rt, "乐");
        let snap_le_ja = rt.snapshot();
        assert_eq!(snap_le_ja.selected_candidate_reading, "le");
        assert_eq!(snap_le_ja.selected_translation_query, "快乐");
        assert_eq!(
            snap_le_ja.translation_preview.unwrap().primary_translation,
            "楽しい"
        );
        rt.reset_composition();

        // 3. Xiaohe Shuangpin (`yt` = `yue`) -> `乐` -> `音楽` (Japanese) / `musique` (French)!
        let mut sp_fr_cfg = rt.config.clone();
        sp_fr_cfg.pinyin_scheme = PinyinScheme::Xiaohe;
        sp_fr_cfg.learning_target_lang = "fr".to_string();
        rt.update_config(sp_fr_cfg);
        for ch in "yt".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        select_word(&mut rt, "乐");
        let snap_sp_fr = rt.snapshot();
        assert_eq!(snap_sp_fr.selected_candidate_reading, "yue");
        assert_eq!(
            snap_sp_fr.translation_preview.unwrap().primary_translation,
            "musique"
        );
    }

    #[test]
    fn fuzzy_virtual_syllable_display_preedit_spaces_cleanly_in_session() {
        let mut cfg = AppConfig::default();
        cfg.network_enabled = false;
        cfg.fuzzy_pinyin.eng_ong = true;
        cfg.fuzzy_pinyin.r_l = true;
        let mut rt = ImeRuntime::new_in_memory(cfg);

        for (raw, expected_display) in [
            ("fongkuang", "fong kuang"),
            ("suaige", "suai ge"),
            ("lenlei", "len lei"),
        ] {
            rt.reset_composition();
            for ch in raw.chars() {
                rt.handle_key(&key_char(&ch.to_string()));
            }
            assert_eq!(rt.snapshot().display_preedit, expected_display);
        }
    }

    #[test]
    fn fuzzy_polyphone_reading_disambiguation_partial_commit_and_custom_mapping_session_work() {
        let mut cfg = AppConfig::default();
        cfg.network_enabled = false;
        cfg.learning_target_lang = "en".to_string();
        cfg.fuzzy_pinyin.l_n = true;
        cfg.fuzzy_pinyin.r_y = true;
        cfg.fuzzy_pinyin.eng_ong = true;
        cfg.fuzzy_pinyin.custom_rules = llime_engine::parse_custom_fuzzy_rules_text(
            "fong->feng # one-way dialect\n^k>q # one-way initial",
        );
        let mut rt = ImeRuntime::new_in_memory(cfg);

        // 1. JSON config roundtrip preserves all 31 booleans + custom_rules
        let cfg_json = serde_json::to_string(&rt.config).unwrap();
        let decoded_cfg: AppConfig = serde_json::from_str(&cfg_json).unwrap();
        assert!(decoded_cfg.fuzzy_pinyin.r_y);
        assert!(decoded_cfg.fuzzy_pinyin.eng_ong);
        assert_eq!(decoded_cfg.fuzzy_pinyin.custom_rules.len(), 2);
        assert!(!decoded_cfg.fuzzy_pinyin.custom_rules[0].bidirectional);

        // Helper: navigate candidate bar until `target_word` is highlighted
        let select_word = |rt: &mut ImeRuntime, target_word: &str| {
            for _ in 0..40 {
                let s = rt.snapshot();
                if s.candidates
                    .get(s.selected_index)
                    .map(|c| c.text == target_word)
                    .unwrap_or(false)
                {
                    return;
                }
                let before_page = s.page;
                let before_sel = s.selected_index;
                rt.handle_key(&key_special("Right", false, false));
                let after = rt.snapshot();
                if after.selected_index == before_sel && after.page == before_page {
                    rt.handle_key(&key_char("="));
                }
            }
            panic!("could not locate '{}' in fuzzy session candidates", target_word);
        };

        // 2. Fuzzy polyphone `ne` (via `l <-> n` -> `le`) -> `乐` MUST keep reading `le` (`happy`), NEVER `yue` (`music`)!
        for ch in "ne".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        select_word(&mut rt, "乐");
        let snap_ne = rt.snapshot();
        assert_eq!(snap_ne.selected_candidate_reading, "le");
        assert_eq!(
            snap_ne.translation_preview.expect("乐(le) via ne").primary_translation,
            "happy"
        );
        rt.reset_composition();

        // 3. Fuzzy polyphone `rue` (via `r <-> y` -> `yue`) -> `乐` MUST keep reading `yue` (`music`), NEVER `le` (`happy`)!
        for ch in "rue".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        select_word(&mut rt, "乐");
        let snap_rue = rt.snapshot();
        assert_eq!(snap_rue.selected_candidate_reading, "yue");
        assert_eq!(
            snap_rue.translation_preview.expect("乐(yue) via rue").primary_translation,
            "music"
        );
        rt.reset_composition();

        // 4. Partial prefix commit on a length-changing fuzzy phrase (`zongguoxuexi`: `zongguo` 7B -> `中国` `zhongguo` 8B)
        //    must slice raw `preedit` by the typed 7 bytes (`zongguo`), leaving `"xuexi"` cleanly!
        for ch in "zongguoxuexi".chars() {
            rt.handle_key(&key_char(&ch.to_string()));
        }
        select_word(&mut rt, "中国");
        let partial = rt.handle_key(&key_special("Space", false, false));
        assert_eq!(partial.commit_text.as_deref(), Some("中国"));
        assert_eq!(partial.snapshot.preedit, "xuexi");
        assert_eq!(partial.snapshot.candidates[0].text, "学习");
        let final_commit = rt.handle_key(&key_special("Space", false, false));
        assert_eq!(final_commit.commit_text.as_deref(), Some("学习"));
    }

    fn key_typed_char(ch: char) -> KeyEvent {
        let s = ch.to_string();
        KeyEvent {
            key: s.clone(),
            text: s,
            shift: ch.is_ascii_uppercase(),
            ctrl: false,
            alt: false,
            cmd: false,
            is_modifier_tap: false,
        }
    }

    #[test]
    fn chinese_mode_uppercase_mixed_case_capture_commit_and_bzhan_work() {
        let mut cfg = AppConfig::default();
        cfg.network_enabled = false;
        let mut rt = ImeRuntime::new_in_memory(cfg);

        // 1. Shift+B, o, o, k in Chinese mode captures uppercase into preedit ("Book"), NEVER dumping 'B'!
        for ch in "Book".chars() {
            let r = rt.handle_key(&key_typed_char(ch));
            assert!(r.handled, "keystroke {:?} must be captured in Chinese mode", ch);
            assert!(r.commit_text.is_none());
        }
        let s_book = rt.snapshot();
        assert_eq!(s_book.preedit, "Book");
        assert_eq!(s_book.display_preedit, "Book");
        assert_eq!(s_book.candidates[0].text, "Book");

        // Space commits #1 ("Book")
        let r_space = rt.handle_key(&key_special("Space", false, false));
        assert_eq!(r_space.commit_text.as_deref(), Some("Book"));
        assert!(r_space.snapshot.preedit.is_empty());

        // Enter commits exact raw preedit ("Book")
        for ch in "Book".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        let r_enter = rt.handle_key(&key_special("Return", false, false));
        assert_eq!(r_enter.commit_text.as_deref(), Some("Book"));
        assert!(r_enter.snapshot.preedit.is_empty());

        // Digit 1..9 selects exact capitalized completion candidate
        for ch in "Boo".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        let first_completion = rt.snapshot().candidates[0].text.clone();
        assert!(first_completion.starts_with("Boo"));
        let r_digit1 = rt.handle_key(&key_char("1"));
        assert_eq!(r_digit1.commit_text.as_deref(), Some(first_completion.as_str()));

        // 2. Mixed-case / acronym identifiers (`iPhone`, `GitHub`, `API`) preserve exact case at #1
        for (word, expected_ipa) in [
            ("iPhone", "/ˈaɪˌfoʊn/"),
            ("GitHub", "/ˈɡɪtˌhʌb/"),
            ("API", "/ˌeɪpiːˈaɪ/"),
        ] {
            for ch in word.chars() {
                let r = rt.handle_key(&key_typed_char(ch));
                assert!(r.handled);
            }
            let snap = rt.snapshot();
            assert_eq!(snap.preedit, word);
            assert_eq!(snap.display_preedit, word);
            assert_eq!(snap.candidates[0].text, word);
            if let Some(ref prev) = snap.translation_preview {
                assert_eq!(prev.ipa, expected_ipa);
            }
            let r_c = rt.handle_key(&key_special("Space", false, false));
            assert_eq!(r_c.commit_text.as_deref(), Some(word));
        }

        // 3. Mixed Latin-Hanzi Chinese lexicon entry `Bzhan` -> `B站`
        for ch in "Bzhan".chars() {
            let r = rt.handle_key(&key_typed_char(ch));
            assert!(r.handled);
        }
        let s_bzhan = rt.snapshot();
        assert_eq!(s_bzhan.preedit, "Bzhan");
        assert!(
            s_bzhan.candidates.iter().any(|c| c.text == "B站"),
            "expected B站 in candidates for Bzhan, got {:?}",
            s_bzhan.candidates
        );
        if s_bzhan.candidates[0].text == "B站" {
            assert_eq!(s_bzhan.source_lang, "zh-CN");
            assert_eq!(s_bzhan.learning_target_lang, "en");
            let r_bz = rt.handle_key(&key_special("Space", false, false));
            assert_eq!(r_bz.commit_text.as_deref(), Some("B站"));
        } else {
            let idx = s_bzhan
                .candidates
                .iter()
                .position(|c| c.text == "B站")
                .unwrap();
            let r_bz = rt.select_candidate_by_index(idx);
            assert_eq!(r_bz.commit_text.as_deref(), Some("B站"));
        }

        // 4. Case-insensitive partial prefix commit preserves exact case on remaining suffix (`ZhongguoGitHub` -> `中国` + `GitHub`)
        rt.preedit = "ZhongguoGitHub".to_string();
        rt.preedit_cursor = rt.preedit.len();
        rt.source_candidates = vec![Candidate {
            text: "中国".to_string(),
            pinyin: "zhongguo".to_string(),
            reading_pinyin: "zhongguo".to_string(),
            score: 50.0,
            kind: CandidateKind::Chinese,
            bilingual: None,
        }];
        rt.selected_source_idx = 0;
        let partial_commit = rt.take_selected_commit_text();
        assert_eq!(partial_commit.as_deref(), Some("中国"));
        assert_eq!(rt.preedit, "GitHub");
        assert_eq!(rt.snapshot().candidates[0].text, "GitHub");
        let rem_commit = rt.handle_key(&key_special("Space", false, false));
        assert_eq!(rem_commit.commit_text.as_deref(), Some("GitHub"));
    }

    #[test]
    fn chinese_mode_lowercase_english_xiaohe_shuangpin_and_mixed_toggle_work() {
        let mut cfg = AppConfig::default();
        cfg.network_enabled = false;
        let mut rt = ImeRuntime::new_in_memory(cfg);

        let select_word = |rt: &mut ImeRuntime, target_word: &str| {
            for _ in 0..30 {
                let s = rt.snapshot();
                if s.candidates
                    .get(s.selected_index)
                    .map(|c| c.text == target_word)
                    .unwrap_or(false)
                {
                    return;
                }
                let before_page = s.page;
                let before_sel = s.selected_index;
                rt.handle_key(&key_special("Right", false, false));
                let after = rt.snapshot();
                if after.selected_index == before_sel && after.page == before_page {
                    rt.handle_key(&key_char("="));
                }
            }
            panic!("could not locate '{}' in Chinese session candidates", target_word);
        };

        // 1. Lowercase `book` & `hello` in Full Pinyin Chinese mode surface English candidates + bidirectional preview
        for ch in "book".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        select_word(&mut rt, "book");
        let sb = rt.snapshot();
        assert_eq!(sb.source_lang, "en");
        assert_eq!(sb.learning_target_lang, "zh-CN");
        assert_eq!(
            sb.translation_preview.as_ref().unwrap().primary_translation,
            "书"
        );
        assert_eq!(sb.translation_preview.as_ref().unwrap().ipa, "/bʊk/");
        let r_book = rt.handle_key(&key_special("Space", false, false));
        assert_eq!(r_book.commit_text.as_deref(), Some("book"));

        for ch in "hello".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        select_word(&mut rt, "hello");
        let sh = rt.snapshot();
        assert_eq!(sh.source_lang, "en");
        assert_eq!(sh.learning_target_lang, "zh-CN");
        assert_eq!(
            sh.translation_preview.as_ref().unwrap().primary_translation,
            "你好"
        );
        let hello_ipa = &sh.translation_preview.as_ref().unwrap().ipa;
        assert!(
            hello_ipa.starts_with('/') && hello_ipa.ends_with("loʊ/"),
            "expected English IPA for hello, got {:?}",
            hello_ipa
        );
        let r_hello = rt.handle_key(&key_special("Space", false, false));
        assert_eq!(r_hello.commit_text.as_deref(), Some("hello"));

        // 2. Xiaohe Shuangpin `Book` & `book`
        let mut xh_cfg = rt.config.clone();
        xh_cfg.pinyin_scheme = PinyinScheme::Xiaohe;
        rt.update_config(xh_cfg);

        for ch in "Book".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        let s_xh_cap = rt.snapshot();
        assert_eq!(s_xh_cap.preedit, "Book");
        assert_eq!(s_xh_cap.display_preedit, "Book");
        assert_eq!(s_xh_cap.candidates[0].text, "Book");
        assert_eq!(
            s_xh_cap
                .translation_preview
                .as_ref()
                .unwrap()
                .primary_translation,
            "书"
        );
        assert_eq!(s_xh_cap.translation_preview.as_ref().unwrap().ipa, "/bʊk/");
        assert_eq!(
            rt.handle_key(&key_special("Space", false, false))
                .commit_text
                .as_deref(),
            Some("Book")
        );

        for ch in "Book".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        assert_eq!(
            rt.handle_key(&key_special("Return", false, false))
                .commit_text
                .as_deref(),
            Some("Book")
        );

        for ch in "book".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        select_word(&mut rt, "book");
        let s_xh_low = rt.snapshot();
        assert_eq!(s_xh_low.source_lang, "en");
        assert_eq!(
            s_xh_low
                .translation_preview
                .as_ref()
                .unwrap()
                .primary_translation,
            "书"
        );
        assert_eq!(
            rt.handle_key(&key_special("Space", false, false))
                .commit_text
                .as_deref(),
            Some("book")
        );

        // 3. Disabling `enable_chinese_mixed_english` suppresses mixed English completions while Enter keeps raw preedit
        let mut off_cfg = rt.config.clone();
        off_cfg.pinyin_scheme = PinyinScheme::FullPinyin;
        off_cfg.enable_chinese_mixed_english = false;
        rt.update_config(off_cfg);

        for ch in "hello".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        assert!(
            !rt.snapshot().candidates.iter().any(|c| c.text == "hello"),
            "mixed English completions must be disabled when enable_chinese_mixed_english is false"
        );
        rt.reset_composition();

        for ch in "Book".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        assert_eq!(
            rt.handle_key(&key_special("Return", false, false))
                .commit_text
                .as_deref(),
            Some("Book")
        );
    }

    #[test]
    fn chinese_mode_english_candidate_bidirectional_preview_tab_and_vocab_bookmark_work() {
        let mut cfg = AppConfig::default();
        cfg.network_enabled = false;
        cfg.learning_target_lang = "en".to_string();
        cfg.english_target_lang = "zh-CN".to_string();
        let mut rt = ImeRuntime::new_in_memory(cfg);

        // 1. Highlighting `Book` in Chinese mode resolves ("en", "zh-CN") + `/bʊk/` + `书 / 预订`
        for ch in "Book".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        let s = rt.snapshot();
        assert_eq!(s.candidates[0].text, "Book");
        assert_eq!(s.source_lang, "en");
        assert_eq!(s.learning_target_lang, "zh-CN");
        assert_eq!(s.selected_translation_query, "Book");
        assert_eq!(s.selected_translation_query_lang, "en");
        assert_eq!(s.translation_status, "ready");
        let prev = s.translation_preview.as_ref().expect("Book preview");
        assert_eq!(prev.primary_translation, "书");
        assert!(prev.all_translations.iter().any(|t| t == "预订"));
        assert_eq!(prev.ipa, "/bʊk/");

        // 2. Shift+Tab bookmarks `Book -> 书` under ("en", "zh-CN")
        let r_bm = rt.handle_key(&key_special("Tab", true, false));
        assert!(r_bm.snapshot.is_current_in_vocab);
        assert!(r_bm.snapshot.candidates[0].is_in_vocab);
        rt.storage.flush();
        let vocab = rt.list_vocab();
        assert_eq!(vocab.len(), 1);
        assert_eq!(vocab[0].source_word, "Book");
        assert_eq!(vocab[0].target_word, "书");
        assert_eq!(vocab[0].source_lang, "en");
        assert_eq!(vocab[0].target_lang, "zh-CN");
        assert_eq!(vocab[0].ipa, "/bʊk/");

        // Shift+Tab again removes bookmark cleanly
        let r_unbm = rt.handle_key(&key_special("Tab", true, false));
        assert!(!r_unbm.snapshot.is_current_in_vocab);
        assert!(!r_unbm.snapshot.candidates[0].is_in_vocab);
        rt.storage.flush();
        assert!(rt.list_vocab().is_empty());

        // 3. Tab switches to Chinese target translations ("书", "预订"); Space commits "书" & triggers auto-vocab
        rt.config.enable_vocab_book = true;
        let r_tab = rt.handle_key(&key_special("Tab", false, false));
        assert!(r_tab.snapshot.target_language_focused);
        assert!(r_tab.snapshot.show_learning_card);
        assert_eq!(r_tab.snapshot.candidates[0].text, "书");
        assert!(!r_tab.snapshot.candidates[0].annotation.is_empty());

        let r_commit_zh = rt.handle_key(&key_special("Space", false, false));
        assert_eq!(r_commit_zh.commit_text.as_deref(), Some("书"));
        rt.storage.flush();
        let auto_vocab = rt.list_vocab();
        assert_eq!(auto_vocab.len(), 1);
        assert_eq!(auto_vocab[0].source_word, "Book");
        assert_eq!(auto_vocab[0].target_word, "书");
        assert_eq!(auto_vocab[0].source_lang, "en");
        assert_eq!(auto_vocab[0].target_lang, "zh-CN");

        // 4. Effective target fallback: if `english_target_lang` is "none", falls back to `zh-CN` when learning "en", or to foreign `learning_target_lang` (e.g. "ja")
        let mut fallback_zh_cfg = rt.config.clone();
        fallback_zh_cfg.enable_vocab_book = false;
        fallback_zh_cfg.english_target_lang = "none".to_string();
        fallback_zh_cfg.learning_target_lang = "en".to_string();
        rt.update_config(fallback_zh_cfg);
        for ch in "Book".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        assert_eq!(rt.snapshot().learning_target_lang, "zh-CN");
        assert_eq!(
            rt.snapshot()
                .translation_preview
                .as_ref()
                .unwrap()
                .primary_translation,
            "书"
        );
        rt.reset_composition();

        let mut fallback_ja_cfg = rt.config.clone();
        fallback_ja_cfg.english_target_lang = "none".to_string();
        fallback_ja_cfg.learning_target_lang = "ja".to_string();
        rt.update_config(fallback_ja_cfg);
        for ch in "Book".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        let s_ja = rt.snapshot();
        assert_eq!(s_ja.source_lang, "en");
        assert_eq!(s_ja.learning_target_lang, "ja");
        assert_eq!(s_ja.translation_status, "offline_not_found");
        rt.reset_composition();

        // 5. External offline neural injection & online async direction ("en" -> "zh-CN") for unindexed English words in Chinese mode
        let mut restore_cfg = rt.config.clone();
        restore_cfg.english_target_lang = "zh-CN".to_string();
        restore_cfg.learning_target_lang = "en".to_string();
        rt.update_config(restore_cfg);

        for ch in "Twist".chars() {
            rt.handle_key(&key_typed_char(ch));
        }
        let inj = rt.inject_external_translation(
            "Twist",
            "en",
            "zh-CN",
            "扭转",
            "apple-offline-neural",
        );
        assert_eq!(inj.translation_status, "ready");
        let inj_prev = inj.translation_preview.expect("injected Twist preview");
        assert_eq!(inj_prev.primary_translation, "扭转");
        assert_eq!(inj_prev.ipa, "/twɪst/");
        rt.reset_composition();

        let mut online_cfg = AppConfig::default();
        online_cfg.network_enabled = true;
        let mut rt_online = ImeRuntime::new_in_memory(online_cfg);
        for ch in "Xylophonist".chars() {
            rt_online.handle_key(&key_typed_char(ch));
        }
        let s_loading = rt_online.snapshot();
        assert_eq!(s_loading.source_lang, "en");
        assert_eq!(s_loading.learning_target_lang, "zh-CN");
        assert_eq!(s_loading.selected_translation_query_lang, "en");
        assert_eq!(s_loading.translation_status, "loading");
        rt_online.reset_composition();
    }
}
