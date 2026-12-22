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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BilingualInfo {
    pub source_word: String,
    pub translations: Vec<String>,
    pub ipa: String,
    pub pos: String,
    pub meaning: String,
    pub example: String,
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
    pub en_to_zh: HashMap<String, BilingualInfo>,
    /// Chinese word/character -> tone-marked Pinyin (from CC-CEDICT + fallback Pinyin table)
    /// so English -> Chinese learners always see authentic Pinyin (e.g. `wǒ néng shuō shén me`)!
    pub zh_to_pinyin: Arc<HashMap<String, String>>,
    /// English word frequency map (for ranking English mode candidates cleanly).
    pub en_word_freq: HashMap<String, u32>,
    pub bigrams: HashMap<(String, String), f64>,
    pub word_freq: HashMap<String, u32>,
    /// True log(total_corpus_frequency) for mathematically exact negative log-prob Viterbi scoring.
    pub log_total_freq: f64,
}

impl StaticLexicon {
    /// Load the built-in Mock bilingual lexicon, full common Hanzi base table, and N-gram bigrams.
    pub fn load_mock() -> Self {
        let combined = format!("{}\n{}", MOCK_LEXICON_TSV, MODERN_LEXICON_TSV);
        Self::build_lexicon(&combined, BASE_CHARS_TSV, MOCK_BIGRAMS_TSV, None, None)
    }

    /// Load full lexicon combining:
    /// 1. Curated bilingual Mock + Modern CS/AI/Everyday lexicon
    /// 2. Official Google AOSP PinyinIME 65,105-word dictionary (plain or .gz)
    /// 3. Official MDBG CC-CEDICT 125k bilingual dictionary (plain or .gz, both translation & missing Pinyin entries)
    /// 4. Complete common single-character base table + bigrams
    pub fn load_with_external_dicts(
        google_pinyin_path: Option<&Path>,
        cedict_path: Option<&Path>,
    ) -> Self {
        let google_txt = google_pinyin_path.and_then(read_text_or_gz);
        let cedict_txt = cedict_path.and_then(read_text_or_gz);
        let combined = format!("{}\n{}", MOCK_LEXICON_TSV, MODERN_LEXICON_TSV);
        Self::build_lexicon(
            &combined,
            BASE_CHARS_TSV,
            MOCK_BIGRAMS_TSV,
            google_txt.as_deref(),
            cedict_txt.as_deref(),
        )
    }

    pub fn from_tsv(lexicon_tsv: &str, bigrams_tsv: &str) -> Self {
        Self::build_lexicon(lexicon_tsv, "", bigrams_tsv, None, None)
    }

    pub fn from_tsv_with_base_chars(
        lexicon_tsv: &str,
        base_chars_tsv: &str,
        bigrams_tsv: &str,
    ) -> Self {
        Self::build_lexicon(lexicon_tsv, base_chars_tsv, bigrams_tsv, None, None)
    }

