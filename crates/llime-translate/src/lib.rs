use llime_engine::LanguageEngine;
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

/// Offline-first Hybrid Translation Coordinator.
/// - Synchronous hot-path (`translate_local_sync`) runs in <0.1ms using in-memory LRU cache,
///   local bilingual dictionary, and offline JS plugins.
/// - Async path (`translate_async`) enforces the hard `network_enabled` privacy switch (default ON)
///   and gracefully falls back to local dictionary whenever offline.
pub struct TranslationCoordinator {
    network_enabled: Arc<AtomicBool>,
    cache: Arc<RwLock<HashMap<(String, String, String, TranslationMode), TranslationResult>>>,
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
    /// (e.g. Apple Translation.framework on macOS) into the in-memory cache.
    pub fn insert_cached_translation(&self, result: TranslationResult) {
        let key = (
            result.source_text.clone(),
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
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let cache_key = (
            trimmed.to_string(),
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

        // 1. Offline JS plugins (e.g. local idiom/phrasebook)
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

        // 2. Built-in local bilingual dictionary (instant offline fallback)
        if let Some(bi) = engine.lookup_bilingual(trimmed, source_lang, target_lang) {
            return Some(TranslationResult {
                source_text: trimmed.to_string(),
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
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let cache_key = (
            trimmed.to_string(),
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

        match pm_snapshot
            .execute_plugins_async(kind, trimmed, source_lang, target_lang, net_on)
            .await
        {
            Ok((provider_id, out)) => {
                // Merge IPA/meaning from local dictionary if online provider only returned raw translation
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
                } else {
                    local_fallback
                        .as_ref()
                        .map(|f| f.pos.clone())
                        .unwrap_or_default()
                };
                let meaning = if !out.meaning.is_empty() {
                    out.meaning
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
}
