use llime_engine::{DisambiguatedQuery, LanguageEngine, StaticLexicon};
use llime_plugin::{PluginKind, PluginManager};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum TranslationMode {
    Traditional,
    Ai,
}

impl Default for TranslationMode {
    fn default() -> Self {
        Self::Traditional
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranslationResult {
    pub source_text: String,
    #[serde(default)]
    pub source_reading: String,
    pub source_lang: String,
    pub target_lang: String,
    pub translations: Vec<String>,
    pub ipa: String,
    pub pos: String,
    pub meaning: String,
    pub example: String,
    pub polished: Option<String>,
    pub grammar_note: Option<String>,
    pub provider_id: String,
    pub mode: TranslationMode,
    pub from_cache: bool,
    pub is_offline_fallback: bool,
}

type CacheKey = (String, String, String, String, TranslationMode);

/// Offline-first Hybrid Translation Coordinator.
/// - Synchronous hot-path (`translate_local_sync_with_reading`) runs in <0.1ms using reading-isolated
///   in-memory cache, reading-indexed local bilingual/multilingual dictionaries, and offline JS plugins.
/// - Async path (`translate_with_reading_async`) disambiguates Chinese polyphones by Pinyin reading
///   across Traditional NMT (`Google Translate dj=1`, `MyMemory`) and AI LLMs (`OpenAI`, `Ollama`).
pub struct TranslationCoordinator {
    network_enabled: Arc<AtomicBool>,
    cache: Arc<RwLock<HashMap<CacheKey, TranslationResult>>>,
    plugins: Arc<RwLock<PluginManager>>,
}

impl Default for TranslationCoordinator {
    fn default() -> Self {
        Self::new(true, PluginManager::with_builtins())
    }
}

impl TranslationCoordinator {
    pub fn new(network_enabled: bool, plugins: PluginManager) -> Self {
        Self {
            network_enabled: Arc::new(AtomicBool::new(network_enabled)),
            cache: Arc::new(RwLock::new(HashMap::new())),
            plugins: Arc::new(RwLock::new(plugins)),
        }
    }

    pub fn is_network_enabled(&self) -> bool {
        self.network_enabled.load(Ordering::Relaxed)
    }

    pub fn set_network_enabled(&self, enabled: bool) {
        self.network_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn plugins(&self) -> &Arc<RwLock<PluginManager>> {
        &self.plugins
    }

    /// Inject a translation produced by a platform-native on-device neural engine
    /// (e.g. Apple Translation.framework or Mozilla Bergamot on macOS) into the reading-isolated cache.
    pub fn insert_cached_translation(&self, result: TranslationResult) {
        let reading_norm = StaticLexicon::normalize_reading_key(&result.source_reading);
        let key = (
            result.source_text.clone(),
            reading_norm,
            result.source_lang.clone(),
            result.target_lang.clone(),
            result.mode,
        );
        if let Ok(mut guard) = self.cache.write() {
            if guard.len() >= 1024 {
                guard.clear();
            }
            guard.insert(key, result);
        }
    }

    /// Pure in-memory synchronous lookup (<0.1ms, zero IO, zero network).
    pub fn translate_local_sync(
        &self,
        engine: &LanguageEngine,
        text: &str,
        source_lang: &str,
        target_lang: &str,
        mode: TranslationMode,
    ) -> Option<TranslationResult> {
        self.translate_local_sync_with_reading(engine, text, None, source_lang, target_lang, mode)
    }

    /// Reading-aware pure in-memory synchronous lookup (<0.1ms, zero IO, zero network).
    pub fn translate_local_sync_with_reading(
        &self,
        engine: &LanguageEngine,
        text: &str,
        reading_pinyin: Option<&str>,
        source_lang: &str,
        target_lang: &str,
        mode: TranslationMode,
    ) -> Option<TranslationResult> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let reading_key = reading_pinyin
            .map(StaticLexicon::normalize_reading_key)
            .unwrap_or_default();
        let cache_key = (
            trimmed.to_string(),
            reading_key.clone(),
            source_lang.to_string(),
            target_lang.to_string(),
            mode,
        );
        if let Ok(guard) = self.cache.read() {
            if let Some(hit) = guard.get(&cache_key) {
                let mut res = hit.clone();
                res.from_cache = true;
                return Some(res);
            }
        }

        let is_zh_polyphone_with_reading = source_lang.starts_with("zh")
            && !reading_key.is_empty()
            && engine.lexicon.polyphone_words.contains(trimmed);

        // For known Chinese polyphones with an active Pinyin reading, prioritize reading-indexed
        // local dictionary BEFORE reading-agnostic JS phrasebooks so `乐 (yue)` never gets overridden!
        if is_zh_polyphone_with_reading {
            if let Some(bi) =
                engine.lookup_bilingual_with_reading(trimmed, Some(&reading_key), source_lang, target_lang)
            {
                return Some(TranslationResult {
                    source_text: trimmed.to_string(),
                    source_reading: reading_key,
                    source_lang: source_lang.to_string(),
                    target_lang: target_lang.to_string(),
                    translations: bi.translations,
                    ipa: bi.ipa,
                    pos: bi.pos,
                    meaning: bi.meaning,
                    example: bi.example,
                    polished: None,
                    grammar_note: None,
                    provider_id: "local-dict".to_string(),
                    mode,
                    from_cache: false,
                    is_offline_fallback: !self.is_network_enabled(),
                });
            }
        }

        // 1. Offline JS plugins (e.g. local spoken idiom/phrasebook for fixed phrases)
        if !is_zh_polyphone_with_reading {
            if let Ok(pm) = self.plugins.read() {
                let kind = match mode {
                    TranslationMode::Traditional => PluginKind::Traditional,
                    TranslationMode::Ai => PluginKind::Ai,
                };
                if let Some((provider_id, out)) =
                    pm.execute_offline_js_plugins(kind, trimmed, source_lang, target_lang)
                {
                    return Some(TranslationResult {
                        source_text: trimmed.to_string(),
                        source_reading: reading_key,
                        source_lang: source_lang.to_string(),
                        target_lang: target_lang.to_string(),
                        translations: out.translations,
                        ipa: out.ipa,
                        pos: out.pos,
                        meaning: out.meaning,
                        example: out.example,
                        polished: out.polished,
                        grammar_note: out.grammar_note,
                        provider_id,
                        mode,
                        from_cache: false,
                        is_offline_fallback: !self.is_network_enabled(),
                    });
                }
            }
        }

        // 2. Built-in reading-aware local bilingual/multilingual dictionary (instant offline fallback)
        if let Some(bi) = engine.lookup_bilingual_with_reading(
            trimmed,
            if reading_key.is_empty() {
                None
            } else {
                Some(reading_key.as_str())
            },
            source_lang,
            target_lang,
        ) {
            return Some(TranslationResult {
                source_text: trimmed.to_string(),
                source_reading: reading_key,
                source_lang: source_lang.to_string(),
                target_lang: target_lang.to_string(),
                translations: bi.translations,
                ipa: bi.ipa,
                pos: bi.pos,
                meaning: bi.meaning,
                example: bi.example,
                polished: None,
                grammar_note: None,
                provider_id: "local-dict".to_string(),
                mode,
                from_cache: false,
                is_offline_fallback: !self.is_network_enabled(),
            });
        }

        None
    }

    /// Background async translation (invoked on Tokio worker, never on keystroke thread).
    /// Respects `network_enabled` privacy gate and caches online results for instant reuse.
    pub async fn translate_async(
        &self,
        local_fallback: Option<TranslationResult>,
        text: &str,
        source_lang: &str,
        target_lang: &str,
        mode: TranslationMode,
    ) -> Option<TranslationResult> {
        self.translate_with_reading_async(
            local_fallback,
            text,
            "",
            None,
            source_lang,
            target_lang,
            mode,
        )
        .await
    }

    /// Reading-aware background async translation supporting semantic-anchor NMT disambiguation
    /// and pronunciation-guided AI LLM translation across all target languages.
    #[allow(clippy::too_many_arguments)]
    pub async fn translate_with_reading_async(
        &self,
        local_fallback: Option<TranslationResult>,
        text: &str,
        reading_pinyin: &str,
        disambiguated: Option<&DisambiguatedQuery>,
        source_lang: &str,
        target_lang: &str,
        mode: TranslationMode,
    ) -> Option<TranslationResult> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let reading_key = StaticLexicon::normalize_reading_key(reading_pinyin);
        let cache_key = (
            trimmed.to_string(),
            reading_key.clone(),
            source_lang.to_string(),
            target_lang.to_string(),
            mode,
        );
        if let Ok(guard) = self.cache.read() {
            if let Some(hit) = guard.get(&cache_key) {
                let mut res = hit.clone();
                res.from_cache = true;
                return Some(res);
            }
        }

        let net_on = self.is_network_enabled();
        if !net_on {
            return local_fallback.map(|mut r| {
                r.is_offline_fallback = true;
                r
            });
        }

        let kind = match mode {
            TranslationMode::Traditional => PluginKind::Traditional,
            TranslationMode::Ai => PluginKind::Ai,
        };

        let pm_snapshot = {
            let Ok(guard) = self.plugins.read() else {
                return local_fallback;
            };
            guard.clone()
        };

        let (plugin_text, plugin_src_lang, ai_hint): (&str, &str, &str) = match (mode, disambiguated) {
            (TranslationMode::Traditional, Some(dq)) if !dq.nmt_query_text.is_empty() => (
                dq.nmt_query_text.as_str(),
                dq.nmt_query_lang.as_str(),
                "",
            ),
            (TranslationMode::Ai, Some(dq)) => (trimmed, source_lang, dq.ai_reading_hint.as_str()),
            _ => (trimmed, source_lang, ""),
        };

        // Guard against degenerate pivot (`en -> en`) if a Tier-2 rare polyphone pivoted to English while target IS English
        if plugin_src_lang.eq_ignore_ascii_case(target_lang) {
            if let Some(fb) = local_fallback {
                return Some(fb);
            }
        }

        match pm_snapshot
            .execute_plugins_with_hint_async(
                kind,
                plugin_text,
                ai_hint,
                plugin_src_lang,
                target_lang,
                net_on,
            )
            .await
        {
            Ok((provider_id, out)) => {
                // Merge IPA/POS/meaning from disambiguated sense or local dictionary when online provider omitted them
                let ipa = if !out.ipa.is_empty() {
                    out.ipa
                } else {
                    local_fallback
                        .as_ref()
                        .map(|f| f.ipa.clone())
                        .unwrap_or_default()
                };
                let pos = if !out.pos.is_empty() {
                    out.pos
                } else if let Some(dq) = disambiguated.filter(|d| !d.pos_hint.is_empty()) {
                    dq.pos_hint.clone()
                } else {
                    local_fallback
                        .as_ref()
                        .map(|f| f.pos.clone())
                        .unwrap_or_default()
                };
                let meaning = if !out.meaning.is_empty() {
                    out.meaning
                } else if let Some(dq) = disambiguated.filter(|d| !d.meaning_hint.is_empty()) {
                    dq.meaning_hint.clone()
                } else {
                    local_fallback
                        .as_ref()
                        .map(|f| f.meaning.clone())
                        .unwrap_or_default()
                };
                let example = if !out.example.is_empty() {
                    out.example
                } else {
                    local_fallback
                        .as_ref()
                        .map(|f| f.example.clone())
                        .unwrap_or_default()
                };

                let result = TranslationResult {
                    source_text: trimmed.to_string(),
                    source_reading: reading_key,
                    source_lang: source_lang.to_string(),
                    target_lang: target_lang.to_string(),
                    translations: out.translations,
                    ipa,
                    pos,
                    meaning,
                    example,
                    polished: out.polished,
                    grammar_note: out.grammar_note,
                    provider_id,
                    mode,
                    from_cache: false,
                    is_offline_fallback: false,
                };
                if let Ok(mut guard) = self.cache.write() {
                    if guard.len() >= 1024 {
                        guard.clear();
                    }
                    guard.insert(cache_key, result.clone());
                }
                Some(result)
            }
            Err(_) => local_fallback.map(|mut r| {
                r.is_offline_fallback = true;
                r
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_first_local_translation_and_privacy_fallback() {
        let engine = LanguageEngine::with_mock_data();
        let coord = TranslationCoordinator::default();
        assert!(coord.is_network_enabled());

        // Instant sync lookup from local bilingual dictionary
        let hit = coord
            .translate_local_sync(&engine, "学习", "zh-CN", "en", TranslationMode::Traditional)
            .unwrap();
        assert_eq!(hit.translations[0], "study");
        assert_eq!(hit.ipa, "/ˈstʌdi/");

        // Disable network -> offline mode strictly degrades to local dict without sockets
        coord.set_network_enabled(false);
        assert!(!coord.is_network_enabled());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let res = rt
            .block_on(coord.translate_async(
                Some(hit.clone()),
                "学习",
                "zh-CN",
                "en",
                TranslationMode::Traditional,
            ))
            .unwrap();
        assert!(res.is_offline_fallback);
        assert_eq!(res.translations[0], "study");
    }

    #[test]
    fn reading_isolated_cache_and_polyphone_multilingual_lookup_never_bleed() {
        let engine = LanguageEngine::with_mock_data();
        let coord = TranslationCoordinator::default();

        // 1. `乐` typed as `yue` vs `le` in English, Japanese, Korean, French, German, Spanish, Russian, zh-TW
        let yue_en = coord
            .translate_local_sync_with_reading(&engine, "乐", Some("yue"), "zh-CN", "en", TranslationMode::Traditional)
            .unwrap();
        assert_eq!(yue_en.translations[0], "music");
        assert!(!yue_en.translations.iter().any(|t| t.eq_ignore_ascii_case("happy")));

        let le_en = coord
            .translate_local_sync_with_reading(&engine, "乐", Some("le"), "zh-CN", "en", TranslationMode::Traditional)
            .unwrap();
        assert_eq!(le_en.translations[0], "happy");
        assert!(!le_en.translations.iter().any(|t| t.eq_ignore_ascii_case("music")));

        let yue_ja = coord
            .translate_local_sync_with_reading(&engine, "乐", Some("yue"), "zh-CN", "ja", TranslationMode::Traditional)
            .unwrap();
        assert_eq!(yue_ja.translations[0], "音楽");
        assert_eq!(yue_ja.ipa, "ongaku");

        let le_ja = coord
            .translate_local_sync_with_reading(&engine, "乐", Some("le"), "zh-CN", "ja", TranslationMode::Traditional)
            .unwrap();
        assert_eq!(le_ja.translations[0], "楽しい");

        // 2. Injecting an external/cached translation for `("乐", "le")` MUST NOT pollute `("乐", "yue")`!
        coord.insert_cached_translation(TranslationResult {
            source_text: "乐".to_string(),
            source_reading: "le".to_string(),
            source_lang: "zh-CN".to_string(),
            target_lang: "fr".to_string(),
            translations: vec!["heureux-cached".to_string()],
            ipa: String::new(),
            pos: "adj.".to_string(),
            meaning: String::new(),
            example: String::new(),
            polished: None,
            grammar_note: None,
            provider_id: "test-cache".to_string(),
            mode: TranslationMode::Traditional,
            from_cache: false,
            is_offline_fallback: false,
        });

        let cached_le_fr = coord
            .translate_local_sync_with_reading(&engine, "乐", Some("le"), "zh-CN", "fr", TranslationMode::Traditional)
            .unwrap();
        assert_eq!(cached_le_fr.translations[0], "heureux-cached");

        let fresh_yue_fr = coord
            .translate_local_sync_with_reading(&engine, "乐", Some("yue"), "zh-CN", "fr", TranslationMode::Traditional)
            .unwrap();
        assert_eq!(fresh_yue_fr.translations[0], "musique");
    }
}
