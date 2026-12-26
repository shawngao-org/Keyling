use crate::dat::DoubleArrayTrie;
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

pub const MOCK_LEXICON_TSV: &str = include_str!("../../../data/mock_lexicon.tsv");
pub const MODERN_LEXICON_TSV: &str = include_str!("../../../data/modern_lexicon.tsv");
pub const MOCK_BIGRAMS_TSV: &str = include_str!("../../../data/mock_bigrams.tsv");
pub const BASE_CHARS_TSV: &str = include_str!("../../../data/base_chars.tsv");
pub const IDIOMATIC_PHRASES_TSV: &str = include_str!("../../../data/idiomatic_phrases.tsv");
pub const ENGLISH_CORE_TSV: &str = include_str!("../../../data/english_core.tsv");
pub const POLYPHONE_READINGS_TSV: &str = include_str!("../../../data/polyphone_readings.tsv");
/// Embedded 230k+ calibrated Simplified Chinese extended lexicon (MIT / Apache-2.0 / THUOCL open corpora).
pub const ZH_LEXICON_EXT_TSV_GZ: &[u8] = include_bytes!("../../../data/zh_lexicon_ext.tsv.gz");
/// Embedded 80k+ statistical Simplified Chinese word bigram language model (Apache-2.0 / MIT open corpora).
pub const ZH_BIGRAMS_TSV_GZ: &[u8] = include_bytes!("../../../data/zh_bigrams.tsv.gz");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BilingualInfo {
    pub source_word: String,
    pub translations: Vec<String>,
    pub ipa: String,
    pub pos: String,
    pub meaning: String,
    pub example: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PolyphoneSenseMeta {
    pub word: String,
    pub toneless_pinyin: String,
    pub tone_pinyin: String,
    pub semantic_anchor_zh: String,
    pub pos: String,
    pub meaning_zh: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisambiguatedQuery {
    /// Normalized toneless joined reading (e.g. `"yue"`, `"hang"`, `"tonghang"`).
    pub reading_key: String,
    /// Unambiguous query text for Traditional NMT engines (`"音乐"` for `("乐", "yue")`, or original text).
    pub nmt_query_text: String,
    /// Source language for `nmt_query_text` (`"zh-CN"`, or `"en"` when pivoting a rare CC-CEDICT polyphone).
    pub nmt_query_lang: String,
    /// Pronunciation & sense disambiguation note for AI LLM prompts.
    pub ai_reading_hint: String,
    /// Reading-specific Chinese meaning gloss (e.g. `"[yuè] 音乐；乐曲；五音"`).
    pub meaning_hint: String,
    /// Reading-specific part-of-speech if known.
    pub pos_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LexiconEntry {
    pub id: u32,
    pub word: String,
    pub pinyin_syllables: Vec<String>,
    pub pinyin_joined: String,
    pub initials: String,
    pub freq: u32,
    pub bilingual: Option<BilingualInfo>,
}

/// Gboard Personal Dictionary entry (`shortcut\tword\tlocale`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GboardDictEntry {
    pub shortcut: String,
    pub word: String,
    pub locale: String,
}

/// Parse Google Gboard personal dictionary TSV (`shortcut\tword\tlocale`).
pub fn parse_gboard_tsv(content: &str) -> Vec<GboardDictEntry> {
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('\t').collect();
        if cols.len() >= 2 {
            let shortcut = cols[0].trim().to_ascii_lowercase();
            let word = cols[1].trim().to_string();
            let locale = cols
                .get(2)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "zh-CN".to_string());
            if !shortcut.is_empty() && !word.is_empty() {
                out.push(GboardDictEntry {
                    shortcut,
                    word,
                    locale,
                });
            }
        }
    }
    out
}

/// Export entries to Google Gboard Personal Dictionary TSV format.
pub fn export_gboard_tsv(entries: &[GboardDictEntry]) -> String {
    let mut out = String::from("# Gboard Dictionary version:1\n");
    for e in entries {
        out.push_str(&format!("{}\t{}\t{}\n", e.shortcut, e.word, e.locale));
    }
    out
}

/// Immutable static dictionary indexed with Double-Array Tries for <0.1ms lookups.
#[derive(Debug, Clone)]
pub struct StaticLexicon {
    pub entries: Vec<LexiconEntry>,
    pub pinyin_dat: DoubleArrayTrie,
    pub initial_dat: DoubleArrayTrie,
    pub english_dat: DoubleArrayTrie,
    pub zh_to_en: HashMap<String, BilingualInfo>,
    /// Reading-specific Chinese -> English dictionary: `(word, toneless_pinyin_joined) -> BilingualInfo`.
    pub zh_reading_to_en: HashMap<(String, String), BilingualInfo>,
    /// Reading-specific Chinese -> Multilingual dictionary: `(word, toneless_pinyin_joined, target_lang_norm) -> BilingualInfo`.
    pub zh_reading_multilingual: HashMap<(String, String, String), BilingualInfo>,
    /// Reading-specific tone & semantic anchor table for polyphone disambiguation across online/offline NMT & AI.
    pub polyphone_meta: HashMap<(String, String), PolyphoneSenseMeta>,
    /// Set of Chinese characters/words with multiple distinct toneless Pinyin readings.
    pub polyphone_words: HashSet<String>,
    /// `(word, toneless_pinyin_joined) -> tone_marked_pinyin` (e.g. `("乐", "yue") -> "yuè"`).
    pub cedict_readings: HashMap<(String, String), String>,
    /// Simplified -> Traditional word/char mapping harvested from CC-CEDICT for `zh-TW` / `zh-Hant` support.
    pub simp_to_trad: HashMap<String, String>,
    pub en_to_zh: HashMap<String, BilingualInfo>,
    /// Chinese word/character -> tone-marked Pinyin (from CC-CEDICT + fallback Pinyin table)
    /// so English -> Chinese learners always see authentic Pinyin (e.g. `wǒ néng shuō shén me`)!
    pub zh_to_pinyin: Arc<HashMap<String, String>>,
    /// English word frequency map (for ranking English mode candidates cleanly).
    pub en_word_freq: HashMap<String, u32>,
    /// Lexicographically sorted curated English core `(lowercase_word, freq)` pairs for O(log N) top-K prefix search.
    en_core_sorted: Vec<(String, u32)>,
    /// Compact interned word -> u32 ID table for zero-allocation O(1) Viterbi bigram lookups.
    pub word_to_id: HashMap<String, u32>,
    /// Packed `((prev_id as u64) << 32) | (next_id as u64)` -> statistical bigram weight (`f32`).
    pub packed_bigrams: HashMap<u64, f32>,
    pub word_freq: HashMap<String, u32>,
    /// True log(total_corpus_frequency) for mathematically exact negative log-prob Viterbi scoring.
    pub log_total_freq: f64,
}

impl StaticLexicon {
    /// Load the built-in Mock bilingual lexicon, modern 2020s overlay, full common Hanzi base table, and N-gram bigrams.
    pub fn load_mock() -> Self {
        Self::build_lexicon_internal(
            MOCK_LEXICON_TSV,
            Some(MODERN_LEXICON_TSV),
            BASE_CHARS_TSV,
            MOCK_BIGRAMS_TSV,
            None,
            None,
            None,
            None,
            None,
        )
    }

    /// Load full production lexicon combining:
    /// 1. Curated bilingual Mock + Modern 2020s CS/AI/Everyday lexicon
    /// 2. Official Google AOSP PinyinIME 65,105-word dictionary (plain or .gz)
    /// 3. Embedded 360,000+ calibrated Simplified Chinese extended lexicon (Rime Wanxiang CC-BY-4.0, 8,105 standard chars, THUOCL Sogou domains, Jieba, phrase-pinyin)
    /// 4. Optional periodically synced multi-source community lexicon (`community_synced_lexicon.tsv.gz` + custom `.dict.yaml`/`.tsv`)
    /// 5. Embedded 130,000+ statistical & phrase-transition Chinese Bigram Language Model
    /// 6. Official MDBG CC-CEDICT 125k bilingual dictionary (plain or .gz)
    pub fn load_with_external_dicts(
        google_pinyin_path: Option<&Path>,
        cedict_path: Option<&Path>,
    ) -> Self {
        Self::load_with_all_dicts(google_pinyin_path, cedict_path, None)
    }

    pub fn load_with_all_dicts(
        google_pinyin_path: Option<&Path>,
        cedict_path: Option<&Path>,
        community_synced_path: Option<&Path>,
    ) -> Self {
        let google_txt = google_pinyin_path.and_then(read_text_or_gz);
        let cedict_txt = cedict_path.and_then(read_text_or_gz);
        let community_txt = community_synced_path.and_then(read_text_or_gz);
        let ext_lex_txt = decompress_gz_bytes(ZH_LEXICON_EXT_TSV_GZ);
        let ext_bg_txt = decompress_gz_bytes(ZH_BIGRAMS_TSV_GZ);
        Self::build_lexicon_internal(
            MOCK_LEXICON_TSV,
            Some(MODERN_LEXICON_TSV),
            BASE_CHARS_TSV,
            MOCK_BIGRAMS_TSV,
            google_txt.as_deref(),
            cedict_txt.as_deref(),
            ext_lex_txt.as_deref(),
            community_txt.as_deref(),
            ext_bg_txt.as_deref(),
        )
    }

    pub fn from_tsv(lexicon_tsv: &str, bigrams_tsv: &str) -> Self {
        Self::build_lexicon_internal(lexicon_tsv, None, "", bigrams_tsv, None, None, None, None, None)
    }

    pub fn from_tsv_with_base_chars(
        lexicon_tsv: &str,
        base_chars_tsv: &str,
        bigrams_tsv: &str,
    ) -> Self {
        Self::build_lexicon_internal(
            lexicon_tsv,
            None,
            base_chars_tsv,
            bigrams_tsv,
            None,
            None,
            None,
            None,
            None,
        )
    }

    pub fn build_lexicon(
        lexicon_tsv: &str,
        base_chars_tsv: &str,
        bigrams_tsv: &str,
        google_pinyin_txt: Option<&str>,
        cedict_txt: Option<&str>,
    ) -> Self {
        Self::build_lexicon_internal(
            lexicon_tsv,
            None,
            base_chars_tsv,
            bigrams_tsv,
            google_pinyin_txt,
            cedict_txt,
            None,
            None,
            None,
        )
    }

    /// Zero-allocation O(1) statistical bigram lookup (`prev_word -> next_word`).
    #[inline]
    pub fn bigram_weight(&self, prev: &str, next: &str) -> Option<f64> {
        let &pid = self.word_to_id.get(prev)?;
        let &nid = self.word_to_id.get(next)?;
        let key = ((pid as u64) << 32) | (nid as u64);
        self.packed_bigrams.get(&key).map(|&w| w as f64)
    }

    /// Resolve reading-aware bilingual gloss lazily so we don't clone 300k `BilingualInfo` structs during lexicon startup.
    #[inline]
    pub fn bilingual_for(&self, entry: &LexiconEntry) -> Option<BilingualInfo> {
        if let Some(ref bi) = entry.bilingual {
            Some(bi.clone())
        } else {
            self.lookup_zh_bilingual(&entry.word, Some(&entry.pinyin_joined), "en")
        }
    }

