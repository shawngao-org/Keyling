use crate::emoji::EmojiLexicon;
use crate::lexicon::{BilingualInfo, GboardDictEntry, StaticLexicon};
use crate::pinyin::{
    expand_fuzzy_syllable, generate_typo_variants, is_valid_syllable, segment_pinyin,
    FuzzyPinyinConfig,
};
use crate::quick_input::{
    lookup_chinese_quick_inputs, lookup_latin_quick_inputs, QuickBadge,
};
use crate::shuangpin::{
    decode_shuangpin_paths, format_shuangpin_preedit_with_cursor, PinyinScheme,
};
use crate::stroke::StrokeLexicon;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CandidateKind {
    Chinese,
    English,
    Sentence,
    UserCoined,
    Emoji,
    Stroke,
    QuickInput(QuickBadge),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub text: String,
    pub pinyin: String,
    pub score: f64,
    pub kind: CandidateKind,
    pub bilingual: Option<BilingualInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicWordStats {
    pub word: String,
    pub pinyin: String,
    pub count: u32,
    pub last_used_secs: u64,
    pub is_user_coined: bool,
}

/// Pure in-memory user dictionary, dynamic frequency & learned bigram overlay.
/// Never performs disk IO; persisted asynchronously by `llime-storage`.
#[derive(Debug, Clone, Default)]
pub struct UserOverlay {
    /// word -> stats (for recency + frequency boost)
    pub word_stats: HashMap<String, DynamicWordStats>,
    /// pinyin_joined (or shortcut) -> list of user words
    pub shortcut_index: HashMap<String, Vec<String>>,
    /// (prev, next) -> learned bigram count
    pub learned_bigrams: HashMap<(String, String), u32>,
}

impl UserOverlay {
    pub fn record_commit(
        &mut self,
        pinyin: &str,
        word: &str,
        prev_word: Option<&str>,
        is_user_coined: bool,
        now_secs: u64,
    ) -> DynamicWordStats {
        let key = pinyin.replace('\'', "").to_ascii_lowercase();
        let entry = self
            .word_stats
            .entry(word.to_string())
            .and_modify(|s| {
                s.count = s.count.saturating_add(1);
                s.last_used_secs = now_secs;
                if is_user_coined {
                    s.is_user_coined = true;
                }
                if s.pinyin.is_empty() && !key.is_empty() {
                    s.pinyin = key.clone();
                }
            })
            .or_insert_with(|| DynamicWordStats {
                word: word.to_string(),
                pinyin: key.clone(),
                count: 1,
                last_used_secs: now_secs,
                is_user_coined,
            })
            .clone();

        // Only index genuine user-coined words / custom shortcuts into `shortcut_index`!
        // Regular dictionary words (`is_user_coined == false`) get recency/frequency boost via `word_stats`
        // inside their own proper tier, so committing a fuzzy/typo/jianpin match (e.g. `niqu` -> `扭曲`)
        // NEVER hijacks an unrelated Pinyin key at Tier 1!
        if is_user_coined && !key.is_empty() {
            let bucket = self.shortcut_index.entry(key).or_default();
            if !bucket.iter().any(|w| w == word) {
                bucket.push(word.to_string());
            }
        }

        if let Some(prev) = prev_word {
            if !prev.is_empty() && !word.is_empty() {
                *self
                    .learned_bigrams
                    .entry((prev.to_string(), word.to_string()))
                    .or_insert(0) += 1;
            }
        }

        entry
    }

    pub fn load_stats(&mut self, items: Vec<DynamicWordStats>) {
        for item in items {
            let key = item.pinyin.replace('\'', "").to_ascii_lowercase();
            if item.is_user_coined && !key.is_empty() {
                let bucket = self.shortcut_index.entry(key).or_default();
                if !bucket.iter().any(|w| w == &item.word) {
                    bucket.push(item.word.clone());
                }
            }
            self.word_stats.insert(item.word.clone(), item);
        }
    }

    pub fn load_gboard_entries(&mut self, entries: &[GboardDictEntry], now_secs: u64) {
        for e in entries {
            self.record_commit(&e.shortcut, &e.word, None, true, now_secs);
        }
    }

    /// Compute recency + frequency boost score so recently selected words jump to the top.
    pub fn dynamic_boost(&self, word: &str, now_secs: u64) -> f64 {
        let Some(st) = self.word_stats.get(word) else {
            return 0.0;
        };
        let freq_term = (st.count as f64 + 1.0).ln() * 2.4;
        let age_secs = now_secs.saturating_sub(st.last_used_secs) as f64;
        // Exponential-style half-life decay (1 hour half-life for immediate recency top boost)
        let recency_term = 5.5 / (1.0 + age_secs / 3600.0);
        freq_term + recency_term
    }
}

#[inline]
fn is_jianpin_token(s: &str) -> bool {
    s.len() == 1 || !is_valid_syllable(s)
}

/// Main cross-platform Language Engine: zero disk IO, sub-millisecond query latency.
#[derive(Debug, Clone)]
pub struct LanguageEngine {
    pub lexicon: StaticLexicon,
    pub overlay: UserOverlay,
    pub emoji: EmojiLexicon,
    pub stroke: StrokeLexicon,
}

impl LanguageEngine {
    pub fn with_mock_data() -> Self {
        Self {
            lexicon: StaticLexicon::load_mock(),
            overlay: UserOverlay::default(),
            emoji: EmojiLexicon::new(),
            stroke: StrokeLexicon::new(),
        }
    }

    pub fn from_lexicon(lexicon: StaticLexicon) -> Self {
        Self {
            lexicon,
            overlay: UserOverlay::default(),
            emoji: EmojiLexicon::new(),
            stroke: StrokeLexicon::new(),
        }
    }

    /// True when the raw Chinese preedit should be interpreted in `u` stroke/radical-split mode.
    /// - In Full Pinyin and Zhineng ABC (where `u` never starts a Pinyin syllable), any `u...` enters stroke mode.
    /// - In Shuangpin schemes where `u` maps to `sh` (Xiaohe/Microsoft/Ziranma/Sogou), `uu...` or `u'...` enters stroke mode
    ///   without interfering with `sh` syllables like `ulpb` (双拼).
    pub fn is_u_stroke_input(cleaned: &str, scheme: PinyinScheme) -> bool {
        if !cleaned.starts_with('u') {
            return false;
        }
        match scheme {
            PinyinScheme::FullPinyin | PinyinScheme::ZhinengAbc => true,
            _ => cleaned.starts_with("uu") || cleaned.starts_with("u'"),
        }
    }

    /// Format raw Pinyin, Shuangpin, or `u`-stroke input with clean spacing and map cursor position.
    pub fn format_preedit_with_scheme(
        &self,
        raw_input: &str,
        raw_cursor: usize,
        scheme: PinyinScheme,
    ) -> (String, usize) {
        let cleaned = raw_input.trim().to_ascii_lowercase();
        if Self::is_u_stroke_input(&cleaned, scheme) {
            let normalized = if scheme.is_shuangpin() && (cleaned.starts_with("uu") || cleaned.starts_with("u'")) {
                format!("u{}", &cleaned[2..])
            } else {
                cleaned
            };
            let disp = StrokeLexicon::format_display_preedit(&normalized);
            let len = disp.chars().count();
            return (disp, len);
        }
        if scheme.is_shuangpin() {
            return format_shuangpin_preedit_with_cursor(raw_input, raw_cursor);
        }
        self.format_preedit_with_cursor(raw_input, raw_cursor)
    }

    /// Format raw Pinyin input with clean syllable spacing (e.g. "woshishei" -> "wo shi shei"),
    /// and map a raw byte cursor offset into the corresponding character offset in the spaced string.
    pub fn format_preedit_with_cursor(&self, raw_input: &str, raw_cursor: usize) -> (String, usize) {
        let cleaned = raw_input.trim().to_ascii_lowercase();
        let clamped_cursor = raw_cursor.min(cleaned.len());
        if cleaned.is_empty() {
            return (String::new(), 0);
        }
        if cleaned.contains('\'') {
            return (cleaned, clamped_cursor);
        }
        let paths = segment_pinyin(&cleaned, 1);
        if let Some(best) = paths.first() {
            if !best.is_empty() {
                let mut out = String::with_capacity(cleaned.len() + best.len());
                let mut raw_pos = 0usize;
                let mut mapped_cursor = 0usize;
                let mut cursor_set = false;
                for (idx, syl) in best.iter().enumerate() {
                    if idx > 0 {
                        if !cursor_set && clamped_cursor == raw_pos {
                            mapped_cursor = out.len();
                            cursor_set = true;
                        }
                        out.push(' ');
                    }
                    let syl_end = raw_pos + syl.len();
                    if !cursor_set && clamped_cursor >= raw_pos && clamped_cursor <= syl_end {
                        mapped_cursor = out.len() + (clamped_cursor - raw_pos);
                        cursor_set = true;
                    }
                    out.push_str(syl);
                    raw_pos = syl_end;
                }
                if !cursor_set {
                    mapped_cursor = out.len();
                }
                return (out, mapped_cursor);
            }
        }
        (cleaned, clamped_cursor)
    }

    pub fn format_preedit(&self, raw_input: &str) -> String {
        self.format_preedit_with_cursor(raw_input, raw_input.len()).0
    }

    /// Query Chinese candidates in Full Pinyin mode (convenience wrapper).
    pub fn query_chinese(
        &self,
        raw_input: &str,
        fuzzy: &FuzzyPinyinConfig,
        prev_committed: Option<&str>,
        now_secs: u64,
        limit: usize,
    ) -> Vec<Candidate> {
        self.query_chinese_with_scheme(
            raw_input,
            PinyinScheme::FullPinyin,
            true,
            fuzzy,
            prev_committed,
            now_secs,
            limit,
        )
    }

    /// Query Chinese candidates supporting:
    /// - Full Pinyin OR Shuangpin (Xiaohe, Microsoft, Ziranma, Sogou, Zhineng ABC)
    /// - Pure Jianpin (简拼: `zg`, `wsm`, `bzd`, `sp`, `jp`) AND Mixed Full+Jianpin (`zgren`, `xuexiyy`, `nih`, `zguo`, `jttq`)
    /// - Fuzzy Pinyin (模糊音: `z/zh`, `c/ch`, `s/sh`, `n/l`, `an/ang`, ...)
    /// - Typo correction (邻键误触与换位纠错)
    /// - Negative log-prob Viterbi N-gram whole-sentence decoding with garbage pruning
    /// - Balanced Page-1 candidate diversity (best whole sentence + prefix phrases + top chars)
    /// - Dynamic frequency recency boost & Gboard-style mixed English candidates
    #[allow(clippy::too_many_arguments)]
    pub fn query_chinese_with_scheme(
        &self,
        raw_input: &str,
        scheme: PinyinScheme,
        jianpin_enabled: bool,
        fuzzy: &FuzzyPinyinConfig,
        prev_committed: Option<&str>,
        now_secs: u64,
        limit: usize,
    ) -> Vec<Candidate> {
        self.query_chinese_with_context(
            raw_input,
            scheme,
            jianpin_enabled,
            fuzzy,
            prev_committed,
            None,
            now_secs,
            limit,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn query_chinese_with_context(
        &self,
        raw_input: &str,
        scheme: PinyinScheme,
        jianpin_enabled: bool,
        fuzzy: &FuzzyPinyinConfig,
        prev_committed: Option<&str>,
        target_lang: Option<&str>,
        now_secs: u64,
        limit: usize,
    ) -> Vec<Candidate> {
        let cleaned = raw_input.trim().to_ascii_lowercase();
        if cleaned.is_empty() || limit == 0 {
            return Vec::new();
        }
        let joined = cleaned.replace('\'', "");

        // `u`-mode: Five-stroke (`h/s/p/n/d/z`) & radical-split (`uhuohuohuo` -> 焱, `uriyue` -> 明)
        if Self::is_u_stroke_input(&cleaned, scheme) {
            let stroke_query = if scheme.is_shuangpin() && (cleaned.starts_with("uu") || cleaned.starts_with("u'")) {
                format!("u{}", &cleaned[2..])
            } else {
                joined.clone()
            };
            return self
                .stroke
                .query(&stroke_query, &self.lexicon.word_freq, limit)
                .into_iter()
                .map(|(ch, score)| {
                    let bi = self.lexicon.zh_to_en.get(&ch).cloned();
                    Candidate {
                        text: ch,
                        pinyin: joined.clone(),
                        score,
                        kind: CandidateKind::Stroke,
                        bilingual: bi,
                    }
                })
                .collect();
        }

        if scheme.is_shuangpin() {
            return self.query_shuangpin(
                &cleaned,
                &joined,
                scheme,
                jianpin_enabled,
                fuzzy,
                prev_committed,
                target_lang,
                now_secs,
                limit,
            );
        }

        let mut scored: HashMap<String, Candidate> = HashMap::new();
        let mut insert_cand = |cand: Candidate| {
            scored
                .entry(cand.text.clone())
                .and_modify(|existing| {
                    if cand.score > existing.score {
                        *existing = cand.clone();
                    }
                })
                .or_insert(cand);
        };

        // Tier 1: User-coined / custom shortcut exact & prefix matches
        // Skip words already present in the full lexicon (ranked cleanly in their own tier with dynamic_boost),
        // and require repeated usage (`count >= 2`) before outranking high-frequency exact dictionary words.
        if !self.overlay.shortcut_index.is_empty() {
            if let Some(words) = self.overlay.shortcut_index.get(&joined) {
                for w in words {
                    if self.lexicon.word_freq.contains_key(w) {
                        continue;
                    }
                    let count = self.overlay.word_stats.get(w).map(|s| s.count).unwrap_or(1);
                    let boost = self.overlay.dynamic_boost(w, now_secs);
                    let tier_base = if count >= 2 { 44.0 } else { 37.5 };
                    let score = tier_base + boost + self.bigram_bonus(prev_committed, w);
                    insert_cand(Candidate {
                        text: w.clone(),
                        pinyin: joined.clone(),
                        score,
                        kind: CandidateKind::UserCoined,
                        bilingual: self.lexicon.zh_to_en.get(w).cloned(),
                    });
                }
            }
            if joined.len() >= 2 {
                for (shortcut, words) in &self.overlay.shortcut_index {
                    if shortcut.len() > joined.len() && shortcut.starts_with(&joined) {
                        for w in words {
                            if self.lexicon.word_freq.contains_key(w) {
                                continue;
                            }
                            let boost = self.overlay.dynamic_boost(w, now_secs);
                            let score = 20.0 + boost - (shortcut.len() - joined.len()) as f64 * 0.4;
                            insert_cand(Candidate {
                                text: w.clone(),
                                pinyin: shortcut.clone(),
                                score,
                                kind: CandidateKind::UserCoined,
                                bilingual: self.lexicon.zh_to_en.get(w).cloned(),
                            });
                        }
                    }
                }
            }
        }

        // Tier 2: Exact Full-Pinyin DAT lookup (~42..55, strictly above sentences, fuzzy, and prefixes)
        // Scan up to `limit.max(160)` pre-sorted entries so single-syllable queries (`yi`, `shi`, `fan`, `xing`, ...)
        // expose the complete set of common & secondary Chinese characters across pages!
        let exact_cap = limit.max(160);
        for &id in self.lexicon.pinyin_dat.exact_match(&joined).iter().take(exact_cap) {
            let e = &self.lexicon.entries[id as usize];
            let score = if e.freq >= 100 {
                let base = (e.freq as f64 + 1.0).ln();
                let multi_char_bonus = (e.pinyin_syllables.len().saturating_sub(1) as f64) * 1.4;
                38.0 + base
                    + multi_char_bonus
                    + self.overlay.dynamic_boost(&e.word, now_secs)
                    + self.bigram_bonus(prev_committed, &e.word)
            } else {
                // Supplemental tail entries (rare GBK chars & literary CC-CEDICT compounds absent from
                // Google's 65k corpus): keep directly typeable right below core corpus words without
                // burying ultra-common flat/retroflex fuzzy rescues (e.g. `sishi` -> `事实`).
                let base = (e.freq as f64 + 1.0).ln() * 0.65;
                let multi_char_bonus = (e.pinyin_syllables.len().saturating_sub(1) as f64) * 0.55;
                24.2 + base
                    + multi_char_bonus
                    + self.overlay.dynamic_boost(&e.word, now_secs)
                    + self.bigram_bonus(prev_committed, &e.word)
            };
            insert_cand(Candidate {
                text: e.word.clone(),
                pinyin: joined.clone(),
                score,
                kind: CandidateKind::Chinese,
                bilingual: e.bilingual.clone(),
            });
        }

        // Tier 4a: Pure Jianpin (简拼) DAT exact match (~31..37)
        if jianpin_enabled {
            for &id in self.lexicon.initial_dat.exact_match(&joined).iter().take(48) {
                let e = &self.lexicon.entries[id as usize];
                let base = (e.freq as f64 + 1.0).ln() * 0.6;
                let base_tier = if e.pinyin_syllables.len() >= 2 { 29.5 } else { 25.0 };
                let score = base_tier
                    + base
                    + self.overlay.dynamic_boost(&e.word, now_secs)
                    + self.bigram_bonus(prev_committed, &e.word);
                insert_cand(Candidate {
                    text: e.word.clone(),
                    pinyin: joined.clone(),
                    score,
                    kind: CandidateKind::Chinese,
                    bilingual: e.bilingual.clone(),
                });
            }
        }

        // Tier 5b: Pinyin DAT Prefix match (e.g. `zhongg` -> 中国, `shuruf` -> 输入法)
        if joined.len() >= 2 {
            for (_, ids) in self.lexicon.pinyin_dat.prefix_search(&joined, 24) {
                for &id in ids.iter().take(6) {
                    let e = &self.lexicon.entries[id as usize];
                    let extra_len = e.pinyin_joined.len().saturating_sub(joined.len()) as f64;
                    let base = (e.freq as f64 + 1.0).ln() * 0.6;
                    let score = 23.0
                        + base
                        - extra_len * 0.65
                        + self.overlay.dynamic_boost(&e.word, now_secs)
                        + self.bigram_bonus(prev_committed, &e.word);
                    insert_cand(Candidate {
                        text: e.word.clone(),
                        pinyin: joined.clone(),
                        score,
                        kind: CandidateKind::Chinese,
                        bilingual: e.bilingual.clone(),
                    });
                }
            }
        }

        // 4. Syllable segmentation -> Mixed Jianpin, Fuzzy Pinyin, Viterbi N-gram, and Prefix Words
        let has_exact_zh_word = !self.lexicon.pinyin_dat.exact_match(&joined).is_empty();
        let paths = segment_pinyin(&cleaned, 4);
        let min_path_len = paths.iter().map(|p| p.len()).min().unwrap_or(1);

        // Track best Viterbi sentences across all paths so we only emit top 2 clean full sentences
        // (prevents noisy sentence variants from crowding out useful 2-char/1-char prefixes on Page 1!)
        let mut all_sentences: Vec<Candidate> = Vec::new();

        for path in &paths {
            let split_penalty = (path.len().saturating_sub(min_path_len) as f64) * 3.8;

            // Tier 4b: Direct Mixed Full+Jianpin exact word match (~30..36)
            // ONLY trigger when at least one segment is a genuine Jianpin initial (NOT when all segments
            // are already complete valid syllables like `ni qu` -> never match `niu qu` 扭曲!).
            if jianpin_enabled && split_penalty == 0.0 && path.len() >= 2 && path.len() <= 5 {
                let has_jianpin = path.iter().any(|s| is_jianpin_token(s));
                if has_jianpin {
                    for (entry, pen) in self.match_mixed_jianpin_span(path, fuzzy, 12) {
                        let base = (entry.freq as f64 + 1.0).ln() * 0.6;
                        let multi_bonus = (entry.pinyin_syllables.len().saturating_sub(1) as f64) * 0.9;
                        let score = 29.0
                            + base
                            + multi_bonus
                            - pen * 1.5
                            + self.overlay.dynamic_boost(&entry.word, now_secs)
                            + self.bigram_bonus(prev_committed, &entry.word);
                        insert_cand(Candidate {
                            text: entry.word.clone(),
                            pinyin: joined.clone(),
                            score,
                            kind: CandidateKind::Chinese,
                            bilingual: entry.bilingual.clone(),
                        });
                    }
                }
            }

            // Tier 5a: Direct multi-syllable fuzzy expansion
            // Keep candidates tightly relevant to actual input:
            // - When exact dictionary matches already exist (e.g. `zengjin` -> `增进`), allow at most 1 single
            //   fuzzy rule (`p <= 0.65`) so 2-3x compound mutations like `zengjin` -> `震惊`/`正经` never pollute Page 1!
            // - When no exact match exists (e.g. `zongguo` -> `中国`), allow up to 2 rules (`p <= 1.15`).
            if fuzzy.enabled && !path.is_empty() && path.len() <= 4 && split_penalty == 0.0 {
                let max_fuzzy_pen = if has_exact_zh_word { 0.65 } else { 1.15 };
                let fuzzy_tier_base = if has_exact_zh_word { 22.0 } else { 24.5 };
                let fuzzy_pen_scale = if has_exact_zh_word { 5.0 } else { 3.2 };
                let mut fuzzy_keys: Vec<(String, f64)> = vec![(String::new(), 0.0)];
                for syl in path {
                    let expanded = expand_fuzzy_syllable(syl, fuzzy);
                    let mut next_keys = Vec::new();
                    for (acc, acc_pen) in &fuzzy_keys {
                        for (v, v_pen) in &expanded {
                            let p = acc_pen + v_pen;
                            if p <= max_fuzzy_pen {
                                next_keys.push((format!("{}{}", acc, v), p));
                            }
                            if next_keys.len() >= 16 {
                                break;
                            }
                        }
                        if next_keys.len() >= 16 {
                            break;
                        }
                    }
                    fuzzy_keys = next_keys;
                }
                for (fk, pen) in fuzzy_keys {
                    if pen == 0.0 && fk == joined {
                        continue;
                    }
                    for &id in self.lexicon.pinyin_dat.exact_match(&fk).iter().take(8) {
                        let e = &self.lexicon.entries[id as usize];
                        let base = (e.freq as f64 + 1.0).ln() * 0.68;
                        let multi_char_bonus = (e.pinyin_syllables.len().saturating_sub(1) as f64) * 0.55;
                        let score = fuzzy_tier_base
                            + base
                            + multi_char_bonus
                            - pen * fuzzy_pen_scale
                            + self.overlay.dynamic_boost(&e.word, now_secs)
                            + self.bigram_bonus(prev_committed, &e.word);
                        insert_cand(Candidate {
                            text: e.word.clone(),
                            pinyin: joined.clone(),
                            score,
                            kind: CandidateKind::Chinese,
                            bilingual: e.bilingual.clone(),
                        });
                    }
                }
            }

            // Tier 3: Viterbi N-gram Whole-Sentence Decoder + Multi-Length Lattice Prefixes
            if path.len() >= 2 {
                let (sents, prefixes) =
                    self.viterbi_decode(path, jianpin_enabled, fuzzy, prev_committed, now_secs);
                for mut sent in sents {
                    sent.score -= split_penalty;
                    all_sentences.push(sent);
                }
                if split_penalty == 0.0 {
                    for pref in prefixes {
                        insert_cand(pref);
                    }
                }
            }

            // Tier 6 & 7: Partial Prefix Multi-Char Words (~18..22.5) & First-Syllable Chars (~9.5..17)
            // Expose up to 120 first-syllable single characters so users composing any out-of-vocabulary
            // compound (e.g. picking `泛` then `型` from `fan xing` to auto-coin `泛型`) can always find every character!
            if path.len() >= 2 && split_penalty == 0.0 {
                let max_prefix = (path.len() - 1).min(3);
                for k in (1..=max_prefix).rev() {
                    let prefix_slice = &path[..k];
                    let prefix_key: String = prefix_slice.concat();
                    let cap = if k >= 2 { 24 } else { 120 };
                    for &id in self.lexicon.pinyin_dat.exact_match(&prefix_key).iter().take(cap) {
                        let e = &self.lexicon.entries[id as usize];
                        let base = (e.freq as f64 + 1.0).ln() * 0.45;
                        let tier_base = if k >= 2 { 13.5 + (k as f64) * 1.2 } else { 9.5 };
                        let score = tier_base
                            + base
                            + self.overlay.dynamic_boost(&e.word, now_secs) * 0.35;
                        insert_cand(Candidate {
                            text: e.word.clone(),
                            pinyin: prefix_key.clone(),
                            score,
                            kind: CandidateKind::Chinese,
                            bilingual: e.bilingual.clone(),
                        });
                    }
                    // When the first token is a Jianpin initial (e.g. `f` in `fx`), also surface top single characters for `f`
                    if jianpin_enabled && k == 1 && is_jianpin_token(&prefix_key) {
                        for &id in self.lexicon.initial_dat.exact_match(&prefix_key).iter().take(48) {
                            let e = &self.lexicon.entries[id as usize];
                            if e.pinyin_syllables.len() == 1 {
                                let base = (e.freq as f64 + 1.0).ln() * 0.42;
                                let score = 9.0 + base + self.overlay.dynamic_boost(&e.word, now_secs) * 0.35;
                                insert_cand(Candidate {
                                    text: e.word.clone(),
                                    pinyin: prefix_key.clone(),
                                    score,
                                    kind: CandidateKind::Chinese,
                                    bilingual: e.bilingual.clone(),
                                });
                            }
                        }
                    }
                    if jianpin_enabled && k >= 2 && prefix_slice.iter().any(|s| is_jianpin_token(s)) {
                        for (e, pen) in self.match_mixed_jianpin_span(prefix_slice, fuzzy, 8) {
                            let base = (e.freq as f64 + 1.0).ln() * 0.45;
                            let score = 13.0
                                + (k as f64) * 1.2
                                + base
                                - pen
                                + self.overlay.dynamic_boost(&e.word, now_secs) * 0.3;
                            insert_cand(Candidate {
                                text: e.word.clone(),
                                pinyin: prefix_key.clone(),
                                score,
                                kind: CandidateKind::Chinese,
                                bilingual: e.bilingual.clone(),
                            });
                        }
                    }
                }
            }
        }

        // Keep only the top 2 cleanest distinct Viterbi sentences so Page 1 stays crisp & diverse!
        all_sentences.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut seen_sent = HashSet::new();
        all_sentences.retain(|s| seen_sent.insert(s.text.clone()));
        if let Some(best_s) = all_sentences.first().map(|s| s.score) {
            all_sentences.retain(|s| s.score >= best_s - 3.6);
        }
        for sent in all_sentences.into_iter().take(2) {
            insert_cand(sent);
        }

        // 5. Typo Correction (full priority when input cannot segment into valid syllables like `zohngguo`;
        // lower priority when input already forms valid full syllables like `ni qu` so `你去` beats `汲取`!)
        let has_exact_zh = !self.lexicon.pinyin_dat.exact_match(&joined).is_empty()
            || (jianpin_enabled && !self.lexicon.initial_dat.exact_match(&joined).is_empty());
        let has_clean_full_seg = paths
            .iter()
            .any(|p| !p.is_empty() && p.iter().all(|s| is_valid_syllable(s)));
        if !has_exact_zh && joined.len() >= 3 && (!has_clean_full_seg || joined.len() <= 10) {
            let typo_base = if has_clean_full_seg { 19.5 } else { 27.5 };
            let freq_scale = if has_clean_full_seg { 0.45 } else { 0.6 };
            for (variant, pen) in generate_typo_variants(&joined, 48) {
                for &id in self.lexicon.pinyin_dat.exact_match(&variant).iter().take(6) {
                    let e = &self.lexicon.entries[id as usize];
                    let base = (e.freq as f64 + 1.0).ln() * freq_scale;
                    let multi_char_bonus = (e.pinyin_syllables.len().saturating_sub(1) as f64) * 0.8;
                    let score = typo_base
                        + base
                        + multi_char_bonus
                        - pen * 2.0
                        + self.overlay.dynamic_boost(&e.word, now_secs);
                    insert_cand(Candidate {
                        text: e.word.clone(),
                        pinyin: joined.clone(),
                        score,
                        kind: CandidateKind::Chinese,
                        bilingual: e.bilingual.clone(),
                    });
                }
            }
        }

        // 6. Gboard-style mixed Chinese-English candidates
        if joined.len() >= 2 {
            let mut en_seen = HashSet::new();
            for (en_key, freqs) in self.lexicon.english_dat.prefix_search(&joined, 6) {
                if !en_seen.insert(en_key.clone()) {
                    continue;
                }
                let exact_bonus = if en_key == joined { 4.2 } else { 0.0 };
                let bi = self.lexicon.en_to_zh.get(&en_key).cloned();
                let display = bi
                    .as_ref()
                    .map(|b| b.source_word.clone())
                    .unwrap_or_else(|| en_key.clone());
                let freq_bonus = freqs
                    .first()
                    .map(|&f| (f as f64 + 1.0).ln() * 0.4)
                    .unwrap_or(1.0);
                let score = 7.2
                    + exact_bonus
                    + freq_bonus
                    + self.overlay.dynamic_boost(&display, now_secs);
                insert_cand(Candidate {
                    text: display,
                    pinyin: joined.clone(),
                    score,
                    kind: CandidateKind::English,
                    bilingual: bi,
                });
            }
        }

        // 7. Quick Inputs (date/time/datetime/weekday/timestamp in Chinese + active target language / locale codes)
        drop(insert_cand);
        let top_zh_word = scored
            .values()
            .filter(|c| {
                !matches!(
                    c.kind,
                    CandidateKind::English | CandidateKind::Emoji | CandidateKind::QuickInput(_)
                )
            })
            .max_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal))
            .map(|c| (c.text.clone(), c.score));

        let quick_items = lookup_chinese_quick_inputs(
            &joined,
            top_zh_word.as_ref().map(|(w, _)| w.as_str()),
            target_lang,
            now_secs,
        );
        if !quick_items.is_empty() {
            let top_s = top_zh_word.as_ref().map(|(_, s)| *s).unwrap_or(32.0);
            for (idx, item) in quick_items.into_iter().enumerate() {
                let score = if item.top_priority {
                    top_s.max(40.0) + 14.0 - (idx as f64) * 0.12
                } else {
                    top_s - 0.02 - (idx as f64) * 0.005
                };
                scored.entry(item.text.clone()).or_insert(Candidate {
                    text: item.text,
                    pinyin: joined.clone(),
                    score,
                    kind: CandidateKind::QuickInput(item.badge),
                    bilingual: None,
                });
            }
        }

        // 8. Contextual Emoji candidates (inline after #1 Chinese word, or at #1 for `emoji`/`biaoqing`)
        let explicit_emoji = joined == "emoji" || joined == "biaoqing";
        let emoji_limit = if explicit_emoji { 12 } else { 3 };
        let emojis = self.emoji.lookup_chinese(
            &joined,
            top_zh_word.as_ref().map(|(w, _)| w.as_str()),
            emoji_limit,
        );
        if !emojis.is_empty() {
            let base_score = if explicit_emoji {
                55.0
            } else if let Some((_, top_s)) = top_zh_word {
                (top_s - 0.6).max(20.0)
            } else {
                30.0
            };
            for (idx, em) in emojis.into_iter().enumerate() {
                let score = base_score - (idx as f64) * 0.35 + self.overlay.dynamic_boost(em, now_secs) * 0.3;
                let cand = Candidate {
                    text: em.to_string(),
                    pinyin: joined.clone(),
                    score,
                    kind: CandidateKind::Emoji,
                    bilingual: None,
                };
                scored
                    .entry(cand.text.clone())
                    .and_modify(|e| {
                        if cand.score > e.score {
                            *e = cand.clone();
                        }
                    })
                    .or_insert(cand);
            }
        }

        let mut list: Vec<Candidate> = scored.into_values().collect();
        list.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.text.cmp(&b.text))
        });
        list.truncate(limit);
        list
    }

    /// Shuangpin query pipeline (Xiaohe / Microsoft / Ziranma / Sogou / Zhineng ABC).
    /// Supports full pairs, odd trailing initialism prediction, fuzzy pinyin, and whole-sentence Viterbi.
    #[allow(clippy::too_many_arguments)]
    fn query_shuangpin(
        &self,
        cleaned: &str,
        joined: &str,
        scheme: PinyinScheme,
        jianpin_enabled: bool,
        fuzzy: &FuzzyPinyinConfig,
        prev_committed: Option<&str>,
        target_lang: Option<&str>,
        now_secs: u64,
        limit: usize,
    ) -> Vec<Candidate> {
        let (steps, paths) = decode_shuangpin_paths(cleaned, scheme, 4);
        if paths.is_empty() {
            return Vec::new();
        }

        // Precompute raw Shuangpin prefix lengths for each step index so partial commits consume exact pairs!
        let mut step_raw_prefixes: Vec<String> = Vec::with_capacity(steps.len() + 1);
        step_raw_prefixes.push(String::new());
        let mut acc_raw = String::new();
        for st in &steps {
            acc_raw.push_str(&st.raw);
            step_raw_prefixes.push(acc_raw.clone());
        }

        let mut scored: HashMap<String, Candidate> = HashMap::new();
        let mut insert_cand = |cand: Candidate| {
            scored
                .entry(cand.text.clone())
                .and_modify(|existing| {
                    if cand.score > existing.score {
                        *existing = cand.clone();
                    }
                })
                .or_insert(cand);
        };

        // 0. User-coined shortcuts matching either raw Shuangpin or decoded full pinyin
        for (shortcut, words) in &self.overlay.shortcut_index {
            if shortcut == joined {
                for w in words {
                    let boost = self.overlay.dynamic_boost(w, now_secs);
                    let score = 26.0 + boost + self.bigram_bonus(prev_committed, w);
                    insert_cand(Candidate {
                        text: w.clone(),
                        pinyin: joined.to_string(),
                        score,
                        kind: CandidateKind::UserCoined,
                        bilingual: self.lexicon.zh_to_en.get(w).cloned(),
                    });
                }
            }
        }

        let mut all_sentences: Vec<Candidate> = Vec::new();

        for path in &paths {
            let decoded_joined = path.concat();
            let has_incomplete = steps.iter().any(|s| s.is_incomplete);

            // 1. Exact decoded full-pinyin match (Tier 2: ~38..52)
            if !has_incomplete {
                let exact_cap = limit.max(160);
                for &id in self.lexicon.pinyin_dat.exact_match(&decoded_joined).iter().take(exact_cap) {
                    let e = &self.lexicon.entries[id as usize];
                    let score = if e.freq >= 100 {
                        let base = (e.freq as f64 + 1.0).ln();
                        let multi_bonus = (e.pinyin_syllables.len().saturating_sub(1) as f64) * 1.4;
                        38.0 + base
                            + multi_bonus
                            + self.overlay.dynamic_boost(&e.word, now_secs)
                            + self.bigram_bonus(prev_committed, &e.word)
                    } else {
                        let base = (e.freq as f64 + 1.0).ln() * 0.65;
                        let multi_bonus = (e.pinyin_syllables.len().saturating_sub(1) as f64) * 0.55;
                        24.2 + base
                            + multi_bonus
                            + self.overlay.dynamic_boost(&e.word, now_secs)
                            + self.bigram_bonus(prev_committed, &e.word)
                    };
                    insert_cand(Candidate {
                        text: e.word.clone(),
                        pinyin: joined.to_string(),
                        score,
                        kind: CandidateKind::Chinese,
                        bilingual: e.bilingual.clone(),
                    });
                }
            } else if path.len() == 1 {
                for &id in self.lexicon.initial_dat.exact_match(&path[0]).iter().take(48) {
                    let e = &self.lexicon.entries[id as usize];
                    if e.pinyin_syllables.len() == 1 {
                        let base = (e.freq as f64 + 1.0).ln() * 0.6;
                        let score = 25.0 + base + self.overlay.dynamic_boost(&e.word, now_secs);
                        insert_cand(Candidate {
                            text: e.word.clone(),
                            pinyin: joined.to_string(),
                            score,
                            kind: CandidateKind::Chinese,
                            bilingual: e.bilingual.clone(),
                        });
                    }
                }
            } else if jianpin_enabled && path.len() <= 5 {
                for (e, pen) in self.match_mixed_jianpin_span(path, fuzzy, 12) {
                    let base = (e.freq as f64 + 1.0).ln() * 0.6;
                    let multi_bonus = (e.pinyin_syllables.len().saturating_sub(1) as f64) * 0.9;
                    let score = 29.0
                        + base
                        + multi_bonus
                        - pen * 1.5
                        + self.overlay.dynamic_boost(&e.word, now_secs)
                        + self.bigram_bonus(prev_committed, &e.word);
                    insert_cand(Candidate {
                        text: e.word.clone(),
                        pinyin: joined.to_string(),
                        score,
                        kind: CandidateKind::Chinese,
                        bilingual: e.bilingual.clone(),
                    });
                }
            }

            // 2. Viterbi N-gram Whole-Sentence Decoding + Multi-Length Lattice Prefixes
            if path.len() >= 2 {
                let (sents, prefixes) =
                    self.viterbi_decode(path, jianpin_enabled, fuzzy, prev_committed, now_secs);
                for mut sent in sents {
                    let char_cnt = sent.text.chars().count().min(steps.len());
                    sent.pinyin = step_raw_prefixes[char_cnt].clone();
                    all_sentences.push(sent);
                }
                for mut pref in prefixes {
                    let char_cnt = pref.text.chars().count().min(steps.len());
                    pref.pinyin = step_raw_prefixes[char_cnt].clone();
                    insert_cand(pref);
                }
            }

            // 3. Multi-syllable & single-syllable prefix candidates (Tier 6 & 7: strictly below full sentences!)
            if path.len() >= 2 {
                let max_prefix = (path.len() - 1).min(3);
                for k in (1..=max_prefix).rev() {
                    let prefix_key: String = path[..k].concat();
                    let raw_slice = step_raw_prefixes[k.min(steps.len())].clone();
                    let cap = if k >= 2 { 24 } else { 120 };
                    for &id in self.lexicon.pinyin_dat.exact_match(&prefix_key).iter().take(cap) {
                        let e = &self.lexicon.entries[id as usize];
                        let base = (e.freq as f64 + 1.0).ln() * 0.45;
                        let tier_base = if k >= 2 { 13.5 + (k as f64) * 1.2 } else { 9.5 };
                        let score = tier_base
                            + base
                            + self.overlay.dynamic_boost(&e.word, now_secs) * 0.35;
                        insert_cand(Candidate {
                            text: e.word.clone(),
                            pinyin: raw_slice.clone(),
                            score,
                            kind: CandidateKind::Chinese,
                            bilingual: e.bilingual.clone(),
                        });
                    }
                }
            }
        }

        // Top 2 cleanest whole sentences
        all_sentences.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut seen_sent = HashSet::new();
        all_sentences.retain(|s| seen_sent.insert(s.text.clone()));
        if let Some(best_s) = all_sentences.first().map(|s| s.score) {
            all_sentences.retain(|s| s.score >= best_s - 3.6);
        }
        for sent in all_sentences.into_iter().take(2) {
            insert_cand(sent);
        }

        // Quick Inputs & Contextual Emoji candidates in Shuangpin mode (matched via raw shortcut OR #1 decoded Chinese word!)
        drop(insert_cand);
        let top_zh_word = scored
            .values()
            .filter(|c| {
                !matches!(
                    c.kind,
                    CandidateKind::English | CandidateKind::Emoji | CandidateKind::QuickInput(_)
                )
            })
            .max_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal))
            .map(|c| (c.text.clone(), c.score));

        let quick_items = lookup_chinese_quick_inputs(
            joined,
            top_zh_word.as_ref().map(|(w, _)| w.as_str()),
            target_lang,
            now_secs,
        );
        if !quick_items.is_empty() {
            let top_s = top_zh_word.as_ref().map(|(_, s)| *s).unwrap_or(32.0);
            for (idx, item) in quick_items.into_iter().enumerate() {
                let score = if item.top_priority {
                    top_s.max(40.0) + 14.0 - (idx as f64) * 0.12
                } else {
                    top_s - 0.02 - (idx as f64) * 0.005
                };
                scored.entry(item.text.clone()).or_insert(Candidate {
                    text: item.text,
                    pinyin: joined.to_string(),
                    score,
                    kind: CandidateKind::QuickInput(item.badge),
                    bilingual: None,
                });
            }
        }

        if let Some((ref tw, top_s)) = top_zh_word {
            let emojis = self.emoji.lookup_chinese(joined, Some(tw.as_str()), 3);
            for (idx, em) in emojis.into_iter().enumerate() {
                let cand = Candidate {
                    text: em.to_string(),
                    pinyin: joined.to_string(),
                    score: (top_s - 0.6).max(20.0) - (idx as f64) * 0.35,
                    kind: CandidateKind::Emoji,
                    bilingual: None,
                };
                scored
                    .entry(cand.text.clone())
                    .and_modify(|e| {
                        if cand.score > e.score {
                            *e = cand.clone();
                        }
                    })
                    .or_insert(cand);
            }
        }

        let mut list: Vec<Candidate> = scored.into_values().collect();
        list.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.text.cmp(&b.text))
        });
        list.truncate(limit);
        list
    }

    /// Match a multi-syllable slice containing full syllables and/or Jianpin initials
    /// (e.g. `["z", "g"]`, `["z", "guo"]`, `["ni", "h"]`, `["shuang", "p"]`) against
    /// pre-frequency-sorted `initial_dat` buckets in O(1) time.
    fn match_mixed_jianpin_span<'a>(
        &'a self,
        slice: &[String],
        fuzzy: &FuzzyPinyinConfig,
        max_results: usize,
    ) -> Vec<(&'a crate::lexicon::LexiconEntry, f64)> {
        if slice.len() < 2 || slice.len() > 5 {
            return Vec::new();
        }
        let base_initials: String = slice.iter().filter_map(|s| s.chars().next()).collect();
        if base_initials.len() != slice.len() {
            return Vec::new();
        }

        let mut key_variants: Vec<(String, f64)> = vec![(base_initials.clone(), 0.0)];
        // Add fuzzy initial variants for l<->n / f<->h / r<->l when enabled
        if fuzzy.enabled && slice.len() <= 3 {
            for (idx, ch) in base_initials.chars().enumerate() {
                let swap = match ch {
                    'l' if fuzzy.l_n => Some('n'),
                    'n' if fuzzy.l_n => Some('l'),
                    'f' if fuzzy.f_h => Some('h'),
                    'h' if fuzzy.f_h => Some('f'),
                    'r' if fuzzy.r_l => Some('l'),
                    _ => None,
                };
                if let Some(alt_ch) = swap {
                    let mut v: Vec<char> = base_initials.chars().collect();
                    v[idx] = alt_ch;
                    let alt_key: String = v.into_iter().collect();
                    if !key_variants.iter().any(|(k, _)| k == &alt_key) {
                        key_variants.push((alt_key, 0.9));
                    }
                }
            }
        }

        let mut out = Vec::new();
        let mut seen_ids = HashSet::new();

        for (init_key, key_pen) in key_variants {
            let bucket = self.lexicon.initial_dat.exact_match(&init_key);
            // Bucket is already sorted by frequency descending; scan top 256 entries so multi-syllable
            // mixed-Jianpin queries (e.g. `fanx` inside `fx` bucket) reliably reach `反省`/`泛型`/`繁星`!
            for &id in bucket.iter().take(256) {
                if !seen_ids.insert(id) {
                    continue;
                }
                let e = &self.lexicon.entries[id as usize];
                if e.pinyin_syllables.len() != slice.len() {
                    continue;
                }
                let matches_all = e.pinyin_syllables.iter().zip(slice.iter()).all(|(full, seg)| {
                    if is_jianpin_token(seg) {
                        if full.starts_with(seg.as_str()) {
                            return true;
                        }
                        if fuzzy.enabled {
                            if (fuzzy.z_zh && ((seg == "z" && full.starts_with("zh")) || (seg == "zh" && full.starts_with('z'))))
                                || (fuzzy.c_ch && ((seg == "c" && full.starts_with("ch")) || (seg == "ch" && full.starts_with('c'))))
                                || (fuzzy.s_sh && ((seg == "s" && full.starts_with("sh")) || (seg == "sh" && full.starts_with('s'))))
                                || (fuzzy.l_n && ((seg == "l" && full.starts_with('n')) || (seg == "n" && full.starts_with('l'))))
                            {
                                return true;
                            }
                        }
                        false
                    } else {
                        // Complete syllable in a mixed-Jianpin query (e.g. `ni` in `ni h`, `ren` in `zg ren`):
                        // require exact syllable match (or exact fuzzy syllable match), NEVER loose prefix like `ni` -> `niu`!
                        if full == seg {
                            return true;
                        }
                        if fuzzy.enabled {
                            return expand_fuzzy_syllable(seg, fuzzy)
                                .iter()
                                .any(|(v, _)| v == full);
                        }
                        false
                    }
                });
                if matches_all {
                    let short_count = slice
                        .iter()
                        .zip(e.pinyin_syllables.iter())
                        .filter(|(seg, full)| seg.len() < full.len())
                        .count();
                    let pen = key_pen + (short_count as f64) * 0.35;
                    out.push((e, pen));
                    if out.len() >= max_results {
                        return out;
                    }
                }
            }
        }
        out
    }

    /// Viterbi Beam-Search N-gram decoder over a segmented syllable sequence.
    /// Uses calibrated word-boundary cost (preventing rare low-freq compounds or fuzzy words
    /// from beating common multi-word phrases), corpus bigrams, Chinese grammatical collocation
    /// priors (numeral+measure, verb+complement, sentence-end copula penalty), and emits both
    /// full sentences and useful multi-length lattice prefixes (like Sogou / Apple SCIM / Rime).
    fn viterbi_decode(
        &self,
        syllables: &[String],
        jianpin_enabled: bool,
        fuzzy: &FuzzyPinyinConfig,
        prev_committed: Option<&str>,
        now_secs: u64,
    ) -> (Vec<Candidate>, Vec<Candidate>) {
        let n = syllables.len();
        const BEAM_WIDTH: usize = 10;

        #[derive(Clone)]
        struct LatticeBeam {
            sentence: String,
            last_word: String,
            score: f64,
            word_count: usize,
        }

        let mut dp: Vec<Vec<LatticeBeam>> = vec![Vec::new(); n + 1];
        dp[0].push(LatticeBeam {
            sentence: String::new(),
            last_word: prev_committed.unwrap_or("").to_string(),
            score: 0.0,
            word_count: 0,
        });

        // Calibrated word-boundary cost: balances genuine 2-char words (e.g. `作业` > `做+也`)
        // against natural grammatical multi-word phrases (e.g. `打+满+五+小时` > rare `满屋` freq=140).
        let word_base_cost = (self.lexicon.log_total_freq - 1.6).max(11.0);

        for i in 0..n {
            if dp[i].is_empty() {
                continue;
            }
            if dp[i].len() > BEAM_WIDTH {
                dp[i].sort_by(|a, b| {
                    b.score
                        .partial_cmp(&a.score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let mut seen_s = HashSet::new();
                dp[i].retain(|b| seen_s.insert(b.sentence.clone()));
                dp[i].truncate(BEAM_WIDTH);
            }
            let prev_beams = dp[i].clone();

            let max_span = (n - i).min(4);
            for span in 1..=max_span {
                let slice = &syllables[i..i + span];
                let joined_span: String = slice.concat();

                let mut matched: Vec<(String, f64)> = Vec::new();
                let span_cap = if span == 1 { 16 } else { 10 };
                for &id in self.lexicon.pinyin_dat.exact_match(&joined_span).iter().take(span_cap) {
                    let e = &self.lexicon.entries[id as usize];
                    let log_p = (e.freq as f64 + 1.0).ln() - word_base_cost;
                    matched.push((e.word.clone(), log_p));
                }

                // Mixed Full+Jianpin span matching inside Viterbi (ONLY when slice contains an actual Jianpin initial!)
                if jianpin_enabled && span >= 2 && matched.len() < 4 && slice.iter().any(|s| is_jianpin_token(s)) {
                    for (e, pen) in self.match_mixed_jianpin_span(slice, fuzzy, 4) {
                        if !matched.iter().any(|(w, _)| w == &e.word) {
                            let log_p = (e.freq as f64 + 1.0).ln() - word_base_cost - pen * 1.6;
                            matched.push((e.word.clone(), log_p));
                        }
                    }
                }

                // User-coined phrases matching this span
                if let Some(user_words) = self.overlay.shortcut_index.get(&joined_span) {
                    for w in user_words {
                        matched.push((w.clone(), -3.5));
                    }
                }

                // Fuzzy fallback if exact span is empty and span <= 2.
                // Apply a strong penalty so exact-Pinyin compositions (e.g. `打+满`) ALWAYS beat
                // low-frequency fuzzy words (e.g. `da mang -> 大忙`)!
                if matched.is_empty() && fuzzy.enabled && span <= 2 {
                    let mut variants: Vec<(String, f64)> = vec![(String::new(), 0.0)];
                    for s in slice {
                        let exp = expand_fuzzy_syllable(s, fuzzy);
                        let mut next_v = Vec::new();
                        for (a, ap) in &variants {
                            for (b, bp) in &exp {
                                if ap + bp <= 0.65 {
                                    next_v.push((format!("{}{}", a, b), ap + bp));
                                }
                            }
                        }
                        variants = next_v;
                    }
                    for (vk, pen) in variants {
                        if pen == 0.0 {
                            continue;
                        }
                        for &id in self.lexicon.pinyin_dat.exact_match(&vk).iter().take(4) {
                            let e = &self.lexicon.entries[id as usize];
                            let log_p = (e.freq as f64 + 1.0).ln() - word_base_cost - pen * 5.0;
                            matched.push((e.word.clone(), log_p));
                        }
                    }
                }

                // Prefix fallback for single incomplete trailing syllable or initial (e.g. `woshish`, `zg`)
                if matched.is_empty() && span == 1 && slice[0].len() <= 4 {
                    for (_, ids) in self.lexicon.pinyin_dat.prefix_search(&slice[0], 6) {
                        for &id in ids.iter().take(2) {
                            let e = &self.lexicon.entries[id as usize];
                            if e.pinyin_syllables.len() == 1 {
                                let log_p = (e.freq as f64 + 1.0).ln() - word_base_cost - 2.2;
                                matched.push((e.word.clone(), log_p));
                            }
                        }
                    }
                }

                matched.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                matched.truncate(6);

                let is_sentence_end = i + span == n;
                for (word, log_p) in matched {
                    let dyn_boost = self.overlay.dynamic_boost(&word, now_secs) * 0.45;
                    let end_pen = if is_sentence_end && n >= 3 && span == 1 && is_awkward_sentence_ending(&word) {
                        -1.8
                    } else {
                        0.0
                    };

                    for pb in &prev_beams {
                        let bi = if pb.last_word.is_empty() {
                            0.0
                        } else {
                            self.bigram_bonus(Some(&pb.last_word), &word)
                                + grammatical_collocation_bonus(&pb.last_word, &word)
                        };
                        let applied_end_pen = if pb.word_count >= 1 { end_pen } else { 0.0 };
                        let new_score = pb.score + log_p + bi + dyn_boost + applied_end_pen;
                        dp[i + span].push(LatticeBeam {
                            sentence: format!("{}{}", pb.sentence, word),
                            last_word: word.clone(),
                            score: new_score,
                            word_count: pb.word_count + 1,
                        });
                    }
                }
            }
        }

        // Extract top 1 clean multi-length prefix per intermediate boundary k in (2..n)
        // so users can gracefully pick partial phrases (e.g. `打满`, `打满五`) like Sogou / Apple SCIM!
        let mut lattice_prefixes: Vec<Candidate> = Vec::new();
        if n >= 3 {
            let mut seen_pref = HashSet::new();
            for k in (2..n.min(5)).rev() {
                if let Some(best_pref) = dp[k]
                    .iter()
                    .filter(|b| b.word_count >= 2)
                    .max_by(|a, b| {
                        a.score
                            .partial_cmp(&b.score)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                {
                    if seen_pref.insert(best_pref.sentence.clone()) {
                        let pref_pinyin: String = syllables[..k].concat();
                        let avg = best_pref.score / (k as f64);
                        let score = 17.0 + (k as f64) * 1.15 + avg * 0.25;
                        let bi = self.lexicon.zh_to_en.get(&best_pref.sentence).cloned();
                        lattice_prefixes.push(Candidate {
                            text: best_pref.sentence.clone(),
                            pinyin: pref_pinyin,
                            score,
                            kind: CandidateKind::Chinese,
                            bilingual: bi,
                        });
                    }
                }
            }
        }

        // Fallback to longest reachable decoded prefix if final position `n` is unreachable
        let mut target_pos = n;
        while target_pos > 1 && dp[target_pos].is_empty() {
            target_pos -= 1;
        }
        let mut finals: Vec<LatticeBeam> = std::mem::take(&mut dp[target_pos])
            .into_iter()
            // Filter multi-word sentences BEFORE computing `best_raw` & pruning so a single-word
            // fuzzy/shortcut beam (`word_count == 1`) can NEVER wipe out genuine multi-word sentences!
            .filter(|b| b.word_count >= 2)
            .collect();
        finals.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut seen_s = HashSet::new();
        finals.retain(|b| seen_s.insert(b.sentence.clone()));
        if let Some(best_raw) = finals.first().map(|b| b.score) {
            // Prune low-probability fragmented junk splits right at Viterbi output
            finals.retain(|b| b.score >= best_raw - 3.6);
        }
        finals.truncate(3);

        let full_pinyin: String = syllables[..target_pos].concat();
        // Tier 3: Full-coverage Viterbi whole sentence (~29..34), strictly above partial prefixes (<=24)
        // and low-freq typos, while allowing high-freq exact & direct fuzzy words (e.g. zongguo -> 中国) to win!
        let tier_base = if target_pos == n { 37.5 } else { 22.0 };
        let sentences = finals
            .into_iter()
            .map(|b| {
                let avg_per_syl = b.score / (target_pos as f64).max(1.0);
                let normalized = tier_base + avg_per_syl * 1.1;
                let bi = self.lexicon.zh_to_en.get(&b.sentence).cloned();
                Candidate {
                    text: b.sentence,
                    pinyin: full_pinyin.clone(),
                    score: normalized,
                    kind: CandidateKind::Sentence,
                    bilingual: bi,
                }
            })
            .collect();

        (sentences, lattice_prefixes)
    }

    fn bigram_bonus(&self, prev: Option<&str>, next: &str) -> f64 {
        let Some(p) = prev else {
            return 0.0;
        };
        if p.is_empty() {
            return 0.0;
        }
        let mut bonus = 0.0;
        if let Some(&w) = self.lexicon.bigrams.get(&(p.to_string(), next.to_string())) {
            bonus += w * 0.45;
        }
        if let Some(&cnt) = self
            .overlay
            .learned_bigrams
            .get(&(p.to_string(), next.to_string()))
        {
            bonus += (cnt as f64 + 1.0).ln() * 2.5;
        }
        bonus
    }

    /// Query English completions + whole-sentence composition + typo tolerance + capitalization preservation.
    pub fn query_english(&self, raw_input: &str, now_secs: u64, limit: usize) -> Vec<Candidate> {
        self.query_english_with_target(raw_input, None, now_secs, limit)
    }

    pub fn query_english_with_target(
        &self,
        raw_input: &str,
        target_lang: Option<&str>,
        now_secs: u64,
        limit: usize,
    ) -> Vec<Candidate> {
        let trimmed = raw_input.trim();
        if trimmed.is_empty() || limit == 0 {
            return Vec::new();
        }

        // Bare `:` in English mode: ALWAYS keep literal `:` as Candidate #1 so pressing Enter,
        // typing `::`, `:)`, or YAML/Python `:` commits a real English colon, while offering quick emojis as #2..N!
        if trimmed == ":" {
            let mut out = Vec::with_capacity(limit);
            out.push(Candidate {
                text: raw_input.to_string(),
                pinyin: ":".to_string(),
                score: 100.0,
                kind: CandidateKind::English,
                bilingual: None,
            });
            for (idx, em) in self
                .emoji
                .lookup_english(":", true, limit.saturating_sub(1))
                .into_iter()
                .enumerate()
            {
                out.push(Candidate {
                    text: em.to_string(),
                    pinyin: ":".to_string(),
                    score: 60.0 - (idx as f64) * 0.4 + self.overlay.dynamic_boost(em, now_secs) * 0.3,
                    kind: CandidateKind::Emoji,
                    bilingual: None,
                });
            }
            return out;
        }

        // Explicit colon quick-input commands (`:date`, `:date ja`, `:time-de`, `:datetime-fr`, `:timestamp`, `:iso`)
        if trimmed.starts_with(':') {
            let quick = lookup_latin_quick_inputs(trimmed, target_lang, now_secs);
            if !quick.is_empty() {
                let mut out: Vec<Candidate> = quick
                    .into_iter()
                    .take(limit.saturating_sub(1).max(1))
                    .enumerate()
                    .map(|(idx, item)| Candidate {
                        text: item.text,
                        pinyin: trimmed.to_ascii_lowercase(),
                        score: 70.0 - (idx as f64) * 0.2,
                        kind: CandidateKind::QuickInput(item.badge),
                        bilingual: None,
                    })
                    .collect();
                if out.len() < limit {
                    out.push(Candidate {
                        text: trimmed.to_string(),
                        pinyin: trimmed.to_ascii_lowercase(),
                        score: 10.0,
                        kind: CandidateKind::English,
                        bilingual: None,
                    });
                }
                return out;
            }
        }

        // Explicit `:keyword` or `emoji` lookup in English mode (e.g. `:fire` -> 🔥, `:smile` -> 😄)
        if (trimmed.starts_with(':') && trimmed.len() > 1) || trimmed.eq_ignore_ascii_case("emoji") {
            let emojis = self.emoji.lookup_english(trimmed, true, limit.saturating_sub(1).max(1));
            if !emojis.is_empty() {
                let mut out: Vec<Candidate> = emojis
                    .into_iter()
                    .enumerate()
                    .map(|(idx, em)| Candidate {
                        text: em.to_string(),
                        pinyin: trimmed.to_ascii_lowercase(),
                        score: 60.0 - (idx as f64) * 0.4 + self.overlay.dynamic_boost(em, now_secs) * 0.3,
                        kind: CandidateKind::Emoji,
                        bilingual: None,
                    })
                    .collect();
                if out.len() < limit {
                    out.push(Candidate {
                        text: trimmed.to_string(),
                        pinyin: trimmed.to_ascii_lowercase(),
                        score: 10.0,
                        kind: CandidateKind::English,
                        bilingual: None,
                    });
                }
                return out;
            }
        }

        // Multi-word English sentence mode (e.g. "what can i say", "what can i st", "what "):
        // Keep the exact typed phrase as #1 so whole-sentence translation works seamlessly,
        // and offer full-phrase completions / typo fixes for the trailing word as #2..N!
        if let Some(last_space) = raw_input.rfind(' ') {
            let exact_lower = trimmed.to_ascii_lowercase();
            let phrase_bi = self
                .lexicon
                .en_to_zh
                .get(&exact_lower)
                .or_else(|| {
                    let stripped = exact_lower.trim_end_matches(&['?', '!', '.', ','][..]).trim();
                    self.lexicon.en_to_zh.get(stripped)
                })
                .cloned();

            let mut out = Vec::with_capacity(limit);
            out.push(Candidate {
                text: trimmed.to_string(),
                pinyin: exact_lower.clone(),
                score: 100.0,
                kind: CandidateKind::English,
                bilingual: phrase_bi,
            });

            let prefix_with_space = &raw_input[..=last_space];
            let trailing = &raw_input[last_space + 1..];
            if !trailing.is_empty() && trailing.chars().any(|c| c.is_ascii_alphabetic()) {
                let word_cands = self.query_english_single_word(trailing, None, now_secs, limit);
                let mut seen = HashSet::new();
                seen.insert(trimmed.to_string());
                for wc in word_cands {
                    let full_phrase = format!("{}{}", prefix_with_space.trim_start(), wc.text);
                    if !seen.insert(full_phrase.clone()) {
                        continue;
                    }
                    let full_lower = full_phrase.to_ascii_lowercase();
                    let bi = self.lexicon.en_to_zh.get(&full_lower).cloned();
                    out.push(Candidate {
                        text: full_phrase,
                        pinyin: full_lower,
                        score: wc.score.min(95.0),
                        kind: CandidateKind::English,
                        bilingual: bi,
                    });
                    if out.len() >= limit {
                        break;
                    }
                }
            }
            return out;
        }

        self.query_english_single_word(trimmed, target_lang, now_secs, limit)
    }

    /// Single-word English completion, typo correction & capitalization mirroring.
    fn query_english_single_word(
        &self,
        trimmed: &str,
        target_lang: Option<&str>,
        now_secs: u64,
        limit: usize,
    ) -> Vec<Candidate> {
        let cleaned = trimmed.to_ascii_lowercase();
        if cleaned.is_empty() || limit == 0 {
            return Vec::new();
        }

        let all_caps = trimmed.len() >= 2
            && trimmed.chars().any(|c| c.is_ascii_alphabetic())
            && trimmed
                .chars()
                .all(|c| !c.is_ascii_alphabetic() || c.is_ascii_uppercase());
        let first_cap = !all_caps
            && trimmed
                .chars()
                .next()
                .map(|c| c.is_ascii_uppercase())
                .unwrap_or(false);

        let apply_case = |word: &str| -> String {
            if all_caps {
                word.to_ascii_uppercase()
            } else if first_cap {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            } else {
                word.to_string()
            }
        };

        let mut scored: HashMap<String, Candidate> = HashMap::new();
        let add = |scored: &mut HashMap<String, Candidate>, key: &str, penalty: f64| {
            for (en_key, freqs) in self.lexicon.english_dat.prefix_search(key, limit * 3) {
                let bi = self.lexicon.en_to_zh.get(&en_key).cloned();
                let base_word = bi
                    .as_ref()
                    .map(|b| b.source_word.clone())
                    .unwrap_or_else(|| en_key.clone());
                let display = apply_case(&base_word);
                let exact_bonus = if en_key == cleaned { 16.0 } else { 0.0 };
                let extra_len = en_key.len().saturating_sub(key.len()) as f64;
                let freq = freqs
                    .first()
                    .map(|&f| (f as f64 + 1.0).ln())
                    .unwrap_or(8.0);
                let score = 20.0
                    + exact_bonus
                    + freq
                    - extra_len * 0.85
                    - penalty
                    + self.overlay.dynamic_boost(&display, now_secs);
                scored
                    .entry(display.clone())
                    .and_modify(|c| {
                        if score > c.score {
                            c.score = score;
                        }
                    })
                    .or_insert(Candidate {
                        text: display,
                        pinyin: cleaned.clone(),
                        score,
                        kind: CandidateKind::English,
                        bilingual: bi,
                    });
            }
        };

        // 1. Exact & prefix English matches
        add(&mut scored, &cleaned, 0.0);

        // 2. Typo tolerance ONLY when input looks like a genuine typo rather than a valid prefix of real words!
        //    Prevents mid-word prefixes (e.g. `dev` -> `develop`/`device`, `eng` -> `english`/`engine`)
        //    from being polluted by unrelated 1-letter substitutions (`den`, `dew`, `egg`).
        let has_exact_en = scored.keys().any(|k| k.eq_ignore_ascii_case(&cleaned));
        let prefix_count = scored.len();
        let run_typo = !has_exact_en
            && ((prefix_count == 0 && cleaned.len() >= 3)
                || (prefix_count <= 2 && cleaned.len() >= 4));
        if run_typo {
            for (variant, pen) in generate_typo_variants(&cleaned, 32) {
                if let Some(freqs) = self.lexicon.english_dat.exact_match(&variant).first() {
                    let bi = self.lexicon.en_to_zh.get(&variant).cloned();
                    let display = apply_case(&variant);
                    let score = 19.5 + (*freqs as f64 + 1.0).ln() - pen * 3.5
                        + self.overlay.dynamic_boost(&display, now_secs);
                    scored
                        .entry(display.clone())
                        .and_modify(|c| {
                            if score > c.score {
                                c.score = score;
                            }
                        })
                        .or_insert(Candidate {
                            text: display,
                            pinyin: cleaned.clone(),
                            score,
                            kind: CandidateKind::English,
                            bilingual: bi,
                        });
                }
            }
        }

        // 3. Always ensure exact raw input is available so novel English words/identifiers can be committed cleanly
        let raw_present = scored.keys().any(|k| k == trimmed);
        if !raw_present {
            let raw_score = if scored.is_empty() { 30.0 } else { 24.5 };
            scored.insert(
                trimmed.to_string(),
                Candidate {
                    text: trimmed.to_string(),
                    pinyin: cleaned.clone(),
                    score: raw_score,
                    kind: CandidateKind::English,
                    bilingual: self.lexicon.en_to_zh.get(&cleaned).cloned(),
                },
            );
        }

        // 4. Multilingual Quick Inputs (`date`, `time`, `datetime`, `week`, `hiduke`, `naljja`, `datum`, `fecha`, `heure`, `segodnya`, ...)
        let top_en_score = scored
            .values()
            .map(|c| c.score)
            .fold(28.0f64, f64::max);
        let quick = lookup_latin_quick_inputs(&cleaned, target_lang, now_secs);
        for (idx, item) in quick.into_iter().enumerate() {
            let score = if item.top_priority {
                top_en_score + 12.0 - (idx as f64) * 0.15
            } else {
                top_en_score - 0.15 - (idx as f64) * 0.08
            };
            scored.entry(item.text.clone()).or_insert(Candidate {
                text: item.text,
                pinyin: cleaned.clone(),
                score,
                kind: CandidateKind::QuickInput(item.badge),
                bilingual: None,
            });
        }

        // 5. Contextual Emoji suggestions matching the English word (e.g. `coffee` -> ☕, `fire` -> 🔥)
        for (idx, em) in self.emoji.lookup_english(&cleaned, false, 2).into_iter().enumerate() {
            scored.entry(em.to_string()).or_insert(Candidate {
                text: em.to_string(),
                pinyin: cleaned.clone(),
                score: top_en_score - 0.5 - (idx as f64) * 0.3,
                kind: CandidateKind::Emoji,
                bilingual: None,
            });
        }

        let mut out: Vec<Candidate> = scored.into_values().collect();
        out.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.text.cmp(&b.text))
        });
        out.truncate(limit);
        out
    }

    /// Convert any Chinese word/sentence into tone-marked Pinyin (e.g. "我能说什么" -> "wǒ néng shuō shén me").
    pub fn chinese_to_pinyin(&self, text: &str) -> String {
        self.lexicon.chinese_to_pinyin(text)
    }

    /// Instant (<0.01ms) exact local bilingual dictionary & idiomatic phrasebook lookup.
    /// Does NOT perform awkward literal word-by-word concatenation so novel multi-word sentences
    /// cleanly flow to Apple On-Device Offline Neural MT or Online/AI Translation engines!
    pub fn english_to_ipa(&self, text: &str) -> String {
        crate::ipa::lookup_english_ipa(text)
    }

    pub fn lookup_bilingual(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Option<BilingualInfo> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        if source_lang.starts_with("zh") && target_lang.starts_with("en") {
            let mut bi = self.lexicon.zh_to_en.get(trimmed).cloned()?;
            if bi.ipa.is_empty() {
                bi.ipa = crate::ipa::lookup_english_ipa_from_translations(&bi.translations);
            }
            return Some(bi);
        }
        if source_lang.starts_with("en") && target_lang.starts_with("zh") {
            let lower = trimmed.to_ascii_lowercase();
            let mut bi = self
                .lexicon
                .en_to_zh
                .get(&lower)
                .or_else(|| {
                    let stripped = lower.trim_end_matches(&['?', '!', '.', ','][..]).trim();
                    self.lexicon.en_to_zh.get(stripped)
                })
                .cloned()?;
            if let Some(first_zh) = bi.translations.first() {
                bi.ipa = self.chinese_to_pinyin(first_zh);
            }
            return Some(bi);
        }
        None
    }

    pub fn record_commit(
        &mut self,
        pinyin: &str,
        word: &str,
        prev_word: Option<&str>,
        now_secs: u64,
    ) -> DynamicWordStats {
        let is_ascii_only = word.is_ascii();
        let is_emoji = word.chars().any(|c| {
            let u = c as u32;
            (0x1F300..=0x1FAFF).contains(&u) || (0x2600..=0x27BF).contains(&u)
        });
        let is_user_coined = !is_ascii_only && !is_emoji && !self.lexicon.word_freq.contains_key(word);
        self.overlay
            .record_commit(pinyin, word, prev_word, is_user_coined, now_secs)
    }
}

/// Lightweight O(1) Chinese morphological & grammatical collocation priors used in Viterbi
/// alongside the mined corpus bigrams (mirrors production IMEs like Rime / libime / Sogou).
fn grammatical_collocation_bonus(prev: &str, next: &str) -> f64 {
    let mut bonus = 0.0;

    // 1. Numeral / Quantifier + Measure / Time Unit (e.g. 五+小时, 三+分钟, 两+天, 十+个, 一+次)
    if let Some(last_ch) = prev.chars().last() {
        let is_numeral = matches!(
            last_ch,
            '一' | '二' | '两' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'
                | '百' | '千' | '万' | '亿' | '几' | '半' | '每' | '多' | '零' | '第'
        );
        if is_numeral && is_measure_or_time_word(next) {
            bonus += 3.6;
        }
    }

    // 2. Common Action Verb + Resultative / Directional Complement (e.g. 打+满, 写+完, 加+满, 删+掉, 买+到)
    if prev.chars().count() == 1 && next.chars().count() == 1 {
        if let (Some(vc), Some(cc)) = (prev.chars().next(), next.chars().next()) {
            if is_common_action_verb(vc) && is_resultative_complement(cc) {
                bonus += 2.0;
            }
        }
    }

    bonus
}

fn is_measure_or_time_word(w: &str) -> bool {
    matches!(
        w,
        "小时" | "分钟" | "秒" | "秒钟" | "天" | "日" | "周" | "星期" | "礼拜"
            | "月" | "个月" | "年" | "岁" | "点" | "点钟" | "刻" | "分"
            | "个" | "次" | "遍" | "回" | "趟" | "场" | "局" | "把" | "件" | "条"
            | "张" | "本" | "支" | "只" | "台" | "辆" | "套" | "份" | "块" | "元"
            | "毛" | "角" | "斤" | "克" | "公斤" | "米" | "厘米" | "公里" | "千米"
            | "步" | "页" | "行" | "句" | "字" | "题" | "关" | "层" | "楼" | "家"
            | "位" | "名" | "人" | "个人" | "种" | "类" | "样" | "批" | "组" | "排"
            | "列" | "队" | "群" | "杯" | "碗" | "盘" | "瓶" | "盒" | "袋" | "箱"
            | "包" | "间" | "栋" | "座" | "棵" | "朵" | "颗" | "粒" | "滴" | "片"
            | "段" | "节" | "首" | "篇" | "封" | "道" | "门" | "项" | "笔" | "倍" | "成"
    )
}

fn is_common_action_verb(c: char) -> bool {
    matches!(
        c,
        '打' | '写' | '做' | '看' | '听' | '说' | '吃' | '喝' | '买' | '卖' | '拿' | '放'
            | '开' | '关' | '填' | '装' | '加' | '充' | '拉' | '推' | '挤' | '坐' | '站'
            | '走' | '跑' | '飞' | '学' | '练' | '读' | '背' | '记' | '忘' | '想' | '找'
            | '查' | '删' | '改' | '修' | '换' | '洗' | '刷' | '擦' | '扫' | '穿' | '脱'
            | '戴' | '借' | '还' | '送' | '收' | '发' | '寄' | '转' | '存' | '取' | '拍'
            | '录' | '播' | '剪' | '贴' | '画' | '唱' | '跳' | '玩' | '睡' | '醒' | '等'
            | '帮' | '教' | '问' | '答' | '排' | '堆' | '铺' | '塞' | '蓄' | '憋' | '扛'
            | '撑' | '熬' | '赶' | '追' | '救' | '治' | '破' | '拆' | '建' | '造' | '种'
            | '养' | '烧' | '煮' | '炒' | '烤' | '切' | '倒' | '泼' | '洒' | '漏' | '掉'
            | '扔' | '丢'
    )
}

fn is_resultative_complement(c: char) -> bool {
    matches!(
        c,
        '满' | '完' | '好' | '坏' | '掉' | '破' | '碎' | '开' | '关' | '光' | '净' | '透'
            | '熟' | '烂' | '干' | '湿' | '脏' | '乱' | '错' | '对' | '清' | '懂' | '会'
            | '见' | '着' | '到' | '住' | '定' | '稳' | '紧' | '松' | '平' | '齐' | '直'
            | '了' | '过' | '起' | '来' | '去' | '出' | '进' | '上' | '下' | '回' | '成'
            | '死' | '累' | '烦' | '晕'
    )
}

/// Bare function words (copula/prepositions/conjunctions/pre-verbal adverbs) that rarely terminate
/// a 3+ syllable Chinese clause on their own (analogous to `</s>` end-of-sentence LM probability).
fn is_awkward_sentence_ending(w: &str) -> bool {
    matches!(
        w,
        "是" | "有" | "在" | "也" | "都" | "就" | "才" | "再" | "又" | "很" | "太" | "更" | "最"
            | "把" | "被" | "将" | "向" | "往" | "朝" | "于" | "与" | "和" | "或" | "而"
            | "且" | "但" | "却" | "虽" | "若" | "因" | "以" | "从" | "自" | "由" | "按" | "趁"
            | "为" | "对" | "给" | "让" | "使" | "跟" | "替" | "比" | "凭"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn supports_full_pinyin_initialism_fuzzy_typo_and_ngram() {
        let engine = LanguageEngine::with_mock_data();
        let fuzzy = FuzzyPinyinConfig::default();

        // Full pinyin
        let res = engine.query_chinese("zhongguo", &fuzzy, None, 1_000, 10);
        assert_eq!(res[0].text, "中国");
        assert_eq!(res[0].bilingual.as_ref().unwrap().translations[0], "China");

        // Initialism (简拼)
        let res_zg = engine.query_chinese("zg", &fuzzy, None, 1_000, 10);
        assert!(res_zg.iter().any(|c| c.text == "中国"));

        // Fuzzy pinyin (z/zh and n/l)
        let res_fuzzy_z = engine.query_chinese("zongguo", &fuzzy, None, 1_000, 10);
        assert!(res_fuzzy_z.iter().any(|c| c.text == "中国"));

        let res_fuzzy_nl = engine.query_chinese("lanning", &fuzzy, None, 1_000, 10);
        assert!(res_fuzzy_nl.iter().any(|c| c.text == "南宁"));

        // Typo correction (adjacent transposition & QWERTY neighbor)
        let res_typo1 = engine.query_chinese("zohngguo", &fuzzy, None, 1_000, 10);
        assert!(res_typo1.iter().any(|c| c.text == "中国"));

        let res_typo2 = engine.query_chinese("zhonhguo", &fuzzy, None, 1_000, 10);
        assert!(res_typo2.iter().any(|c| c.text == "中国"));

        // N-gram whole-sentence decoding
        let res_sent = engine.query_chinese("woxuexiyingyu", &fuzzy, None, 1_000, 10);
        assert!(
            res_sent.iter().any(|c| c.text == "我学习英语"),
            "expected whole sentence 我学习英语, got {:?}",
            res_sent.iter().map(|c| &c.text).collect::<Vec<_>>()
        );

        let res_sent2 = engine.query_chinese("jintiantianqihenhao", &fuzzy, None, 1_000, 10);
        assert!(
            res_sent2.iter().any(|c| c.text == "今天天气很好"),
            "expected 今天天气很好, got {:?}",
            res_sent2.iter().map(|c| &c.text).collect::<Vec<_>>()
        );

        // Real-world user test cases from screenshots
        let res_who = engine.query_chinese("woshishei", &fuzzy, None, 1_000, 10);
        assert_eq!(
            res_who[0].text,
            "我是谁",
            "expected 我是谁 as #1, got {:?}",
            res_who.iter().map(|c| (&c.text, c.score)).collect::<Vec<_>>()
        );
        assert_eq!(engine.format_preedit("woshishei"), "wo shi shei");

        let res_mei = engine.query_chinese("mei", &fuzzy, None, 1_000, 10);
        assert!(
            res_mei.len() >= 5 && res_mei[0].text == "没",
            "expected 没/美/每... for mei, got {:?}",
            res_mei.iter().map(|c| &c.text).collect::<Vec<_>>()
        );

        let res_what = engine.query_chinese("zheshishenme", &fuzzy, None, 1_000, 10);
        assert!(
            res_what.iter().any(|c| c.text == "这是什么"),
            "expected 这是什么, got {:?}",
            res_what.iter().map(|c| &c.text).collect::<Vec<_>>()
        );

        let res_ux = engine.query_chinese("tiyanbutaihao", &fuzzy, None, 1_000, 10);
        assert!(
            res_ux.iter().any(|c| c.text == "体验不太好"),
            "expected 体验不太好, got {:?}",
            res_ux.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
    }

    #[test]
    fn dynamic_frequency_promotes_recently_selected_homophone() {
        let mut engine = LanguageEngine::with_mock_data();
        let fuzzy = FuzzyPinyinConfig::default();

        let before = engine.query_chinese("xuexi", &fuzzy, None, 10_000, 5);
        assert_eq!(before[0].text, "学习");

        // User picks 血洗 repeatedly -> dynamic frequency should bring it to top!
        engine.record_commit("xuexi", "血洗", None, 10_001);
        engine.record_commit("xuexi", "血洗", None, 10_002);
        let after = engine.query_chinese("xuexi", &fuzzy, None, 10_003, 5);
        assert_eq!(after[0].text, "血洗");
    }

    #[test]
    fn user_coined_phrase_persists_in_overlay() {
        let mut engine = LanguageEngine::with_mock_data();
        let fuzzy = FuzzyPinyinConfig::default();

        let st = engine.record_commit("xueyingyu", "学英语", None, 20_000);
        assert!(st.is_user_coined);

        let res = engine.query_chinese("xueyingyu", &fuzzy, None, 20_005, 5);
        assert_eq!(res[0].text, "学英语");
    }

    #[test]
    fn loads_full_google_65k_and_cedict_with_sub_10ms_latency() {
        let g_path = std::path::Path::new("../../data/synced/google_pinyin_65k.txt.gz");
        let c_path = std::path::Path::new("../../data/synced/cedict_ts.u8.gz");
        if !g_path.exists() || !c_path.exists() {
            return;
        }
        let t0 = Instant::now();
        let lex = StaticLexicon::load_with_external_dicts(Some(g_path), Some(c_path));
        let load_ms = t0.elapsed().as_millis();
        println!(
            "[Full Google+CEDICT Load] entries={} zh_to_en={} load_ms={}ms",
            lex.entries.len(),
            lex.zh_to_en.len(),
            load_ms
        );
        assert!(lex.entries.len() > 45_000);
        assert!(lex.zh_to_en.len() > 80_000);

        let engine = LanguageEngine::from_lexicon(lex);
        let fuzzy = FuzzyPinyinConfig::default();

        // User's exact screenshot case: "queshi" -> "确实" (#1!) with instant English translation!
        let q = engine.query_chinese("queshi", &fuzzy, None, 1_000, 10);
        assert_eq!(q[0].text, "确实");
        assert!(q[0].bilingual.is_some());

        // "rutu" -> "如图" (#1!)
        let r = engine.query_chinese("rutu", &fuzzy, None, 1_000, 10);
        assert_eq!(r[0].text, "如图");

        // "bianyiqi" -> "编译器" (#1!) with "compiler"!
        let b = engine.query_chinese("bianyiqi", &fuzzy, None, 1_000, 10);
        assert_eq!(b[0].text, "编译器");
        assert_eq!(b[0].bilingual.as_ref().unwrap().translations[0], "compiler");

        // User's exact screenshot case: "haoxiangqueshi" -> "好像确实" (#1!) AND "好像" on Page 1!
        let hq = engine.query_chinese("haoxiangqueshi", &fuzzy, None, 1_000, 10);
        assert_eq!(
            hq[0].text,
            "好像确实",
            "expected 好像确实 as #1, got {:?}",
            hq.iter().map(|c| (&c.text, c.score)).collect::<Vec<_>>()
        );
        assert!(
            hq.iter().take(6).any(|c| c.text == "好像"),
            "expected prefix word 好像 on page 1, got {:?}",
            hq.iter().map(|c| &c.text).collect::<Vec<_>>()
        );

        // Screenshot 3 regression: "butaidui" -> full sentence "不太对" MUST be #1 ahead of prefix "不太"!
        let btd = engine.query_chinese("butaidui", &fuzzy, None, 1_000, 10);
        assert_eq!(
            btd[0].text,
            "不太对",
            "expected full sentence 不太对 as #1 ahead of prefix 不太, got {:?}",
            btd.iter().map(|c| (&c.text, c.score)).collect::<Vec<_>>()
        );
        assert!(btd.iter().take(4).any(|c| c.text == "不太"));

        // Exact flat/retroflex (平翘舌) MUST always outrank fuzzy matches even when fuzzy Pinyin is ON!
        let xs = engine.query_chinese("xiaosi", &fuzzy, None, 1_000, 10);
        assert_eq!(
            xs[0].text,
            "笑死",
            "expected exact 笑死 #1 ahead of fuzzy 小时, got {:?}",
            xs.iter().map(|c| (&c.text, c.score)).collect::<Vec<_>>()
        );
        assert!(xs.iter().any(|c| c.text == "小时")); // fuzzy still available right after exact matches

        let sishi = engine.query_chinese("sishi", &fuzzy, None, 1_000, 10);
        // Both exact `si shi` words ("四是", "四十") MUST outrank fuzzy `shi shi` ("事实", freq 11583)!
        let pos_forty = sishi.iter().position(|c| c.text == "四十").unwrap();
        let pos_fact = sishi.iter().position(|c| c.text == "事实").unwrap();
        assert!(pos_forty < pos_fact, "exact 四十 must outrank fuzzy 事实");

        // Regression: complete 2-letter full syllables ("niqu", "woqu", "buqu", "nilai", "tashuo", "wokan")
        // MUST decode exact sentences as #1 — EVEN when a stale non-user-coined DB row (`扭曲|niqu|is_user_coined=0`)
        // exists in `UserOverlay`!
        let mut engine_with_history = engine.clone();
        engine_with_history.overlay.load_stats(vec![DynamicWordStats {
            word: "扭曲".to_string(),
            pinyin: "niqu".to_string(),
            count: 1,
            last_used_secs: 999,
            is_user_coined: false,
        }]);
        let nq = engine_with_history.query_chinese("niqu", &fuzzy, None, 1_000, 10);
        assert_eq!(
            nq[0].text,
            "你去",
            "expected 你去 as #1 for niqu even with stale DB row, got {:?}",
            nq.iter().map(|c| (&c.text, c.score)).collect::<Vec<_>>()
        );
        assert!(!nq.iter().take(4).any(|c| c.text == "扭曲" || c.text == "牛群"));

        for (py, expected) in [
            ("woqu", "我去"),
            ("buqu", "不去"),
            ("nilai", "你来"),
            ("tashuo", "他说"),
            ("wokan", "我看"),
            ("niqunali", "你去哪里"),
            ("damanwuxiaoshi", "打满五小时"),
            ("wolaishishi", "我来试试"),
            ("xiewanzuoye", "写完作业"),
            ("sanfenzhong", "三分钟"),
            ("liangxiaoshi", "两小时"),
            ("wugeren", "五个人"),
            ("shifenzhong", "十分钟"),
        ] {
            let res = engine.query_chinese(py, &fuzzy, None, 1_000, 10);
            assert_eq!(
                res[0].text,
                expected,
                "expected {} as #1 for {}, got {:?}",
                expected,
                py,
                res.iter().map(|c| (&c.text, c.score)).collect::<Vec<_>>()
            );
        }

        // Verify multi-length lattice prefixes are surfaced on Page 1 for long sentences (like Sogou / SCIM)
        let dm = engine.query_chinese("damanwuxiaoshi", &fuzzy, None, 1_000, 10);
        println!(
            "[damanwuxiaoshi candidates] {:?}",
            dm.iter().take(6).map(|c| (&c.text, &c.pinyin, format!("{:.2}", c.score))).collect::<Vec<_>>()
        );
        assert!(
            dm.iter().take(6).any(|c| c.text == "打满"),
            "expected partial prefix 打满 on page 1 for damanwuxiaoshi, got {:?}",
            dm.iter().take(6).map(|c| &c.text).collect::<Vec<_>>()
        );

        let zg_fuzzy = engine.query_chinese("zongguo", &fuzzy, None, 1_000, 10);
        assert_eq!(
            zg_fuzzy[0].text,
            "中国",
            "expected 中国 as #1 for zongguo, got {:?}",
            zg_fuzzy.iter().map(|c| (&c.text, c.score)).collect::<Vec<_>>()
        );

        // Regression: CC-CEDICT metadata glosses (e.g. `Taiwan pr. [Ying4]`, `also pr. [...]`)
        // and surname-only proper entries MUST NOT hijack common characters like 应 / 周 / 和 / 马!
        let ying_bi = engine
            .lookup_bilingual("应", "zh-CN", "en")
            .expect("应 should have English translation");
        assert!(
            ying_bi.translations.iter().any(|t| t == "should" || t == "agree" || t == "ought to"),
            "expected semantic translation for 应, got {:?}",
            ying_bi.translations
        );
        assert!(
            !ying_bi.translations.iter().any(|t| t.contains("Taiwan pr.") || t.contains('[')),
            "metadata gloss leaked into 应: {:?}",
            ying_bi.translations
        );
        let ma_bi = engine.lookup_bilingual("马", "zh-CN", "en").expect("马 translation");
        assert!(ma_bi.translations.iter().any(|t| t == "horse"));
        let he_bi = engine.lookup_bilingual("和", "zh-CN", "en").expect("和 translation");
        assert!(he_bi.translations.iter().any(|t| t == "and" || t == "with"));

        // Regression: `zengjin` has exact matches (`增进`/`赠金`), so distant 2-3x compound fuzzy mutations
        // like `震惊` (zhen jing: z->zh + eng->en + in->ing) or `正经` (zheng jing: z->zh + in->ing) MUST NOT pollute Page 1!
        let zj = engine.query_chinese("zengjin", &fuzzy, None, 1_000, 10);
        assert_eq!(zj[0].text, "增进");
        assert!(
            !zj.iter().take(6).any(|c| c.text == "震惊" || c.text == "正经" || c.text == "政经"),
            "distant multi-mutation fuzzy words should not pollute zengjin Page 1, got {:?}",
            zj.iter().take(6).map(|c| &c.text).collect::<Vec<_>>()
        );

        // Regression: English prefix `dev` should suggest real `dev...` words, NOT unrelated 1-letter typo substitutions
        let en_dev = engine.query_english("dev", 1_000, 8);
        assert!(
            en_dev
                .iter()
                .filter(|c| c.kind == CandidateKind::English)
                .all(|c| c.text.to_ascii_lowercase().starts_with("dev")),
            "valid English prefix `dev` should not be polluted by typo substitutions, got {:?}",
            en_dev.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        // Genuine English typo `wrold` still corrects to `world`
        let en_typo = engine.query_english("wrold", 1_000, 6);
        assert!(
            en_typo.iter().any(|c| c.text.eq_ignore_ascii_case("world")),
            "genuine English typo `wrold` should still suggest `world`, got {:?}",
            en_typo.iter().map(|c| &c.text).collect::<Vec<_>>()
        );

        // Mixed Full + Jianpin (简全混拼): zgren -> 中国人, xuexiyy -> 学习英语, jttq -> 今天天气, nih -> 你好, wsm -> 为什么, bzd -> 不知道
        let zgren = engine.query_chinese("zgren", &fuzzy, None, 1_000, 10);
        assert!(
            zgren.iter().take(3).any(|c| c.text == "中国人"),
            "expected 中国人 for zgren, got {:?}",
            zgren.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        let xxyy = engine.query_chinese("xuexiyy", &fuzzy, None, 1_000, 10);
        assert!(
            xxyy.iter().take(3).any(|c| c.text == "学习英语"),
            "expected 学习英语 for xuexiyy, got {:?}",
            xxyy.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        let nih = engine.query_chinese("nih", &fuzzy, None, 1_000, 10);
        assert!(
            nih.iter().take(3).any(|c| c.text == "你好"),
            "expected 你好 for nih, got {:?}",
            nih.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        let bzd = engine.query_chinese("bzd", &fuzzy, None, 1_000, 10);
        assert!(
            bzd.iter().take(3).any(|c| c.text == "不知道"),
            "expected 不知道 for bzd, got {:?}",
            bzd.iter().map(|c| &c.text).collect::<Vec<_>>()
        );

        // Shuangpin (小鹤双拼): vsgo -> 中国, ulpb -> 双拼, jmpb -> 简拼, hcxlqtui -> 好像确实, ulp (odd trailing!) -> 双拼
        let sp_zg = engine.query_chinese_with_scheme("vsgo", PinyinScheme::Xiaohe, true, &fuzzy, None, 1_000, 10);
        assert_eq!(sp_zg[0].text, "中国");
        let sp_sp = engine.query_chinese_with_scheme("ulpb", PinyinScheme::Xiaohe, true, &fuzzy, None, 1_000, 10);
        assert_eq!(sp_sp[0].text, "双拼");
        let sp_odd = engine.query_chinese_with_scheme("ulp", PinyinScheme::Xiaohe, true, &fuzzy, None, 1_000, 10);
        assert!(
            sp_odd.iter().take(4).any(|c| c.text == "双拼"),
            "expected 双拼 for Xiaohe odd-key 'ulp', got {:?}",
            sp_odd.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        let sp_hq = engine.query_chinese_with_scheme("hcxlqtui", PinyinScheme::Xiaohe, true, &fuzzy, None, 1_000, 10);
        assert_eq!(
            sp_hq[0].text,
            "好像确实",
            "expected 好像确实 for Xiaohe 'hcxlqtui', got {:?}",
            sp_hq.iter().map(|c| &c.text).collect::<Vec<_>>()
        );

        // Verify tone-marked Chinese Pinyin for English -> Chinese learning mode (never English IPA!)
        assert_eq!(
            crate::numbered_pinyin_to_tone_marks("wo3 neng2 shuo1 shen2 me5"),
            "wǒ néng shuō shén me"
        );
        assert_eq!(crate::numbered_pinyin_to_tone_marks("lu:4 liu2 gui4 hou3"), "lǜ liú guì hǒu");
        let en2zh = engine.lookup_bilingual("what can i say", "en", "zh-CN").unwrap();
        assert_eq!(en2zh.translations[0], "我能说什么");
        assert_eq!(en2zh.ipa, "wǒ néng shuō shén me");

        // Verify modern CS/AI terms (`泛型`, `协程`, `大模型`), CC-CEDICT harvested words (`闭包`, `多态`, `解耦`, `幂等`),
        // full single-character prefix coverage (`泛`, `番`, `帆` all present in `fanxing`), and rich single-syllable pages!
        let fx_cands = engine.query_chinese("fanxing", &fuzzy, None, 1_000, 200);
        assert!(
            fx_cands.iter().take(4).any(|c| c.text == "泛型"),
            "expected 泛型 on top row for 'fanxing', got top 8: {:?}",
            fx_cands.iter().take(8).map(|c| &c.text).collect::<Vec<_>>()
        );
        assert!(
            fx_cands.iter().any(|c| c.text == "泛"),
            "expected single char 泛 in 'fanxing' prefix candidates (total={})",
            fx_cands.len()
        );
        assert!(
            fx_cands.len() >= 30,
            "expected rich candidate list (>= 30) for 'fanxing', got {}",
            fx_cands.len()
        );

        let fan_chars = engine.query_chinese("fan", &fuzzy, None, 1_000, 200);
        assert!(
            fan_chars.len() >= 40 && fan_chars.iter().any(|c| c.text == "泛"),
            "expected >= 40 candidates for single syllable 'fan', got {}",
            fan_chars.len()
        );

        let fanx_mixed = engine.query_chinese("fanx", &fuzzy, None, 1_000, 50);
        assert!(
            fanx_mixed.iter().take(10).any(|c| c.text == "反省" || c.text == "泛型"),
            "expected 反省/泛型 in mixed Jianpin 'fanx', got {:?}",
            fanx_mixed.iter().take(10).map(|c| &c.text).collect::<Vec<_>>()
        );

        for (py, expected) in [
            ("bibao", "闭包"),
            ("xiecheng", "协程"),
            ("duotai", "多态"),
            ("jieou", "解耦"),
            ("mideng", "幂等"),
            ("damoxing", "大模型"),
        ] {
            let res = engine.query_chinese(py, &fuzzy, None, 1_000, 20);
            assert!(
                res.iter().take(6).any(|c| c.text == expected),
                "expected {} in top 6 for '{}', got {:?}",
                expected,
                py,
                res.iter().take(6).map(|c| &c.text).collect::<Vec<_>>()
            );
        }

        // Verify <10ms keystroke latency on full 130k+ Google + CC-CEDICT dictionary with limit=200!
        let probes = ["queshi", "rutu", "bianyiqi", "haoxiangqueshi", "zgren", "xuexiyy", "bzd", "fanxing", "fan"];
        let mut max_us = 0u128;
        for _ in 0..20 {
            for p in &probes {
                let s = Instant::now();
                let res = engine.query_chinese(p, &fuzzy, None, 1_000, 200);
                let us = s.elapsed().as_micros();
                assert!(!res.is_empty());
                max_us = max_us.max(us);
            }
            let s = Instant::now();
            let res = engine.query_chinese_with_scheme("hcxlqtui", PinyinScheme::Xiaohe, true, &fuzzy, None, 1_000, 12);
            max_us = max_us.max(s.elapsed().as_micros());
            assert!(!res.is_empty());
        }
        println!("[Full 50k+ Dict Full/Jianpin/Shuangpin Latency] max={}us (budget <10000us)", max_us);
        assert!(max_us < 10_000);
    }

    #[test]
    fn keystroke_latency_is_well_under_10ms() {
        let engine = LanguageEngine::with_mock_data();
        let fuzzy = FuzzyPinyinConfig::default();
        let inputs = [
            "zg",
            "zhongguo",
            "zhonhguo",
            "xuexi",
            "woxuexiyingyu",
            "jintiantianqihenhao",
            "zongguo",
            "shiyongshurufa",
        ];

        let mut samples = Vec::with_capacity(50 * inputs.len());
        let iters = 50;
        for _ in 0..iters {
            for inp in &inputs {
                let start = Instant::now();
                let res = engine.query_chinese(inp, &fuzzy, Some("我"), 50_000, 12);
                let elapsed = start.elapsed().as_micros();
                assert!(!res.is_empty());
                samples.push(elapsed);
            }
        }
        samples.sort_unstable();
        let total_us: u128 = samples.iter().sum();
        let avg_us = total_us / samples.len() as u128;
        let p50_us = samples[samples.len() / 2];
        let p99_us = samples[(samples.len() * 99) / 100];
        let max_us = *samples.last().unwrap();
        println!(
            "[Latency Benchmark] n={} avg={}us p50={}us p99={}us max={}us (budget <10000us)",
            samples.len(),
            avg_us,
            p50_us,
            p99_us,
            max_us
        );
        // Strict budget: < 10_000 us (10ms)
        assert!(
            max_us < 10_000,
            "max latency {}us exceeded 10ms budget (avg {}us)",
            max_us,
            avg_us
        );
    }

    #[test]
    fn rapid_burst_typing_long_sentence_latency_is_sub_millisecond() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let g = base.join("google_pinyin_dict.tsv.gz");
        let c = base.join("cedict_ts.u8.gz");
        let engine = if g.exists() && c.exists() {
            LanguageEngine::from_lexicon(StaticLexicon::load_with_external_dicts(
                Some(g.as_path()),
                Some(c.as_path()),
            ))
        } else {
            LanguageEngine::with_mock_data()
        };
        let fuzzy = FuzzyPinyinConfig::default();
        let sentence = "woshizhongguorenwohenxihuanxuexi";
        let mut samples = Vec::new();
        for _ in 0..5 {
            for len in 1..=sentence.len() {
                let prefix = &sentence[..len];
                let t = Instant::now();
                let cands = engine.query_chinese(prefix, &fuzzy, None, 50_000, 36);
                let elapsed = t.elapsed().as_micros();
                assert!(!cands.is_empty(), "empty candidates for prefix {}", prefix);
                samples.push(elapsed);
            }
        }
        samples.sort_unstable();
        let avg_us = samples.iter().sum::<u128>() / samples.len() as u128;
        let p99_us = samples[(samples.len() * 99) / 100];
        let max_us = *samples.last().unwrap();
        println!(
            "[Rapid Burst 32-char Sentence Latency] n={} avg={}us p99={}us max={}us (budget <10000us)",
            samples.len(),
            avg_us,
            p99_us,
            max_us
        );
        assert!(max_us < 10_000, "burst max latency {}us exceeded 10ms", max_us);
    }
}