    pub fn build_lexicon(
        lexicon_tsv: &str,
        base_chars_tsv: &str,
        bigrams_tsv: &str,
        google_pinyin_txt: Option<&str>,
        cedict_txt: Option<&str>,
    ) -> Self {
        let mut entries = Vec::new();
        let mut zh_to_en = HashMap::new();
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

        // 0. Parse CC-CEDICT first as base bilingual map + tone-marked Chinese Pinyin index + missing word harvester
        if let Some(cedict) = cedict_txt {
            parse_cedict_into(
                cedict,
                &mut zh_to_en,
                &mut en_to_zh,
                &mut zh_to_pinyin,
                &mut cedict_readings,
                &mut cedict_pinyin_entries,
            );
        }

        // 0b. Overlay curated idiomatic spoken Chinese -> natural English phrases (highest priority!)
        parse_idiomatic_phrases_into(IDIOMATIC_PHRASES_TSV, &mut zh_to_en, &mut en_to_zh);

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
                Some(BilingualInfo {
                    source_word: word.clone(),
                    translations,
                    ipa,
                    pos,
                    meaning,
                    example,
                })
            } else {
                zh_to_en.get(&word).cloned()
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
                let bilingual = zh_to_en.get(&word).cloned();
                entries.push(LexiconEntry {
                    id,
                    word,
                    pinyin_syllables: syls,
                    pinyin_joined,
                    initials,
                    freq,
                    bilingual,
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
                word_freq
                    .entry(word.clone())
                    .and_modify(|f: &mut u32| *f = (*f).max(freq))
                    .or_insert(freq);
                let bilingual = zh_to_en.get(&word).cloned();
                entries.push(LexiconEntry {
                    id,
                    word,
                    pinyin_syllables: vec![syl.clone()],
                    pinyin_joined: syl.clone(),
                    initials: initial.clone(),
                    freq,
                    bilingual,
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
            word_freq
                .entry(word.clone())
                .and_modify(|f: &mut u32| *f = (*f).max(freq))
                .or_insert(freq);
            let bilingual = zh_to_en.get(&word).cloned();
            entries.push(LexiconEntry {
                id,
                word,
                pinyin_syllables: syls,
                pinyin_joined,
                initials,
                freq,
                bilingual,
            });
        }

        // Sort entries by frequency descending before building DATs so every bucket's
        // leading IDs are always the highest-frequency words (enabling O(1) top-K pruning!).
        let mut sorted_ids: Vec<usize> = (0..entries.len()).collect();
        sorted_ids.sort_by(|&a, &b| entries[b].freq.cmp(&entries[a].freq));

        let pinyin_pairs: Vec<(&str, u32)> = sorted_ids
            .iter()
            .map(|&idx| (entries[idx].pinyin_joined.as_str(), entries[idx].id))
            .collect();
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
        let mut english_map: HashMap<String, u32> = HashMap::new();
        for (k, &f) in &en_word_freq {
            english_map.insert(k.clone(), f);
        }
        for en_key in en_to_zh.keys() {
            if en_key.is_ascii()
                && !en_key.is_empty()
                && en_key.len() <= 24
                && en_key.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-' || b == b'\'')
            {
                english_map.entry(en_key.clone()).or_insert(40_000);
            }
        }
        let mut english_sorted: Vec<(String, u32)> = english_map.into_iter().collect();
        english_sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let english_dat = DoubleArrayTrie::build(
            english_sorted.iter().map(|(k, f)| (k.as_str(), *f)),
        );

        // Parse Bigrams
        let mut bigrams = HashMap::new();
        for line in bigrams_tsv.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = trimmed.split('\t').collect();
            if cols.len() >= 3 {
                let prev = cols[0].trim().to_string();
                let next = cols[1].trim().to_string();
                let weight: f64 = cols[2].trim().parse().unwrap_or(5.0);
                bigrams.insert((prev, next), weight);
            }
        }

        // Mine statistical word-to-word bigrams from 3-char & 4-char Google 65k phrases
        // so the Viterbi decoder has thousands of real Chinese collocations with zero extra downloads.
        if entries.len() > 1_000 {
            let mut derived_counts: HashMap<(String, String), u64> = HashMap::new();
            for e in &entries {
                if e.freq < 200 {
                    continue;
                }
                let chars: Vec<char> = e.word.chars().collect();
                match chars.len() {
                    3 => {
                        let a: String = chars[..1].iter().collect();
                        let bc: String = chars[1..].iter().collect();
                        if word_freq.contains_key(&a) && word_freq.contains_key(&bc) {
                            *derived_counts.entry((a, bc)).or_insert(0) += e.freq as u64;
                        }
                        let ab: String = chars[..2].iter().collect();
                        let c: String = chars[2..].iter().collect();
                        if word_freq.contains_key(&ab) && word_freq.contains_key(&c) {
                            *derived_counts.entry((ab, c)).or_insert(0) += e.freq as u64;
                        }
                    }
                    4 => {
                        let ab: String = chars[..2].iter().collect();
                        let cd: String = chars[2..].iter().collect();
                        if word_freq.contains_key(&ab) && word_freq.contains_key(&cd) {
                            *derived_counts.entry((ab, cd)).or_insert(0) += e.freq as u64;
                        }
                    }
                    _ => {}
                }
            }
            let mut derived_vec: Vec<((String, String), u64)> =
                derived_counts.into_iter().collect();
            derived_vec.sort_by(|a, b| b.1.cmp(&a.1));
            for (pair, sum_freq) in derived_vec.into_iter().take(15_000) {
                let weight = ((sum_freq as f64).ln() * 0.42).clamp(1.2, 5.5);
                bigrams.entry(pair).or_insert(weight);
            }
        }

        // Disambiguate single-character & common polyphones (e.g. 说 shuo1 vs shui4, 行 xing2 vs hang2)
        // using Google 65k's highest-frequency reading matched against CC-CEDICT's tone-marked table!
        // Never overwrite CC-CEDICT multi-char tone-marked words with toneless Google entries.
        let mut resolved_best_char: HashSet<String> = HashSet::new();
        for &idx in &sorted_ids {
            let e = &entries[idx];
            if e.pinyin_syllables.is_empty() {
                continue;
            }
            if e.word.chars().count() == 1 && resolved_best_char.insert(e.word.clone()) {
                if let Some(tone_py) = cedict_readings.get(&(e.word.clone(), e.pinyin_joined.clone())) {
                    zh_to_pinyin.insert(e.word.clone(), tone_py.clone());
                } else {
                    zh_to_pinyin
                        .entry(e.word.clone())
                        .or_insert_with(|| e.pinyin_syllables.join(" "));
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
            en_to_zh,
            zh_to_pinyin: Arc::new(zh_to_pinyin),
            en_word_freq,
            bigrams,
            word_freq,
            log_total_freq,
        }
    }

    /// Convert any Chinese word or sentence into spaced (tone-marked when CC-CEDICT is loaded) Pinyin
    /// via greedy longest-match segmentation in <5us (e.g. "我能说什么" -> "wǒ néng shuō shén me").
    pub fn chinese_to_pinyin(&self, text: &str) -> String {
        chinese_to_pinyin_from_map(&self.zh_to_pinyin, text)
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

fn parse_cedict_into(
    content: &str,
    zh_to_en: &mut HashMap<String, BilingualInfo>,
    en_to_zh: &mut HashMap<String, BilingualInfo>,
    zh_to_pinyin: &mut HashMap<String, String>,
    cedict_readings: &mut HashMap<(String, String), String>,
    cedict_pinyin_entries: &mut Vec<(String, Vec<String>)>,
) {
    let mut proper_only_keys: HashSet<String> = HashSet::new();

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
        if simp.is_empty() || simp.chars().count() > 8 {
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
        if !raw_pinyin.is_empty() && simp.chars().count() <= 4 && !is_surname_only {
            let tone_marked = numbered_pinyin_to_tone_marks(raw_pinyin);
            if !tone_marked.is_empty() {
                if !is_capitalized_proper {
                    if simp.chars().count() == 1 {
                        let toneless: String = raw_pinyin
                            .to_ascii_lowercase()
                            .replace("u:", "v")
                            .chars()
                            .filter(|c| c.is_ascii_alphabetic())
                            .collect();
                        if !toneless.is_empty() {
                            cedict_readings
                                .entry((simp.to_string(), toneless.clone()))
                                .or_insert_with(|| tone_marked.clone());
                            if trad != simp {
                                cedict_readings
                                    .entry((trad.to_string(), toneless))
                                    .or_insert_with(|| tone_marked.clone());
                            }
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
        let simp_char_count = simp.chars().count();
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

fn parse_english_core_into(
    tsv: &str,
    en_to_zh: &mut HashMap<String, BilingualInfo>,
    en_word_freq: &mut HashMap<String, u32>,
) {
    for line in tsv.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('\t').collect();
        if cols.len() < 3 {
            continue;
        }
        let word = cols[0].trim().to_string();
        let lc = word.to_ascii_lowercase();
        if lc.is_empty() {
            continue;
        }
        let freq: u32 = cols[1].trim().parse().unwrap_or(50_000);
        en_word_freq
            .entry(lc.clone())
            .and_modify(|f| *f = (*f).max(freq))
            .or_insert(freq);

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
        en_to_zh.insert(
            lc,
            BilingualInfo {
                source_word: word,
                translations,
                ipa: String::new(),
                pos,
                meaning: String::new(),
                example: String::new(),
            },
        );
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