    /// Normalize a raw Pinyin reading string into a compact toneless key (`"yīn'yuè"` / `"yin yue"` -> `"yinyue"`).
    pub fn normalize_reading_key(raw_reading: &str) -> String {
        raw_reading
            .trim()
            .to_ascii_lowercase()
            .replace("u:", "v")
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .collect()
    }

    /// Normalize target language code (`"en-US"` -> `"en"`, `"zh-TW"` / `"zh-Hant"` -> `"zh-tw"`, `"jp"` -> `"ja"`, etc.).
    pub fn normalize_target_lang(code: &str) -> String {
        match code.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "en-gb" => "en".to_string(),
            "ja" | "jp" => "ja".to_string(),
            "ko" | "kr" => "ko".to_string(),
            "fr" | "fr-fr" => "fr".to_string(),
            "de" | "de-de" => "de".to_string(),
            "es" | "es-es" => "es".to_string(),
            "ru" | "ru-ru" => "ru".to_string(),
            "zh-tw" | "zh-hk" | "zh-hant" | "tw" => "zh-tw".to_string(),
            "zh" | "zh-cn" | "zh-hans" | "cn" => "zh-cn".to_string(),
            other => other.to_string(),
        }
    }

    /// Convert Simplified Chinese text into Traditional Chinese using longest-match over CC-CEDICT `(simp -> trad)`.
    pub fn to_traditional_chinese(&self, text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let n = chars.len();
        let mut out = String::with_capacity(text.len());
        let mut i = 0usize;
        while i < n {
            if !is_cjk_char(chars[i]) {
                out.push(chars[i]);
                i += 1;
                continue;
            }
            let max_span = (n - i).min(5);
            let mut matched = false;
            for span in (1..=max_span).rev() {
                let slice: String = chars[i..i + span].iter().collect();
                if let Some(trad) = self.simp_to_trad.get(&slice) {
                    out.push_str(trad);
                    i += span;
                    matched = true;
                    break;
                }
            }
            if !matched {
                out.push(chars[i]);
                i += 1;
            }
        }
        out
    }

    /// Reading-aware local Chinese -> Target Language dictionary lookup (`en`, `ja`, `ko`, `fr`, `de`, `es`, `ru`, `zh-TW`).
    pub fn lookup_zh_bilingual(
        &self,
        word: &str,
        reading_pinyin: Option<&str>,
        target_lang: &str,
    ) -> Option<BilingualInfo> {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            return None;
        }
        let target = Self::normalize_target_lang(target_lang);
        let reading_norm = reading_pinyin
            .map(Self::normalize_reading_key)
            .filter(|s| !s.is_empty());

        if target == "en" {
            if let Some(ref r) = reading_norm {
                for cand_r in reading_key_variants(r).into_iter().flatten() {
                    if let Some(bi) = self.zh_reading_to_en.get(&(trimmed.to_string(), cand_r)) {
                        return Some(bi.clone());
                    }
                }
                // If this word is a known multi-reading polyphone and the specific typed reading has no local
                // English gloss, do NOT return a mismatched reading's translation!
                if self.polyphone_words.contains(trimmed) {
                    return None;
                }
            }
            return self.zh_to_en.get(trimmed).cloned();
        }

        // Multilingual local reading-specific lookup (`ja`, `ko`, `fr`, `de`, `es`, `ru`, `zh-tw`)
        if let Some(ref r) = reading_norm {
            for cand_r in reading_key_variants(r).into_iter().flatten() {
                if let Some(bi) =
                    self.zh_reading_multilingual
                        .get(&(trimmed.to_string(), cand_r, target.clone()))
                {
                    return Some(bi.clone());
                }
            }
        } else if !self.polyphone_words.contains(trimmed) && target == "zh-tw" {
            let trad = self.to_traditional_chinese(trimmed);
            let py = self.chinese_to_pinyin(trimmed);
            return Some(BilingualInfo {
                source_word: trimmed.to_string(),
                translations: vec![trad],
                ipa: py,
                pos: String::new(),
                meaning: String::new(),
                example: String::new(),
            });
        }

        if target == "zh-tw" && !self.polyphone_words.contains(trimmed) {
            let trad = self.to_traditional_chinese(trimmed);
            let py = self.chinese_to_pinyin(trimmed);
            return Some(BilingualInfo {
                source_word: trimmed.to_string(),
                translations: vec![trad],
                ipa: py,
                pos: String::new(),
                meaning: String::new(),
                example: String::new(),
            });
        }

        None
    }

    /// Build a disambiguated cross-language translation query for online/offline NMT and AI LLMs
    /// so polyphonic characters/words (e.g. `乐` `yue` -> `音乐` vs `le` -> `快乐`, `行` `hang` -> `行业`,
    /// `觉` `jiao` -> `睡觉`, `同行` `tonghang` -> `同业者`) translate into the exact reading's meaning in ANY language!
    pub fn disambiguate_zh_query(
        &self,
        word: &str,
        reading_pinyin: Option<&str>,
    ) -> DisambiguatedQuery {
        let trimmed = word.trim();
        let raw_reading = reading_pinyin.unwrap_or("").trim();
        let reading_norm = Self::normalize_reading_key(raw_reading);

        if !reading_norm.is_empty() {
            for cand_r in reading_key_variants(&reading_norm).into_iter().flatten() {
                if let Some(meta) = self.polyphone_meta.get(&(trimmed.to_string(), cand_r.clone())) {
                    let query_zh = if !meta.semantic_anchor_zh.is_empty() {
                        meta.semantic_anchor_zh.clone()
                    } else {
                        trimmed.to_string()
                    };
                    let ai_hint = format!(
                        " (Mandarin pronunciation: [{}]; sense: {})",
                        meta.tone_pinyin, meta.meaning_zh
                    );
                    return DisambiguatedQuery {
                        reading_key: cand_r,
                        nmt_query_text: query_zh,
                        nmt_query_lang: "zh-CN".to_string(),
                        ai_reading_hint: ai_hint,
                        meaning_hint: meta.meaning_zh.clone(),
                        pos_hint: meta.pos.clone(),
                    };
                }
            }

            // Tier-2 fallback for any rarer CC-CEDICT polyphonic word/char not in `polyphone_meta`:
            // pivot via its exact reading-specific CC-CEDICT English gloss!
            if self.polyphone_words.contains(trimmed) {
                for cand_r in reading_key_variants(&reading_norm).into_iter().flatten() {
                    if let Some(bi) = self.zh_reading_to_en.get(&(trimmed.to_string(), cand_r.clone())) {
                        if let Some(first_en) = bi.translations.first() {
                            let tone = self
                                .cedict_readings
                                .get(&(trimmed.to_string(), cand_r.clone()))
                                .cloned()
                                .unwrap_or_else(|| cand_r.clone());
                            let meaning = format!("[{}] {}", tone, bi.translations.join("; "));
                            let ai_hint = format!(
                                " (Mandarin pronunciation: [{}]; sense: {})",
                                tone,
                                bi.translations.join("; ")
                            );
                            return DisambiguatedQuery {
                                reading_key: cand_r,
                                nmt_query_text: first_en.clone(),
                                nmt_query_lang: "en".to_string(),
                                ai_reading_hint: ai_hint,
                                meaning_hint: meaning,
                                pos_hint: bi.pos.clone(),
                            };
                        }
                    }
                }
            }

            // Multi-word sentence or normal word with known Pinyin reading: pass reading hint to AI LLMs
            let spaced_tone = self
                .cedict_readings
                .get(&(trimmed.to_string(), reading_norm.clone()))
                .cloned()
                .unwrap_or_else(|| raw_reading.to_string());
            let ai_hint = if !spaced_tone.is_empty() {
                format!(" (Mandarin Pinyin: [{}])", spaced_tone)
            } else {
                String::new()
            };
            return DisambiguatedQuery {
                reading_key: reading_norm,
                nmt_query_text: trimmed.to_string(),
                nmt_query_lang: "zh-CN".to_string(),
                ai_reading_hint: ai_hint,
                meaning_hint: String::new(),
                pos_hint: String::new(),
            };
        }

        DisambiguatedQuery {
            reading_key: String::new(),
            nmt_query_text: trimmed.to_string(),
            nmt_query_lang: "zh-CN".to_string(),
            ai_reading_hint: String::new(),
            meaning_hint: String::new(),
            pos_hint: String::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_lexicon_internal(
        lexicon_tsv: &str,
        modern_lexicon_tsv: Option<&str>,
        base_chars_tsv: &str,
        bigrams_tsv: &str,
        google_pinyin_txt: Option<&str>,
        cedict_txt: Option<&str>,
        ext_lexicon_txt: Option<&str>,
        community_synced_txt: Option<&str>,
        ext_bigrams_txt: Option<&str>,
    ) -> Self {
        let mut entries = Vec::new();
        let mut zh_to_en = HashMap::new();
        let mut zh_reading_to_en: HashMap<(String, String), BilingualInfo> = HashMap::new();
        let mut zh_reading_multilingual: HashMap<(String, String, String), BilingualInfo> = HashMap::new();
        let mut polyphone_meta: HashMap<(String, String), PolyphoneSenseMeta> = HashMap::new();
        let mut polyphone_words: HashSet<String> = HashSet::new();
        let mut simp_to_trad: HashMap<String, String> = builtin_simp_to_trad_seed();
        let mut curated_zh_words: HashSet<String> = HashSet::new();
        let mut en_to_zh = HashMap::new();
        let mut zh_to_pinyin: HashMap<String, String> = HashMap::new();
        // (word, toneless_pinyin_joined) -> tone-marked Pinyin from CC-CEDICT (disambiguates polyphones like 说 shuo1 vs shui4!)
        let mut cedict_readings: HashMap<(String, String), String> = HashMap::new();
        let mut cedict_pinyin_entries: Vec<(String, Vec<String>)> = Vec::new();
        let mut en_word_freq: HashMap<String, u32> = HashMap::new();
        let mut word_freq = HashMap::new();
        let mut seen_word_pinyin: HashSet<(String, String)> = HashSet::new();

        // Pre-warm the 125k offline English IPA map during lexicon load (off the keystroke hot path)
        crate::ipa::warm_up_english_ipa();

        // 0. Parse CC-CEDICT first as base bilingual map + reading-indexed polyphone senses + tone-marked Chinese Pinyin index
        if let Some(cedict) = cedict_txt {
            parse_cedict_into(
                cedict,
                &mut zh_to_en,
                &mut zh_reading_to_en,
                &mut polyphone_words,
                &mut simp_to_trad,
                &mut en_to_zh,
                &mut zh_to_pinyin,
                &mut cedict_readings,
                &mut cedict_pinyin_entries,
            );
        }

        // 0b. Overlay curated idiomatic spoken Chinese -> natural English phrases (highest priority!)
        parse_idiomatic_phrases_into(
            IDIOMATIC_PHRASES_TSV,
            &mut zh_to_en,
            &mut en_to_zh,
            &mut curated_zh_words,
        );

        // 0c. Overlay curated high-frequency English core vocabulary (with IPA, POS, Chinese glosses)
        parse_english_core_into(ENGLISH_CORE_TSV, &mut en_to_zh, &mut en_word_freq);

        // 1. Curated high-frequency bilingual entries (highest priority metadata with IPA & examples)
        for line in lexicon_tsv.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = trimmed.split('\t').collect();
            if cols.len() < 3 {
                continue;
            }
            let word = cols[0].trim().to_string();
            let pinyin_raw = cols[1].trim().to_ascii_lowercase();
            // Scale curated frequencies cleanly onto Google's corpus scale (x10)
            let freq: u32 = cols[2].trim().parse::<u32>().unwrap_or(5000).saturating_mul(10);

            let pinyin_syllables: Vec<String> = pinyin_raw
                .split('\'')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();
            let pinyin_joined: String = pinyin_syllables.concat();
            let initials: String = pinyin_syllables
                .iter()
                .filter_map(|s| s.chars().next())
                .collect();

            let bilingual = if cols.len() >= 4 && !cols[3].trim().is_empty() {
                let translations: Vec<String> = cols[3]
                    .split('|')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                let ipa = cols.get(4).map(|s| s.trim().to_string()).unwrap_or_default();
                let pos = cols.get(5).map(|s| s.trim().to_string()).unwrap_or_default();
                let meaning = cols.get(6).map(|s| s.trim().to_string()).unwrap_or_default();
                let example = cols.get(7).map(|s| s.trim().to_string()).unwrap_or_default();
                curated_zh_words.insert(word.clone());
                let bi = BilingualInfo {
                    source_word: word.clone(),
                    translations,
                    ipa,
                    pos,
                    meaning,
                    example,
                };
                zh_reading_to_en.insert((word.clone(), pinyin_joined.clone()), bi.clone());
                Some(bi)
            } else {
                zh_reading_to_en
                    .get(&(word.clone(), pinyin_joined.clone()))
                    .or_else(|| zh_to_en.get(&word))
                    .cloned()
            };

            let id = entries.len() as u32;
            seen_word_pinyin.insert((word.clone(), pinyin_joined.clone()));
            word_freq
                .entry(word.clone())
                .and_modify(|f: &mut u32| *f = (*f).max(freq))
                .or_insert(freq);

            if let Some(ref bi) = bilingual {
                // Keep curated idiomatic overrides (e.g. 笑死 -> hilarious) if already set
                zh_to_en.entry(word.clone()).or_insert_with(|| bi.clone());
                for tr in &bi.translations {
                    let key = tr.to_ascii_lowercase();
                    en_to_zh.entry(key).or_insert_with(|| BilingualInfo {
                        source_word: tr.clone(),
                        translations: vec![word.clone()],
                        // Never copy English IPA onto a Chinese target; Pinyin is resolved from `zh_to_pinyin`
                        ipa: String::new(),
                        pos: bi.pos.clone(),
                        meaning: String::new(),
                        example: String::new(),
                    });
                }
            }

            entries.push(LexiconEntry {
                id,
                word,
                pinyin_syllables,
                pinyin_joined,
                initials,
                freq,
                bilingual,
            });
        }

        // 2. Official Google AOSP PinyinIME 65,105-word frequency dictionary
        // Format: `<word> <float_freq> <is_gbk_flag> <syl1> [<syl2> ...]`
        // If a word was already added from `mock_lexicon.tsv`, upgrade its frequency to Google's
        // true corpus frequency while preserving curated IPA/POS/example metadata!
        let mut entry_index_by_key: HashMap<(String, String), usize> = entries
            .iter()
            .enumerate()
            .map(|(i, e)| ((e.word.clone(), e.pinyin_joined.clone()), i))
            .collect();

        if let Some(google) = google_pinyin_txt {
            for line in google.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                let mut parts = trimmed.split_whitespace();
                let Some(word_raw) = parts.next() else { continue };
                let Some(freq_raw) = parts.next() else { continue };
                let Some(gbk_raw) = parts.next() else { continue };
                let syls: Vec<String> = parts.map(|s| s.to_ascii_lowercase()).collect();
                if syls.is_empty() {
                    continue;
                }
                let raw_f: f64 = freq_raw.parse().unwrap_or(1.0);
                let is_gbk: u8 = gbk_raw.parse().unwrap_or(0);
                let word = word_raw.to_string();
                let pinyin_joined = syls.concat();
                if !pinyin_joined.is_ascii() {
                    continue;
                }
                // Preserve full Google corpus frequency ordering (scaled x10); keep lower-frequency GBK
                // characters on later pages instead of dropping them so every character remains typeable!
                let min_floor = if is_gbk == 0 { 10 } else { 3 };
                let freq = ((raw_f * 10.0).round() as u32).max(min_floor);

                if let Some(&existing_idx) = entry_index_by_key.get(&(word.clone(), pinyin_joined.clone())) {
                    // Use Google's real corpus frequency whenever it is more accurate than the mock placeholder
                    entries[existing_idx].freq = freq;
                    word_freq.insert(word, freq);
                    continue;
                }

                seen_word_pinyin.insert((word.clone(), pinyin_joined.clone()));
                let initials: String = syls.iter().filter_map(|s| s.chars().next()).collect();
                let id = entries.len() as u32;
                entry_index_by_key.insert((word.clone(), pinyin_joined.clone()), entries.len());
                word_freq
                    .entry(word.clone())
                    .and_modify(|f: &mut u32| *f = (*f).max(freq))
                    .or_insert(freq);
                entries.push(LexiconEntry {
                    id,
                    word,
                    pinyin_syllables: syls,
                    pinyin_joined,
                    initials,
                    freq,
                    bilingual: None,
                });
            }
        }

        // 2b. Extended 360k+ calibrated Simplified Chinese lexicon + optional periodically synced community lexicon
        for source_txt in [ext_lexicon_txt, community_synced_txt].into_iter().flatten() {
            for (word, syls, freq) in parse_universal_chinese_lexicon_lines(source_txt, 1.0, 140) {
                let pinyin_joined = syls.concat();
                if pinyin_joined.is_empty() || !pinyin_joined.is_ascii() {
                    continue;
                }
                let key = (word.clone(), pinyin_joined.clone());
                if let Some(&existing_idx) = entry_index_by_key.get(&key) {
                    if freq > entries[existing_idx].freq {
                        entries[existing_idx].freq = freq;
                    }
                    word_freq
                        .entry(word)
                        .and_modify(|f: &mut u32| *f = (*f).max(freq))
                        .or_insert(freq);
                    continue;
                }
                seen_word_pinyin.insert(key.clone());
                let initials: String = syls.iter().filter_map(|s| s.chars().next()).collect();
                let id = entries.len() as u32;
                entry_index_by_key.insert(key, entries.len());
                word_freq
                    .entry(word.clone())
                    .and_modify(|f: &mut u32| *f = (*f).max(freq))
                    .or_insert(freq);
                entries.push(LexiconEntry {
                    id,
                    word,
                    pinyin_syllables: syls,
                    pinyin_joined,
                    initials,
                    freq,
                    bilingual: None,
                });
            }
        }

        // 2c. Curated Modern 2020s CS/AI/Internet/Everyday overlay (`modern_lexicon.tsv`):
        //     Applied AFTER Google 2012 & `zh_lexicon_ext` with `.max(freq)` so modern 2020s colloquial/tech
        //     terms (e.g. `笑死` vs archaic `小厮`, `二维码`, `朋友圈`, `性价比`, `大模型`, `跟手`, `不跟手`)
        //     are NEVER downgraded back to 2012 frequencies!
        if let Some(modern_txt) = modern_lexicon_tsv {
            for line in modern_txt.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                let cols: Vec<&str> = trimmed.split('\t').collect();
                if cols.len() < 3 {
                    continue;
                }
                let word = cols[0].trim().to_string();
                let pinyin_raw = cols[1].trim().to_ascii_lowercase();
                let freq: u32 = cols[2].trim().parse::<u32>().unwrap_or(5000).saturating_mul(10);
                let pinyin_syllables: Vec<String> = pinyin_raw
                    .split('\'')
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .collect();
                if pinyin_syllables.is_empty() {
                    continue;
                }
                let pinyin_joined = pinyin_syllables.concat();
                let initials: String = pinyin_syllables
                    .iter()
                    .filter_map(|s| s.chars().next())
                    .collect();

                if cols.len() >= 4 && !cols[3].trim().is_empty() {
                    let translations: Vec<String> = cols[3]
                        .split('|')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    let ipa = cols.get(4).map(|s| s.trim().to_string()).unwrap_or_default();
                    let pos = cols.get(5).map(|s| s.trim().to_string()).unwrap_or_default();
                    let meaning = cols.get(6).map(|s| s.trim().to_string()).unwrap_or_default();
                    let example = cols.get(7).map(|s| s.trim().to_string()).unwrap_or_default();
                    let bi = BilingualInfo {
                        source_word: word.clone(),
                        translations,
                        ipa,
                        pos,
                        meaning,
                        example,
                    };
                    curated_zh_words.insert(word.clone());
                    zh_reading_to_en.insert((word.clone(), pinyin_joined.clone()), bi.clone());
                    zh_to_en.entry(word.clone()).or_insert_with(|| bi.clone());
                    for tr in &bi.translations {
                        let key = tr.to_ascii_lowercase();
                        en_to_zh.entry(key).or_insert_with(|| BilingualInfo {
                            source_word: tr.clone(),
                            translations: vec![word.clone()],
                            ipa: String::new(),
                            pos: bi.pos.clone(),
                            meaning: String::new(),
                            example: String::new(),
                        });
                    }
                }

                let key = (word.clone(), pinyin_joined.clone());
                if let Some(&existing_idx) = entry_index_by_key.get(&key) {
                    if freq > entries[existing_idx].freq {
                        entries[existing_idx].freq = freq;
                    }
                    word_freq
                        .entry(word)
                        .and_modify(|f: &mut u32| *f = (*f).max(freq))
                        .or_insert(freq);
                    continue;
                }
                seen_word_pinyin.insert(key.clone());
                let id = entries.len() as u32;
                entry_index_by_key.insert(key, entries.len());
                word_freq
                    .entry(word.clone())
                    .and_modify(|f: &mut u32| *f = (*f).max(freq))
                    .or_insert(freq);
                entries.push(LexiconEntry {
                    id,
                    word,
                    pinyin_syllables,
                    pinyin_joined,
                    initials,
                    freq,
                    bilingual: None,
                });
            }
        }

        // 3. Complete common single-character Hanzi table covering all 410+ Mandarin syllables
        // When Google 65k is loaded, use conservative fallback frequencies so base_chars only fills gaps.
        let has_google = google_pinyin_txt.is_some();
        for line in base_chars_tsv.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((syl_raw, chars_raw)) = trimmed.split_once('\t') else {
                continue;
            };
            let syl = syl_raw.trim().to_ascii_lowercase();
            if syl.is_empty() {
                continue;
            }
            let initial: String = syl.chars().take(1).collect();
            for (rank, ch) in chars_raw.trim().chars().enumerate() {
                if ch.is_whitespace() || ch.is_ascii() {
                    continue;
                }
                let word = ch.to_string();
                if !seen_word_pinyin.insert((word.clone(), syl.clone())) {
                    continue;
                }
                let freq = if has_google {
                    2000u32.saturating_sub((rank as u32) * 100).max(200)
                } else {
                    82000u32.saturating_sub((rank as u32) * 2600).max(12000)
                };
                let id = entries.len() as u32;
                entry_index_by_key.insert((word.clone(), syl.clone()), entries.len());
                word_freq
                    .entry(word.clone())
                    .and_modify(|f: &mut u32| *f = (*f).max(freq))
                    .or_insert(freq);
                entries.push(LexiconEntry {
                    id,
                    word,
                    pinyin_syllables: vec![syl.clone()],
                    pinyin_joined: syl.clone(),
                    initials: initial.clone(),
                    freq,
                    bilingual: None,
                });
            }
        }

        // 4. Supplement with clean Simplified Chinese words & characters from CC-CEDICT (~60,000+ modern terms,
        //    idioms, CS/science compounds like `闭包`/`多态`/`元组`/`解耦`/`幂等`, and rare characters missing from
        //    Google's 2012 corpus), using conservative fallback frequencies so everyday high-freq ranking stays intact.
        for (word, syls) in cedict_pinyin_entries {
            let pinyin_joined = syls.concat();
            if !seen_word_pinyin.insert((word.clone(), pinyin_joined.clone())) {
                continue;
            }
            let char_len = syls.len();
            let freq: u32 = match char_len {
                1 => 8,
                2 => 65,
                3 => 55,
                _ => 45,
            };
            let initials: String = syls.iter().filter_map(|s| s.chars().next()).collect();
            let id = entries.len() as u32;
            entry_index_by_key.insert((word.clone(), pinyin_joined.clone()), entries.len());
            word_freq
                .entry(word.clone())
                .and_modify(|f: &mut u32| *f = (*f).max(freq))
                .or_insert(freq);
            entries.push(LexiconEntry {
                id,
                word,
                pinyin_syllables: syls,
                pinyin_joined,
                initials,
                freq,
                bilingual: None,
            });
        }

        // 4b. Authoritative Polyphone Disambiguation & Multilingual Sense Overlay (`data/polyphone_readings.tsv`):
        //     Populates reading-specific English + 7 foreign-language senses, semantic NMT anchors, tone-marked readings,
        //     and ensures every curated polyphone reading (`乐 yue`, `行 hang`, `觉 jiao`, `奇 ji`, `同行 tonghang/tongxing`, etc.)
        //     is present as a typeable Tier-2 `LexiconEntry` ahead of archaic GBK tail characters without displacing primary readings!
        let polyphone_lexicon_seeds = parse_polyphone_readings_into(
            POLYPHONE_READINGS_TSV,
            &mut zh_reading_to_en,
            &mut zh_reading_multilingual,
            &mut polyphone_meta,
            &mut polyphone_words,
            &mut cedict_readings,
        );
        for (word, syls, seed_freq) in polyphone_lexicon_seeds {
            let pinyin_joined = syls.concat();
            let effective_floor = if has_google {
                if syls.len() >= 2 {
                    420
                } else {
                    320
                }
            } else {
                seed_freq
            };
            let key = (word.clone(), pinyin_joined.clone());
            if let Some(&existing_idx) = entry_index_by_key.get(&key) {
                if entries[existing_idx].freq < effective_floor {
                    entries[existing_idx].freq = effective_floor;
                    word_freq
                        .entry(word)
                        .and_modify(|f: &mut u32| *f = (*f).max(effective_floor))
                        .or_insert(effective_floor);
                }
                continue;
            }
            seen_word_pinyin.insert(key.clone());
            let initials: String = syls.iter().filter_map(|s| s.chars().next()).collect();
            let id = entries.len() as u32;
            entry_index_by_key.insert(key, entries.len());
            word_freq
                .entry(word.clone())
                .and_modify(|f: &mut u32| *f = (*f).max(effective_floor))
                .or_insert(effective_floor);
            entries.push(LexiconEntry {
                id,
                word,
                pinyin_syllables: syls,
                pinyin_joined,
                initials,
                freq: effective_floor,
                bilingual: None,
            });
        }

        // Sort entries by frequency descending before building DATs so every bucket's
        // leading IDs are always the highest-frequency words (enabling O(1) top-K pruning!).
        let mut sorted_ids: Vec<usize> = (0..entries.len()).collect();
        sorted_ids.sort_by(|&a, &b| entries[b].freq.cmp(&entries[a].freq));

        // Build QWERTY `ü`-via-`u` aliases (`nv -> nu`, `lv -> lu`, `nue <-> nve`, `lue <-> lve`)
        // so standard keyboard typing like `nuhai` -> `女孩`, `nuren` -> `女人`, `nupengyou` -> `女朋友`,
        // `luse` -> `绿色`, `luyou` -> `旅游`, `falu`/`falv` -> `法律`, `gonglue`/`gonglve` -> `攻略` hits in O(1)!
        let mut qwerty_u_aliases: Vec<(String, u32)> = Vec::new();
        for &idx in &sorted_ids {
            let e = &entries[idx];
            if e.pinyin_syllables
                .iter()
                .any(|s| matches!(s.as_str(), "nv" | "lv" | "nue" | "lue" | "nve" | "lve"))
            {
                let u_alias: String = e
                    .pinyin_syllables
                    .iter()
                    .map(|s| match s.as_str() {
                        "nv" => "nu",
                        "lv" => "lu",
                        "nve" => "nue",
                        "lve" => "lue",
                        other => other,
                    })
                    .collect();
                if u_alias != e.pinyin_joined {
                    // For single chars, only alias reasonably common `ü` characters (`freq >= 100`, e.g. 女/绿/旅/律/率/虑/驴/铝/滤/履)
                    if e.pinyin_syllables.len() >= 2 || e.freq >= 100 {
                        qwerty_u_aliases.push((u_alias, e.id));
                    }
                }
                let v_alias: String = e
                    .pinyin_syllables
                    .iter()
                    .map(|s| match s.as_str() {
                        "nue" => "nve",
                        "lue" => "lve",
                        other => other,
                    })
                    .collect();
                if v_alias != e.pinyin_joined {
                    qwerty_u_aliases.push((v_alias, e.id));
                }
            }
        }

        let mut pinyin_pairs: Vec<(&str, u32)> = Vec::with_capacity(sorted_ids.len() + qwerty_u_aliases.len());
        for &idx in &sorted_ids {
            pinyin_pairs.push((entries[idx].pinyin_joined.as_str(), entries[idx].id));
        }
        for (alias, id) in &qwerty_u_aliases {
            pinyin_pairs.push((alias.as_str(), *id));
        }
        let pinyin_dat = DoubleArrayTrie::build(pinyin_pairs);

        let mut initial_pairs: Vec<(String, u32)> = Vec::new();
        for &idx in &sorted_ids {
            let e = &entries[idx];
            if !e.initials.is_empty() {
                initial_pairs.push((e.initials.clone(), e.id));
            }
            // Also index zh/ch/sh initialism variant (e.g., "zhg" -> 中国, "qsh" -> 确实)
            let rich_initials: String = e
                .pinyin_syllables
                .iter()
                .map(|s| {
                    if s.starts_with("zh") || s.starts_with("ch") || s.starts_with("sh") {
                        &s[..2]
                    } else if !s.is_empty() {
                        &s[..1]
                    } else {
                        ""
                    }
                })
                .collect();
            if rich_initials != e.initials && !rich_initials.is_empty() {
                initial_pairs.push((rich_initials, e.id));
            }
        }
        let initial_dat = DoubleArrayTrie::build(
            initial_pairs.iter().map(|(k, id)| (k.as_str(), *id)),
        );

        // Build compact English DAT combining curated English core words + bilingual glosses
        // (sorted by English frequency descending so top everyday English words appear first!)
        let mut english_map: HashMap<String, u32> =
            HashMap::with_capacity(en_word_freq.len() + en_to_zh.len());
        for (k, &f) in &en_word_freq {
            english_map.insert(k.clone(), f);
        }
        for en_key in en_to_zh.keys() {
            if en_key.is_ascii()
                && !en_key.is_empty()
                && en_key.len() <= 24
                && en_key.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-' || b == b'\'')
            {
                english_map
                    .entry(en_key.clone())
                    .or_insert_with(|| calibrate_fallback_english_freq(en_key));
            }
        }
        let mut english_sorted: Vec<(String, u32)> = english_map.into_iter().collect();
        english_sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let english_dat = DoubleArrayTrie::build(
            english_sorted.iter().map(|(k, f)| (k.as_str(), *f)),
        );
        let mut en_core_sorted: Vec<(String, u32)> =
            en_word_freq.iter().map(|(k, &f)| (k.clone(), f)).collect();
        en_core_sorted.sort_unstable_by(|a, b| a.0.cmp(&b.0));

        // Build compact interned word -> u32 ID table & packed u64 statistical Bigram Language Model
        // (Zero heap allocations during Viterbi decoding; ~10x smaller memory footprint than `(String, String)` keys!)
        let mut word_to_id: HashMap<String, u32> = HashMap::with_capacity(word_freq.len() + 1024);
        for w in word_freq.keys() {
            let next_id = word_to_id.len() as u32;
            word_to_id.insert(w.clone(), next_id);
        }
        let mut packed_bigrams: HashMap<u64, f32> = HashMap::with_capacity(
            if ext_bigrams_txt.is_some() { 96_000 } else { 2_048 }
        );
        let mut insert_bigram = |prev: &str, next: &str, weight: f32, overwrite: bool| {
            if prev.is_empty() || next.is_empty() {
                return;
            }
            let pid = if let Some(&id) = word_to_id.get(prev) {
                id
            } else {
                let id = word_to_id.len() as u32;
                word_to_id.insert(prev.to_string(), id);
                id
            };
            let nid = if let Some(&id) = word_to_id.get(next) {
                id
            } else {
                let id = word_to_id.len() as u32;
                word_to_id.insert(next.to_string(), id);
                id
            };
            let key = ((pid as u64) << 32) | (nid as u64);
            if overwrite {
                packed_bigrams
                    .entry(key)
                    .and_modify(|w| *w = (*w).max(weight))
                    .or_insert(weight);
            } else {
                packed_bigrams.entry(key).or_insert(weight);
            }
        };

        // 1. Curated core bigrams (highest priority)
        for line in bigrams_tsv.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let mut cols = trimmed.split('\t');
            let (Some(prev), Some(next), Some(w_raw)) = (cols.next(), cols.next(), cols.next()) else {
                continue;
            };
            let weight: f32 = w_raw.trim().parse().unwrap_or(5.0);
            insert_bigram(prev.trim(), next.trim(), weight, true);
        }

        // 2. 80,000+ corpus-mined statistical Chinese bigrams (`data/zh_bigrams.tsv.gz`)
        if let Some(bg_txt) = ext_bigrams_txt {
            for line in bg_txt.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                let mut cols = trimmed.split('\t');
                let (Some(prev), Some(next), Some(w_raw)) = (cols.next(), cols.next(), cols.next()) else {
                    continue;
                };
                if let Ok(weight) = w_raw.trim().parse::<f32>() {
                    insert_bigram(prev.trim(), next.trim(), weight, true);
                }
            }
        }

        // 3. Supplement with phrase-internal collocations mined from 3-char & 4-char high-frequency phrases
        if entries.len() > 1_000 {
            let mut derived_counts: HashMap<u64, u64> = HashMap::new();
            for e in &entries {
                if e.freq < 350 {
                    continue;
                }
                let chars: Vec<char> = e.word.chars().collect();
                match chars.len() {
                    3 => {
                        let a: String = chars[..1].iter().collect();
                        let bc: String = chars[1..].iter().collect();
                        if let (Some(&pid), Some(&nid)) = (word_to_id.get(&a), word_to_id.get(&bc)) {
                            *derived_counts.entry(((pid as u64) << 32) | (nid as u64)).or_insert(0) += e.freq as u64;
                        }
                        let ab: String = chars[..2].iter().collect();
                        let c: String = chars[2..].iter().collect();
                        if let (Some(&pid), Some(&nid)) = (word_to_id.get(&ab), word_to_id.get(&c)) {
                            *derived_counts.entry(((pid as u64) << 32) | (nid as u64)).or_insert(0) += e.freq as u64;
                        }
                    }
                    4 => {
                        let ab: String = chars[..2].iter().collect();
                        let cd: String = chars[2..].iter().collect();
                        if let (Some(&pid), Some(&nid)) = (word_to_id.get(&ab), word_to_id.get(&cd)) {
                            *derived_counts.entry(((pid as u64) << 32) | (nid as u64)).or_insert(0) += e.freq as u64;
                        }
                    }
                    _ => {}
                }
            }
            let mut derived_vec: Vec<(u64, u64)> = derived_counts.into_iter().collect();
            derived_vec.sort_unstable_by(|a, b| b.1.cmp(&a.1));
            for (key, sum_freq) in derived_vec.into_iter().take(18_000) {
                let weight = (((sum_freq as f64).ln() * 0.42).clamp(1.2, 5.5)) as f32;
                packed_bigrams.entry(key).or_insert(weight);
            }
        }

        // Disambiguate single-character & multi-char polyphones (e.g. 说 shuo1 vs shui4, 行 xing2 vs hang2,
        // 重 zhong4 vs chong2, 觉 jue2 vs jiao4, 便宜 pian2 yi5 vs bian4 yi2) using highest-frequency corpus reading!
        let mut resolved_best_word: HashSet<String> = HashSet::new();
        for &idx in &sorted_ids {
            let e = &entries[idx];
            if e.pinyin_syllables.is_empty() {
                continue;
            }
            if resolved_best_word.insert(e.word.clone()) {
                if !curated_zh_words.contains(&e.word) {
                    if let Some(best_bi) = zh_reading_to_en.get(&(e.word.clone(), e.pinyin_joined.clone())) {
                        zh_to_en.insert(e.word.clone(), best_bi.clone());
                    }
                }
                if e.word.chars().count() == 1 {
                    if let Some(tone_py) = cedict_readings.get(&(e.word.clone(), e.pinyin_joined.clone())) {
                        zh_to_pinyin.insert(e.word.clone(), tone_py.clone());
                    } else {
                        zh_to_pinyin
                            .entry(e.word.clone())
                            .or_insert_with(|| e.pinyin_syllables.join(" "));
                    }
                } else if e.word.chars().count() <= 4 && !zh_to_pinyin.contains_key(&e.word) {
                    if let Some(tone_py) = cedict_readings.get(&(e.word.clone(), e.pinyin_joined.clone())) {
                        zh_to_pinyin.insert(e.word.clone(), tone_py.clone());
                    }
                }
            }
        }

        let total_freq: u64 = entries.iter().map(|e| e.freq as u64).sum::<u64>().max(1);
        let log_total_freq = (total_freq as f64).ln().max(15.0);

        Self {
            entries,
            pinyin_dat,
            initial_dat,
            english_dat,
            zh_to_en,
            zh_reading_to_en,
            zh_reading_multilingual,
            polyphone_meta,
            polyphone_words,
            cedict_readings,
            simp_to_trad,
            en_to_zh,
            zh_to_pinyin: Arc::new(zh_to_pinyin),
            en_word_freq,
            en_core_sorted,
            word_to_id,
            packed_bigrams,
            word_freq,
            log_total_freq,
        }
    }

    /// Convert any Chinese word or sentence into spaced (tone-marked when CC-CEDICT is loaded) Pinyin
    /// via greedy longest-match segmentation in <5us (e.g. "我能说什么" -> "wǒ néng shuō shén me").
    pub fn chinese_to_pinyin(&self, text: &str) -> String {
        chinese_to_pinyin_from_map(&self.zh_to_pinyin, text)
    }

    /// Fast (<1 µs) frequency-ranked English prefix lookup combining curated `english_core`
    /// (via O(log N) binary search so alphabetical CC-CEDICT entries never crowd out high-frequency
    /// everyday words like `"bo" -> "book"`, `"app" -> "apple"`, `"git" -> "GitHub"`)
    /// with calibrated CC-CEDICT `english_dat` fallback.
    pub fn top_english_prefixes(&self, prefix: &str, limit: usize) -> Vec<(String, u32)> {
        if prefix.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut candidates: Vec<(String, u32)> = Vec::with_capacity(limit * 2);
        let start = self
            .en_core_sorted
            .partition_point(|(w, _)| w.as_str() < prefix);
        for (w, freq) in &self.en_core_sorted[start..] {
            if !w.starts_with(prefix) {
                break;
            }
            candidates.push((w.clone(), *freq));
        }

        if !candidates.iter().any(|(w, _)| w == prefix) {
            if let Some(&f) = self.english_dat.exact_match(prefix).first() {
                candidates.push((prefix.to_string(), f));
            }
        }
        if candidates.len() < limit * 2 {
            let dat_cap = (limit * 6).clamp(32, 192);
            for (en_key, freqs) in self.english_dat.prefix_search(prefix, dat_cap) {
                if !candidates.iter().any(|(w, _)| w == &en_key) {
                    let f = freqs.first().copied().unwrap_or(25_000);
                    candidates.push((en_key, f));
                }
            }
        }

        candidates.sort_unstable_by(|a, b| {
            let a_exact = a.0 == prefix;
            let b_exact = b.0 == prefix;
            b_exact
                .cmp(&a_exact)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.0.len().cmp(&b.0.len()))
                .then_with(|| a.0.cmp(&b.0))
        });
        candidates.truncate(limit);
        candidates
    }
}

/// Convert any Chinese word or sentence into spaced tone-marked Pinyin using a shared lookup map.
pub fn chinese_to_pinyin_from_map(map: &HashMap<String, String>, text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0usize;

    while i < n {
        if !is_cjk_char(chars[i]) {
            i += 1;
            continue;
        }
        let max_span = (n - i).min(4);
        let mut matched = false;
        for span in (1..=max_span).rev() {
            if !chars[i..i + span].iter().all(|&c| is_cjk_char(c)) {
                continue;
            }
            let slice: String = chars[i..i + span].iter().collect();
            if let Some(py) = map.get(&slice) {
                parts.push(py.clone());
                i += span;
                matched = true;
                break;
            }
        }
        if !matched {
            i += 1;
        }
    }

    parts.join(" ")
}

fn decompress_gz_bytes(bytes: &[u8]) -> Option<String> {
    let mut gz = GzDecoder::new(bytes);
    let mut out = String::new();
    gz.read_to_string(&mut out).ok()?;
    Some(out)
}

fn read_text_or_gz(path: &Path) -> Option<String> {
    if !path.exists() {
        return None;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "gz" {
        let file = std::fs::File::open(path).ok()?;
        let mut gz = GzDecoder::new(file);
        let mut out = String::new();
        gz.read_to_string(&mut out).ok()?;
        Some(out)
    } else {
        std::fs::read_to_string(path).ok()
    }
}

/// Parse CC-CEDICT (`trad simp [pinyin] /def1/def2/.../`) into concise ZH<->EN maps
/// AND tone-marked Chinese Pinyin readings (`zh_to_pinyin` + polyphone disambiguation map).
fn is_cedict_meta_gloss(d: &str) -> bool {
    let lower = d.to_ascii_lowercase();
    lower.is_empty()
        || lower.starts_with("cl:")
        || lower.starts_with("surname ")
        || lower.starts_with("taiwan pr.")
        || lower.starts_with("also pr.")
        || lower.starts_with("prc pr.")
        || lower.starts_with("beijing pr.")
        || lower.starts_with("pr. ")
        || lower.starts_with("variant of ")
        || lower.starts_with("old variant of ")
        || lower.starts_with("erhua variant of ")
        || lower.starts_with("archaic variant of ")
        || lower.starts_with("japanese variant of ")
        || lower.starts_with("korean variant of ")
        || lower.starts_with("see ")
        || lower.starts_with("see also ")
        || lower.starts_with("same as ")
        || lower.starts_with("used in ")
        || lower.starts_with("also written ")
        || lower.starts_with("abbr. for ")
        || lower.starts_with("abbr. to ")
        || lower.starts_with("short for ")
}

fn contains_cjk_or_pinyin_ref(s: &str) -> bool {
    s.contains('[')
        || s.contains(']')
        || s.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
}

fn parse_cedict_toneless_syllables(raw_pinyin: &str, expected_chars: usize) -> Option<Vec<String>> {
    if expected_chars == 0 || expected_chars > 5 {
        return None;
    }
    let mut out = Vec::with_capacity(expected_chars);
    for tok in raw_pinyin.split_whitespace() {
        let first = tok.bytes().next()?;
        // Skip capitalized proper nouns/surnames/acronyms (e.g. `Zhong1`, `A`, `U`)
        if !first.is_ascii_lowercase() {
            return None;
        }
        let normalized = tok
            .replace("lu:e", "lue")
            .replace("nu:e", "nue")
            .replace("u:", "v");
        let syl: String = normalized
            .bytes()
            .filter(|b| b.is_ascii_lowercase())
            .map(|b| b as char)
            .collect();
        if syl.is_empty() || !crate::pinyin::is_valid_syllable(&syl) {
            return None;
        }
        out.push(syl);
    }
    if out.len() == expected_chars {
        Some(out)
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn parse_cedict_into(
    content: &str,
    zh_to_en: &mut HashMap<String, BilingualInfo>,
    zh_reading_to_en: &mut HashMap<(String, String), BilingualInfo>,
    polyphone_words: &mut HashSet<String>,
    simp_to_trad: &mut HashMap<String, String>,
    en_to_zh: &mut HashMap<String, BilingualInfo>,
    zh_to_pinyin: &mut HashMap<String, String>,
    cedict_readings: &mut HashMap<(String, String), String>,
    cedict_pinyin_entries: &mut Vec<(String, Vec<String>)>,
) {
    let mut proper_only_keys: HashSet<String> = HashSet::new();
    let mut proper_only_reading_keys: HashSet<(String, String)> = HashSet::new();
    let mut readings_per_word: HashMap<String, HashSet<String>> = HashMap::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some(bracket_start) = trimmed.find('[') else { continue };
        let Some(bracket_end_rel) = trimmed[bracket_start + 1..].find(']') else { continue };
        let bracket_end = bracket_start + 1 + bracket_end_rel;
        let Some(slash_start) = trimmed.find('/') else { continue };
        if slash_start <= bracket_end {
            continue;
        }
        let head = &trimmed[..bracket_start];
        let mut head_parts = head.split_whitespace();
        let Some(trad) = head_parts.next() else { continue };
        let Some(simp) = head_parts.next() else { continue };
        let simp_char_count = simp.chars().count();
        if simp.is_empty() || simp_char_count > 8 {
            continue;
        }

        let raw_pinyin = trimmed[bracket_start + 1..bracket_end].trim();
        let defs_raw = &trimmed[slash_start + 1..];

        // Index tone-marked Pinyin for both Simplified & Traditional words (prefer non-surname lowercase readings)
        let is_surname_only = defs_raw.starts_with("surname ");
        let is_capitalized_proper = raw_pinyin
            .chars()
            .next()
            .map(|c| c.is_ascii_uppercase())
            .unwrap_or(false);

        let toneless_joined: String = raw_pinyin
            .to_ascii_lowercase()
            .replace("lu:e", "lue")
            .replace("nu:e", "nue")
            .replace("u:", "v")
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .collect();

        if !is_surname_only && !is_capitalized_proper && trad != simp && simp_char_count <= 5 {
            // Prefer keeping core 1-to-1 or first common Traditional form
            simp_to_trad
                .entry(simp.to_string())
                .or_insert_with(|| trad.to_string());
        }

        if !raw_pinyin.is_empty() && simp_char_count <= 5 && !is_surname_only {
            let tone_marked = numbered_pinyin_to_tone_marks(raw_pinyin);
            if !tone_marked.is_empty() {
                if !is_capitalized_proper {
                    if !toneless_joined.is_empty() {
                        cedict_readings
                            .entry((simp.to_string(), toneless_joined.clone()))
                            .or_insert_with(|| tone_marked.clone());
                        if trad != simp {
                            cedict_readings
                                .entry((trad.to_string(), toneless_joined.clone()))
                                .or_insert_with(|| tone_marked.clone());
                        }
                    }
                    zh_to_pinyin.entry(simp.to_string()).or_insert_with(|| tone_marked.clone());
                    if trad != simp {
                        zh_to_pinyin.entry(trad.to_string()).or_insert(tone_marked);
                    }
                } else {
                    zh_to_pinyin.entry(simp.to_string()).or_insert(tone_marked);
                }
            }
        }
        // Harvest clean common Simplified Chinese words & characters (1..=5 CJK chars) into Pinyin lexicon
        if !is_surname_only
            && !is_capitalized_proper
            && (1..=5).contains(&simp_char_count)
            && simp.chars().all(is_cjk_char)
        {
            if let Some(syls) = parse_cedict_toneless_syllables(raw_pinyin, simp_char_count) {
                cedict_pinyin_entries.push((simp.to_string(), syls));
            }
        }

        let mut translations: Vec<String> = Vec::new();
        for def in defs_raw.split('/') {
            let d = def.trim();
            if is_cedict_meta_gloss(d) {
                continue;
            }
            // Strip parenthetical qualifiers & clean dictionary-style leading "to " on simple verbs
            let cleaned = strip_parentheticals(d);
            for sub in cleaned.split(';') {
                let s = clean_cedict_gloss(sub.trim());
                if !s.is_empty()
                    && s.len() <= 36
                    && !is_cedict_meta_gloss(&s)
                    && !contains_cjk_or_pinyin_ref(&s)
                    && !translations.iter().any(|x| x.eq_ignore_ascii_case(&s))
                {
                    translations.push(s);
                    if translations.len() >= 4 {
                        break;
                    }
                }
            }
            if translations.len() >= 4 {
                break;
            }
        }
        if translations.is_empty() {
            continue;
        }
        let meaning = translations.join("; ");
        let bi = BilingualInfo {
            source_word: simp.to_string(),
            translations: translations.clone(),
            ipa: String::new(),
            pos: String::new(),
            meaning,
            example: String::new(),
        };

        // Index reading-specific `(simp, toneless_joined)` sense (merging distinct tones under same toneless Pinyin!)
        if !toneless_joined.is_empty() && !is_surname_only {
            let r_key = (simp.to_string(), toneless_joined.clone());
            if is_capitalized_proper {
                if !zh_reading_to_en.contains_key(&r_key) {
                    zh_reading_to_en.insert(r_key.clone(), bi.clone());
                    proper_only_reading_keys.insert(r_key);
                }
            } else if proper_only_reading_keys.remove(&r_key) {
                zh_reading_to_en.insert(r_key, bi.clone());
            } else if let Some(existing_bi) = zh_reading_to_en.get_mut(&r_key) {
                merge_bilingual_translations(existing_bi, &translations, 5);
            } else {
                zh_reading_to_en.insert(r_key, bi.clone());
            }
            if !is_capitalized_proper {
                let set = readings_per_word.entry(simp.to_string()).or_default();
                set.insert(toneless_joined.clone());
                if set.len() >= 2 {
                    polyphone_words.insert(simp.to_string());
                }
            }
        }

        if is_capitalized_proper {
            if !zh_to_en.contains_key(simp) {
                zh_to_en.insert(simp.to_string(), bi.clone());
                proper_only_keys.insert(simp.to_string());
            }
        } else if proper_only_keys.remove(simp) {
            // Common-word reading supersedes earlier surname/dynasty proper-noun entry (e.g. 应, 周, 陈, 王)
            zh_to_en.insert(simp.to_string(), bi.clone());
        } else {
            zh_to_en.entry(simp.to_string()).or_insert_with(|| bi.clone());
        }
        if let Some(first_en) = translations.first() {
            let key = first_en.to_ascii_lowercase();
            if key.len() <= 24 && !key.contains(' ') {
                en_to_zh.entry(key).or_insert_with(|| BilingualInfo {
                    source_word: first_en.clone(),
                    translations: vec![simp.to_string()],
                    ipa: String::new(),
                    pos: String::new(),
                    meaning: simp.to_string(),
                    example: String::new(),
                });
            }
        }
    }
}

fn merge_bilingual_translations(existing: &mut BilingualInfo, extra: &[String], cap: usize) {
    for tr in extra {
        if existing.translations.len() >= cap {
            break;
        }
        if !existing
            .translations
            .iter()
            .any(|x| x.eq_ignore_ascii_case(tr))
        {
            existing.translations.push(tr.clone());
        }
    }
    existing.meaning = existing.translations.join("; ");
}

/// Generate `[Some(primary), Option<u_v_alias>]` so both `lv`/`lu`, `nv`/`nu`, `lue`/`lve`, and `nue`/`nve`
/// hit reading-indexed polyphone dictionaries seamlessly.
fn reading_key_variants(reading_norm: &str) -> [Option<String>; 2] {
    let primary = reading_norm.to_string();
    let alt = if reading_norm == "lu" {
        Some("lv".to_string())
    } else if reading_norm == "lv" {
        Some("lu".to_string())
    } else if reading_norm == "nu" {
        Some("nv".to_string())
    } else if reading_norm == "nv" {
        Some("nu".to_string())
    } else if reading_norm.contains("lve") || reading_norm.contains("nve") {
        Some(reading_norm.replace("lve", "lue").replace("nve", "nue"))
    } else if reading_norm.contains("lue") || reading_norm.contains("nue") {
        Some(reading_norm.replace("lue", "lve").replace("nue", "nve"))
    } else {
        None
    };
    [Some(primary), alt]
}

fn split_joined_toneless_into_syllables(toneless: &str, expected_chars: usize) -> Vec<String> {
    if expected_chars <= 1 {
        return vec![toneless.to_string()];
    }
    for path in crate::pinyin::segment_pinyin(toneless, 6) {
        if path.len() == expected_chars && path.iter().all(|s| crate::pinyin::is_valid_syllable(s)) {
            return path;
        }
    }
    vec![toneless.to_string()]
}

fn parse_polyphone_readings_into(
    tsv: &str,
    zh_reading_to_en: &mut HashMap<(String, String), BilingualInfo>,
    zh_reading_multilingual: &mut HashMap<(String, String, String), BilingualInfo>,
    polyphone_meta: &mut HashMap<(String, String), PolyphoneSenseMeta>,
    polyphone_words: &mut HashSet<String>,
    cedict_readings: &mut HashMap<(String, String), String>,
) -> Vec<(String, Vec<String>, u32)> {
    let mut seeds: Vec<(String, Vec<String>, u32)> = Vec::new();
    let mut per_word_readings: HashMap<String, HashSet<String>> = HashMap::new();

    for line in tsv.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('\t').collect();
        if cols.len() < 8 {
            continue;
        }
        let word = cols[0].trim().to_string();
        let toneless = StaticLexicon::normalize_reading_key(cols[1]);
        let tone_pinyin = cols[2].trim().to_string();
        let semantic_anchor_zh = cols[3].trim().to_string();
        let en_translations: Vec<String> = cols[4]
            .split('|')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let en_ipa = cols[5].trim().to_string();
        let pos = cols[6].trim().to_string();
        let meaning_zh = cols[7].trim().to_string();
        if word.is_empty() || toneless.is_empty() || en_translations.is_empty() {
            continue;
        }

        let rset = per_word_readings.entry(word.clone()).or_default();
        rset.insert(toneless.clone());
        if rset.len() >= 2 {
            polyphone_words.insert(word.clone());
        }

        if !tone_pinyin.is_empty() {
            cedict_readings.insert((word.clone(), toneless.clone()), tone_pinyin.clone());
        }

        let en_bi = BilingualInfo {
            source_word: word.clone(),
            translations: en_translations,
            ipa: en_ipa,
            pos: pos.clone(),
            meaning: meaning_zh.clone(),
            example: String::new(),
        };
        zh_reading_to_en.insert((word.clone(), toneless.clone()), en_bi);

        polyphone_meta.insert(
            (word.clone(), toneless.clone()),
            PolyphoneSenseMeta {
                word: word.clone(),
                toneless_pinyin: toneless.clone(),
                tone_pinyin: tone_pinyin.clone(),
                semantic_anchor_zh,
                pos: pos.clone(),
                meaning_zh: meaning_zh.clone(),
            },
        );

        // Optional column 8 (9th column): `;`-separated `<lang>:<t1>|<t2>[~<phonetic>]`
        if let Some(multi_raw) = cols.get(8) {
            for item in multi_raw.split(';') {
                let item = item.trim();
                if item.is_empty() {
                    continue;
                }
                let Some((lang_raw, rhs)) = item.split_once(':') else {
                    continue;
                };
                let lang = StaticLexicon::normalize_target_lang(lang_raw);
                let (trans_part, phonetic_part) = match rhs.split_once('~') {
                    Some((tp, pp)) => (tp.trim(), pp.trim().to_string()),
                    None => (rhs.trim(), String::new()),
                };
                let trans_list: Vec<String> = trans_part
                    .split('|')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !lang.is_empty() && !trans_list.is_empty() {
                    zh_reading_multilingual.insert(
                        (word.clone(), toneless.clone(), lang),
                        BilingualInfo {
                            source_word: word.clone(),
                            translations: trans_list,
                            ipa: phonetic_part,
                            pos: pos.clone(),
                            meaning: meaning_zh.clone(),
                            example: String::new(),
                        },
                    );
                }
            }
        }

        let char_cnt = word.chars().count();
        let syls = split_joined_toneless_into_syllables(&toneless, char_cnt);
        if syls.len() == char_cnt {
            let seed_freq = if char_cnt >= 2 { 18_000 } else { 14_000 };
            seeds.push((word, syls, seed_freq));
        }
    }
    seeds
}

fn builtin_simp_to_trad_seed() -> HashMap<String, String> {
    [
        ("什么", "什麼"),
        ("说什么", "說什麼"),
        ("我能说什么", "我能說什麼"),
        ("学习", "學習"),
        ("音乐", "音樂"),
        ("快乐", "快樂"),
        ("开心", "開心"),
        ("输入法", "輸入法"),
        ("输入", "輸入"),
        ("语言", "語言"),
        ("翻译", "翻譯"),
        ("词典", "詞典"),
        ("单词", "單詞"),
        ("生词", "生詞"),
        ("生词本", "生詞本"),
        ("谢谢", "謝謝"),
        ("再见", "再見"),
        ("天气", "天氣"),
        ("时间", "時間"),
        ("问题", "問題"),
        ("解决", "解決"),
        ("计划", "計劃"),
        ("开始", "開始"),
        ("系统", "系統"),
        ("软件", "軟件"),
        ("开发", "開發"),
        ("程序员", "程序員"),
        ("设计", "設計"),
        ("架构", "架構"),
        ("主题", "主題"),
        ("设置", "設置"),
        ("候选词", "候選詞"),
        ("键盘", "鍵盤"),
        ("苹果", "蘋果"),
        ("电脑", "電腦"),
        ("网络", "網絡"),
        ("离线", "離線"),
        ("隐私", "隱私"),
        ("中国", "中國"),
        ("英语", "英語"),
        ("简体", "簡體"),
        ("繁体", "繁體"),
        ("说", "說"),
        ("学", "學"),
        ("乐", "樂"),
        ("长", "長"),
        ("还", "還"),
        ("觉", "覺"),
        ("传", "傳"),
        ("调", "調"),
        ("弹", "彈"),
        ("发", "發"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

fn clean_cedict_gloss(raw: &str) -> String {
    let s = raw.trim();
    // Strip dictionary-style "to " prefix on short 1-2 word verb glosses (e.g. "to delete" -> "delete")
    if let Some(rest) = s.strip_prefix("to ") {
        let word_count = rest.split_whitespace().count();
        if (1..=2).contains(&word_count) && !rest.starts_with("be ") {
            return rest.to_string();
        }
    }
    s.to_string()
}

fn parse_idiomatic_phrases_into(
    tsv: &str,
    zh_to_en: &mut HashMap<String, BilingualInfo>,
    en_to_zh: &mut HashMap<String, BilingualInfo>,
    curated_zh_words: &mut HashSet<String>,
) {
    for line in tsv.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('\t').collect();
        if cols.len() < 2 {
            continue;
        }
        let word = cols[0].trim().to_string();
        let translations: Vec<String> = cols[1]
            .split('|')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if word.is_empty() || translations.is_empty() {
            continue;
        }
        let ipa = cols.get(2).map(|s| s.trim().to_string()).unwrap_or_default();
        let pos = cols.get(3).map(|s| s.trim().to_string()).unwrap_or_default();
        let meaning = cols.get(4).map(|s| s.trim().to_string()).unwrap_or_default();
        let example = cols.get(5).map(|s| s.trim().to_string()).unwrap_or_default();
        let bi = BilingualInfo {
            source_word: word.clone(),
            translations: translations.clone(),
            ipa,
            pos,
            meaning,
            example,
        };
        curated_zh_words.insert(word.clone());
        zh_to_en.insert(word.clone(), bi.clone());
        for en_tr in &translations {
            let key = en_tr.to_ascii_lowercase();
            let stripped = key.trim_end_matches(&['?', '!', '.', ','][..]).trim();
            for lookup_key in [key.as_str(), stripped] {
                if !lookup_key.is_empty() {
                    en_to_zh
                        .entry(lookup_key.to_string())
                        .or_insert_with(|| BilingualInfo {
                            source_word: en_tr.clone(),
                            translations: vec![word.clone()],
                            // Chinese target phonetic is Pinyin (resolved via `zh_to_pinyin`), never English IPA!
                            ipa: String::new(),
                            pos: bi.pos.clone(),
                            meaning: String::new(),
                            example: String::new(),
                        });
                }
            }
        }
    }
}

/// Calibrate fallback English frequency (`15_500..=34_050`) for CC-CEDICT `en_to_zh` keys
/// not present in `english_core.tsv` (`52_000..99_950`), so shorter clean pure-alpha words
/// naturally outrank obscure long or hyphenated words without flat ties.
fn calibrate_fallback_english_freq(en_key: &str) -> u32 {
    let len = en_key.len();
    let is_pure_alpha = en_key.bytes().all(|b| b.is_ascii_alphabetic());
    if is_pure_alpha {
        match len {
            0 | 1 => 24_000,
            2 => 28_000,
            3..=9 => 36_000 - (len as u32) * 650,
            _ => 29_500u32
                .saturating_sub(((len - 9) as u32) * 700)
                .max(19_000),
        }
    } else {
        25_000u32
            .saturating_sub((len as u32) * 450)
            .clamp(15_500, 23_500)
    }
}

/// Built-in canonical tech/brand casing & core English inflections seed.
/// Overridden/enriched by `data/english_core.tsv` while guaranteeing canonical brand casing
/// (`iPhone`, `macOS`, `GitHub`, `ChatGPT`, `TypeScript`, `VSCode`, `API`, `Docker`, `Ubuntu`, ...)
/// even in minimal or custom TSV lexicon builds.
const BUILTIN_ENGLISH_BRAND_AND_CORE_SEEDS: &[(&str, u32, &str, &str)] = &[
    ("books", 86_500, "书籍|书本", "n."),
    ("booking", 84_500, "预订|预约", "n./v."),
    ("bookmark", 83_000, "书签|收藏", "n./v."),
    ("iPhone", 90_500, "苹果手机|iPhone", "n."),
    ("iPad", 86_000, "苹果平板|iPad", "n."),
    ("iOS", 87_000, "苹果移动操作系统", "n."),
    ("macOS", 89_500, "苹果桌面操作系统", "n."),
    ("MacBook", 88_000, "苹果笔记本电脑", "n."),
    ("git", 87_500, "分布式版本控制工具", "n."),
    ("GitHub", 90_800, "代码托管平台|GitHub", "n."),
    ("GitLab", 84_500, "代码托管与CI平台", "n."),
    ("ChatGPT", 90_200, "对话式人工智能", "n."),
    ("OpenAI", 88_500, "人工智能研究机构", "n."),
    ("Claude", 88_200, "人工智能助手", "n."),
    ("Gemini", 88_400, "多模态人工智能模型", "n."),
    ("Python", 90_600, "Python编程语言|蟒蛇", "n."),
    ("Docker", 89_200, "容器化引擎|Docker", "n."),
    ("TypeScript", 88_600, "强类型JavaScript超集", "n."),
    ("JavaScript", 89_400, "网页与全栈脚本语言", "n."),
    ("VSCode", 88_200, "轻量级代码编辑器", "n."),
    ("react", 87_800, "反应|React前端框架", "v./n."),
    ("swift", 87_200, "迅速的|Swift编程语言", "adj./n."),
    ("chrome", 87_500, "谷歌浏览器|铬", "n."),
    ("Ubuntu", 86_800, "开源Linux操作系统", "n."),
    ("Linux", 88_500, "开源类Unix操作系统", "n."),
    ("API", 90_400, "应用程序编程接口", "n."),
    ("URL", 87_500, "统一资源定位符|网址", "n."),
    ("USB", 87_200, "通用串行总线", "n."),
    ("UUID", 83_500, "通用唯一识别码", "n."),
    ("Unix", 84_500, "多用户操作系统", "n."),
    ("UTF", 83_000, "Unicode转换格式", "n."),
    ("ui", 86_500, "用户界面", "n."),
    ("user", 91_500, "用户|使用者", "n."),
    ("users", 87_500, "用户（复数）", "n."),
    ("used", 90_500, "使用过的|习惯于", "adj./v."),
    ("using", 90_200, "使用（进行式）", "v."),
    ("useful", 88_500, "有用的|实用的", "adj."),
    ("unit", 87_000, "单元|单位", "n."),
    ("under", 90_000, "在……下面|低于", "prep."),
    ("until", 89_500, "直到……为止", "prep./conj."),
    ("union", 85_500, "联合|联盟|联合体", "n."),
    ("unique", 87_200, "独特的|唯一的", "adj."),
    ("upload", 87_800, "上传", "v./n."),
    ("open", 91_400, "打开|开放的", "v./adj."),
    ("menu", 88_200, "菜单", "n."),
    ("game", 90_600, "游戏|比赛", "n."),
    ("node", 87_800, "节点|Node运行时", "n."),
    ("email", 90_400, "电子邮件", "n./v."),
    ("offer", 89_600, "提供|录用通知", "v./n."),
    ("name", 92_400, "名字|名称|命名", "n./v."),
    ("data", 91_600, "数据|资料", "n."),
    ("main", 90_200, "主要的|主函数", "adj./n."),
    ("date", 90_800, "日期|约会", "n./v."),
    ("Keyling", 86_000, "Keyling双语学习输入法", "n."),
];

fn upsert_curated_english_entry(
    word: &str,
    lc: &str,
    mut translations: Vec<String>,
    pos: String,
    curated_keys: &mut HashSet<String>,
    en_to_zh: &mut HashMap<String, BilingualInfo>,
) {
    let prev_was_curated = curated_keys.contains(lc);
    curated_keys.insert(lc.to_string());
    let word_has_upper = word.bytes().any(|b| b.is_ascii_uppercase());

    if let Some(prev) = en_to_zh.get(lc) {
        for extra in &prev.translations {
            if translations.len() >= 4 {
                break;
            }
            if !translations.iter().any(|t| t.eq_ignore_ascii_case(extra)) {
                translations.push(extra.clone());
            }
        }
        let chosen_source_word = if word_has_upper {
            word.to_string()
        } else if prev_was_curated && prev.source_word.bytes().any(|b| b.is_ascii_uppercase()) {
            prev.source_word.clone()
        } else {
            word.to_string()
        };
        let chosen_pos = if !pos.is_empty() {
            pos
        } else {
            prev.pos.clone()
        };
        en_to_zh.insert(
            lc.to_string(),
            BilingualInfo {
                source_word: chosen_source_word,
                translations,
                ipa: String::new(),
                pos: chosen_pos,
                meaning: String::new(),
                example: String::new(),
            },
        );
    } else {
        en_to_zh.insert(
            lc.to_string(),
            BilingualInfo {
                source_word: word.to_string(),
                translations,
                ipa: String::new(),
                pos,
                meaning: String::new(),
                example: String::new(),
            },
        );
    }
}

fn parse_english_core_into(
    tsv: &str,
    en_to_zh: &mut HashMap<String, BilingualInfo>,
    en_word_freq: &mut HashMap<String, u32>,
) {
    let mut curated_keys: HashSet<String> = HashSet::new();
    let mut seen_tsv_keys: HashSet<String> = HashSet::new();

    for &(word, freq, zh_raw, pos) in BUILTIN_ENGLISH_BRAND_AND_CORE_SEEDS {
        let lc = word.to_ascii_lowercase();
        en_word_freq.entry(lc.clone()).or_insert(freq);
        let translations: Vec<String> = zh_raw
            .split('|')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        upsert_curated_english_entry(
            word,
            &lc,
            translations,
            pos.to_string(),
            &mut curated_keys,
            en_to_zh,
        );
    }

    for line in tsv.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('\t').collect();
        if cols.len() < 3 {
            continue;
        }
        let word = cols[0].trim();
        let lc = word.to_ascii_lowercase();
        if lc.is_empty() {
            continue;
        }
        let freq: u32 = cols[1].trim().parse().unwrap_or(50_000);
        if seen_tsv_keys.insert(lc.clone()) {
            en_word_freq.insert(lc.clone(), freq);
        } else {
            en_word_freq
                .entry(lc.clone())
                .and_modify(|f| *f = (*f).max(freq))
                .or_insert(freq);
        }

        let translations: Vec<String> = cols[2]
            .split('|')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if translations.is_empty() {
            continue;
        }
        let pos = cols.get(4).map(|s| s.trim().to_string()).unwrap_or_default();
        // `english_core.tsv` column 3 is English IPA & column 5 is Chinese explanation for Chinese learners;
        // for English -> Chinese mode, phonetic guide is Chinese Pinyin (computed dynamically via `zh_to_pinyin`).
        upsert_curated_english_entry(word, &lc, translations, pos, &mut curated_keys, en_to_zh);
    }
}

fn strip_parentheticals(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_cjk_char(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF)
}

/// Convert CC-CEDICT numbered Pinyin (e.g. `"wo3 neng2 shuo1 shen2 me5"`, `"lu:4"`)
/// into authentic Unicode tone-marked Pinyin (`"wǒ néng shuō shén me"`, `"lǜ"`).
pub fn numbered_pinyin_to_tone_marks(raw: &str) -> String {
    let mut out = Vec::new();
    for tok in raw.split_whitespace() {
        let converted = syllable_to_tone_mark(tok);
        if !converted.is_empty() {
            out.push(converted);
        }
    }
    out.join(" ")
}

fn syllable_to_tone_mark(tok: &str) -> String {
    let lower = tok.to_ascii_lowercase().replace("u:", "ü").replace('v', "ü");
    let mut chars: Vec<char> = lower.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let tone = match chars.last().copied() {
        Some(d @ '1'..='5') => {
            chars.pop();
            (d as u8 - b'0') as usize
        }
        _ => 5,
    };
    if chars.is_empty() || !chars.iter().all(|c| c.is_ascii_alphabetic() || *c == 'ü') {
        return String::new();
    }
    if !(1..=4).contains(&tone) {
        return chars.into_iter().collect();
    }

    // Standard Mandarin Pinyin tone-mark placement:
    // 1. 'a' or 'e' always takes the tone mark
    // 2. 'ou' puts the tone mark on 'o'
    // 3. Otherwise, the last vowel ('a', 'e', 'i', 'o', 'u', 'ü') takes the tone mark
    let target_idx = chars
        .iter()
        .position(|&c| c == 'a' || c == 'e')
        .or_else(|| {
            chars
                .windows(2)
                .position(|w| w == ['o', 'u'])
        })
        .or_else(|| {
            chars
                .iter()
                .rposition(|&c| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'ü'))
        });

    if let Some(idx) = target_idx {
        let t = tone - 1;
        chars[idx] = match chars[idx] {
            'a' => ['ā', 'á', 'ǎ', 'à'][t],
            'e' => ['ē', 'é', 'ě', 'è'][t],
            'i' => ['ī', 'í', 'ǐ', 'ì'][t],
            'o' => ['ō', 'ó', 'ǒ', 'ò'][t],
            'u' => ['ū', 'ú', 'ǔ', 'ù'][t],
            'ü' => ['ǖ', 'ǘ', 'ǚ', 'ǜ'][t],
            other => other,
        };
    }

    chars.into_iter().collect()
}

/// Normalize a single tone-marked, numbered, or mixed ASCII Pinyin token into a clean lowercase `[a-z]+` key
/// (e.g. `"zhōng"` -> `"zhong"`, `"lü4"` / `"lu:4"` -> `"lv"`, `"jüé"` -> `"jue"`, `"UPS"` -> `"ups"`).
/// Returns `None` if the token contains digits/symbols or has no ASCII letters.
pub fn normalize_external_pinyin_token(raw: &str, allow_mixed_ascii: bool) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let replaced = trimmed.replace("u:", "v").replace("U:", "v");
    let mut out = String::with_capacity(replaced.len());
    for ch in replaced.chars() {
        let mapped = match ch {
            'a'..='z' => ch,
            'A'..='Z' => ch.to_ascii_lowercase(),
            'ā' | 'á' | 'ǎ' | 'à' => 'a',
            'ē' | 'é' | 'ě' | 'è' => 'e',
            'ī' | 'í' | 'ǐ' | 'ì' => 'i',
            'ō' | 'ó' | 'ǒ' | 'ò' => 'o',
            'ū' | 'ú' | 'ǔ' | 'ù' => 'u',
            'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' | 'ü' | 'Ü' => 'v',
            'ń' | 'ň' | 'ǹ' => 'n',
            'ḿ' => 'm',
            // Strip trailing tone number 1..5 on numbered Pinyin like `zhong1`
            '1'..='5' if !out.is_empty() => continue,
            _ => return None,
        };
        out.push(mapped);
    }
    if out.is_empty() {
        return None;
    }
    let canonical = match out.as_str() {
        "jv" => "ju".to_string(),
        "qv" => "qu".to_string(),
        "xv" => "xu".to_string(),
        "yv" => "yu".to_string(),
        "jve" => "jue".to_string(),
        "qve" => "que".to_string(),
        "xve" => "xue".to_string(),
        "yve" => "yue".to_string(),
        "lve" => "lue".to_string(),
        "nve" => "nue".to_string(),
        "lvan" => "luan".to_string(),
        "nvan" => "nuan".to_string(),
        _ => out,
    };
    if crate::pinyin::is_valid_syllable(&canonical) {
        Some(canonical)
    } else if allow_mixed_ascii && canonical.len() <= 10 && canonical.bytes().all(|b| b.is_ascii_lowercase()) {
        Some(canonical)
    } else {
        None
    }
}

/// Universal streaming parser supporting:
/// - Keyling TSV (`word\tpin'yin\tfreq`)
/// - Rime `*.dict.yaml` (`word\tpīn yīn[\tweight]`, including YAML `--- ...` headers & mixed CJK+ASCII entries like `B站\tB zhan`)
/// - `mozillazg/phrase-pinyin-data` (`word: pīn yīn`)
pub fn parse_universal_chinese_lexicon_lines<'a>(
    text: &'a str,
    weight_scale: f64,
    default_freq: u32,
) -> Vec<(String, Vec<String>, u32)> {
    let mut out = Vec::new();
    let mut in_yaml_header = false;

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed == "---" {
            in_yaml_header = true;
            continue;
        }
        if in_yaml_header {
            if trimmed == "..." {
                in_yaml_header = false;
            }
            continue;
        }
        if !trimmed.contains('\t') && !trimmed.contains(':') {
            continue;
        }

        let (word_raw, py_raw, freq_opt): (&str, &str, Option<u32>) = if trimmed.contains('\t') {
            let mut cols = trimmed.split('\t');
            let Some(w) = cols.next() else { continue };
            let Some(py) = cols.next() else { continue };
            let fr = cols.next().and_then(|s| {
                let clean = s.trim().trim_end_matches('%');
                clean.parse::<f64>().ok().map(|v| (v * weight_scale).round().max(10.0) as u32)
            });
            (w.trim(), py.trim(), fr)
        } else if let Some((lhs, rhs)) = trimmed.split_once(':') {
            let lhs_t = lhs.trim();
            // Skip stray YAML header keys like `name: jichu`, `version: "1.0"`, `sort: by_weight`
            if lhs_t.is_ascii() {
                continue;
            }
            let rhs_clean = rhs.split('#').next().unwrap_or(rhs).trim();
            (lhs_t, rhs_clean, None)
        } else {
            continue;
        };

        if word_raw.is_empty() || py_raw.is_empty() {
            continue;
        }
        // Require at least one CJK character in `word_raw`, and reasonable length (1..=10 chars)
        let char_len = word_raw.chars().count();
        if !(1..=10).contains(&char_len) || !word_raw.chars().any(is_cjk_char) {
            continue;
        }
        let is_pure_cjk = word_raw.chars().all(|c| is_cjk_char(c) || c == '〇');
        let allow_mixed = !is_pure_cjk
            && word_raw
                .chars()
                .all(|c| is_cjk_char(c) || c.is_ascii_alphabetic());
        if !is_pure_cjk && !allow_mixed {
            continue;
        }

        // Fast path for pre-normalized ASCII apostrophe TSV (`zhong'wen'shu'ru'fa`)
        if py_raw.is_ascii()
            && py_raw
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'\'')
        {
            let syls: Vec<String> = py_raw
                .split('\'')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();
            if !syls.is_empty() && (!is_pure_cjk || syls.len() == char_len) {
                let freq = freq_opt.unwrap_or(default_freq).max(10);
                out.push((word_raw.to_string(), syls, freq));
            }
            continue;
        }

        let raw_tokens: Vec<&str> = py_raw
            .split(|c: char| c == '\'' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .collect();
        if raw_tokens.is_empty() || (is_pure_cjk && raw_tokens.len() != char_len) {
            continue;
        }
        let mut syls = Vec::with_capacity(raw_tokens.len());
        let mut all_valid = true;
        for tok in raw_tokens {
            if let Some(norm) = normalize_external_pinyin_token(tok, allow_mixed) {
                syls.push(norm);
            } else {
                all_valid = false;
                break;
            }
        }
        if all_valid && !syls.is_empty() {
            let freq = freq_opt.unwrap_or(default_freq).max(10);
            out.push((word_raw.to_string(), syls, freq));
        }
    }

    out
}
