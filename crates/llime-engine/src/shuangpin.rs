use crate::pinyin::{compiled_fuzzy_map, is_valid_syllable, CompiledFuzzyMap, FuzzyPinyinConfig};
use serde::{Deserialize, Serialize};

/// Supported Simplified Chinese Pinyin input schemes.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum PinyinScheme {
    FullPinyin,
    Xiaohe,
    Microsoft,
    Ziranma,
    Sogou,
    ZhinengAbc,
}

impl Default for PinyinScheme {
    fn default() -> Self {
        Self::FullPinyin
    }
}

impl PinyinScheme {
    pub fn is_shuangpin(self) -> bool {
        !matches!(self, Self::FullPinyin)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::FullPinyin => "全拼",
            Self::Xiaohe => "小鹤双拼",
            Self::Microsoft => "微软双拼",
            Self::Ziranma => "自然码双拼",
            Self::Sogou => "搜狗双拼",
            Self::ZhinengAbc => "智能ABC双拼",
        }
    }
}

/// Decoded Shuangpin syllable step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShuangpinStep {
    /// Original 1 or 2 ASCII chars typed by the user.
    pub raw: String,
    /// Candidate full Pinyin syllables (or single initial if trailing 1-char incomplete).
    pub syllables: Vec<String>,
    /// True if this step is a single trailing key (incomplete syllable / initial).
    pub is_incomplete: bool,
}

/// Decode a Shuangpin input string (handling optional `'` delimiters and odd trailing letters)
/// into possible full-Pinyin syllable paths.
pub fn decode_shuangpin_paths(
    raw_input: &str,
    scheme: PinyinScheme,
    max_paths: usize,
) -> (Vec<ShuangpinStep>, Vec<Vec<String>>) {
    decode_shuangpin_paths_impl(raw_input, scheme, None, max_paths)
}

/// Decode a Shuangpin input string with virtual fuzzy syllable fallback when a 2-key pair has no
/// standard Mandarin syllable (e.g. Xiaohe `fs -> fong -> 风`, `lf -> len -> 人`, `ki -> ki -> 起`,
/// `sk -> suai -> 帅`), without polluting already-valid Shuangpin pairs!
pub fn decode_shuangpin_paths_with_fuzzy(
    raw_input: &str,
    scheme: PinyinScheme,
    fuzzy: &FuzzyPinyinConfig,
    max_paths: usize,
) -> (Vec<ShuangpinStep>, Vec<Vec<String>>) {
    if !fuzzy.enabled {
        return decode_shuangpin_paths(raw_input, scheme, max_paths);
    }
    let compiled = compiled_fuzzy_map(fuzzy);
    if compiled.virtual_syllables.is_empty() {
        return decode_shuangpin_paths(raw_input, scheme, max_paths);
    }
    decode_shuangpin_paths_impl(raw_input, scheme, Some(&compiled), max_paths)
}

fn decode_shuangpin_paths_impl(
    raw_input: &str,
    scheme: PinyinScheme,
    compiled_opt: Option<&CompiledFuzzyMap>,
    max_paths: usize,
) -> (Vec<ShuangpinStep>, Vec<Vec<String>>) {
    let cleaned = raw_input.trim().to_ascii_lowercase();
    if cleaned.is_empty() || !scheme.is_shuangpin() {
        return (Vec::new(), Vec::new());
    }

    let mut steps: Vec<ShuangpinStep> = Vec::new();
    for chunk in cleaned.split('\'').filter(|s| !s.is_empty()) {
        let bytes = chunk.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if i + 1 < bytes.len() {
                let c1 = bytes[i] as char;
                let c2 = bytes[i + 1] as char;
                let syls = decode_pair_with_compiled(c1, c2, scheme, compiled_opt);
                let raw_pair = format!("{}{}", c1, c2);
                if !syls.is_empty() {
                    steps.push(ShuangpinStep {
                        raw: raw_pair,
                        syllables: syls,
                        is_incomplete: false,
                    });
                    i += 2;
                } else {
                    // Fallback: treat c1 as initial/single char if pair is invalid
                    let init = map_initial(c1, scheme);
                    steps.push(ShuangpinStep {
                        raw: c1.to_string(),
                        syllables: vec![init.to_string()],
                        is_incomplete: true,
                    });
                    i += 1;
                }
            } else {
                // Odd trailing key while mid-typing: treat as initialism prefix (e.g. `ul p` -> `shuang p*`)
                let c1 = bytes[i] as char;
                let init = map_initial(c1, scheme);
                steps.push(ShuangpinStep {
                    raw: c1.to_string(),
                    syllables: vec![init.to_string()],
                    is_incomplete: true,
                });
                i += 1;
            }
        }
    }

    // Expand Cartesian product of step syllable candidates (usually 1 per step, capped at `max_paths`)
    let mut paths: Vec<Vec<String>> = vec![Vec::new()];
    for step in &steps {
        let mut next_paths = Vec::new();
        for p in &paths {
            for syl in &step.syllables {
                let mut np = p.clone();
                np.push(syl.clone());
                next_paths.push(np);
                if next_paths.len() >= max_paths {
                    break;
                }
            }
            if next_paths.len() >= max_paths {
                break;
            }
        }
        paths = next_paths;
    }

    (steps, paths)
}

/// Format Shuangpin preedit into readable 2-letter groups (e.g. "hcxlqtui" -> "hc xl qt ui")
/// and map a raw cursor position into the formatted string.
pub fn format_shuangpin_preedit_with_cursor(
    raw_input: &str,
    raw_cursor: usize,
) -> (String, usize) {
    let cleaned = raw_input.trim().to_ascii_lowercase();
    let clamped = raw_cursor.min(cleaned.len());
    if cleaned.is_empty() {
        return (String::new(), 0);
    }
    if cleaned.contains('\'') {
        return (cleaned, clamped);
    }

    let mut out = String::with_capacity(cleaned.len() + cleaned.len() / 2);
    let mut mapped_cursor = 0usize;
    let mut cursor_set = false;
    for (i, ch) in cleaned.chars().enumerate() {
        if i > 0 && i % 2 == 0 {
            if !cursor_set && clamped == i {
                mapped_cursor = out.len();
                cursor_set = true;
            }
            out.push(' ');
        }
        if !cursor_set && clamped == i {
            mapped_cursor = out.len();
            cursor_set = true;
        }
        out.push(ch);
    }
    if !cursor_set {
        mapped_cursor = out.len();
    }
    (out, mapped_cursor)
}

fn map_initial(c: char, scheme: PinyinScheme) -> &'static str {
    match scheme {
        PinyinScheme::Xiaohe | PinyinScheme::Microsoft | PinyinScheme::Ziranma | PinyinScheme::Sogou => {
            match c {
                'u' => "sh",
                'i' => "ch",
                'v' => "zh",
                _ => single_char_str(c),
            }
        }
        PinyinScheme::ZhinengAbc => match c {
            'a' => "zh",
            'e' => "ch",
            'v' => "sh",
            _ => single_char_str(c),
        },
        PinyinScheme::FullPinyin => single_char_str(c),
    }
}

fn single_char_str(c: char) -> &'static str {
    match c {
        'a' => "a", 'b' => "b", 'c' => "c", 'd' => "d", 'e' => "e", 'f' => "f",
        'g' => "g", 'h' => "h", 'i' => "i", 'j' => "j", 'k' => "k", 'l' => "l",
        'm' => "m", 'n' => "n", 'o' => "o", 'p' => "p", 'q' => "q", 'r' => "r",
        's' => "s", 't' => "t", 'u' => "u", 'v' => "v", 'w' => "w", 'x' => "x",
        'y' => "y", 'z' => "z",
        _ => "",
    }
}

/// Decode a single 2-key Shuangpin pair into valid full Pinyin syllable(s).
pub fn decode_pair(c1: char, c2: char, scheme: PinyinScheme) -> Vec<String> {
    decode_pair_with_compiled(c1, c2, scheme, None)
}

fn decode_pair_with_compiled(
    c1: char,
    c2: char,
    scheme: PinyinScheme,
    compiled_opt: Option<&CompiledFuzzyMap>,
) -> Vec<String> {
    let mut results = Vec::new();

    // 1. Check Zero-Initial rules first
    if let Some(zero_syl) = decode_zero_initial(c1, c2, scheme) {
        if is_valid_syllable(zero_syl) {
            results.push(zero_syl.to_string());
        }
    }

    // 2. Standard Initial + Final combinations
    let initial = map_initial(c1, scheme);
    let finals = map_finals(c2, scheme);
    for fin in finals {
        let candidate = combine_initial_final(initial, fin);
        if is_valid_syllable(&candidate) && !results.iter().any(|r| r == &candidate) {
            results.push(candidate);
        }
    }

    // 3. Virtual fuzzy syllable fallback ONLY when no standard Mandarin syllable matched
    if results.is_empty() {
        if let Some(compiled) = compiled_opt {
            if let Some(zero_syl) = decode_zero_initial(c1, c2, scheme) {
                if compiled.is_virtual_syllable(zero_syl) {
                    results.push(zero_syl.to_string());
                }
            }
            for fin in finals {
                let candidate = combine_initial_final(initial, fin);
                if compiled.is_virtual_syllable(&candidate)
                    && !results.iter().any(|r| r == &candidate)
                {
                    results.push(candidate);
                }
            }
        }
    }

    results
}

/// Normalize `j/q/x/y + v/ve` -> `ju/qu/xu/yu/jue/que/xue/yue` and `l/n + ve` -> `lue/nue/lve/nve`.
fn combine_initial_final(initial: &str, fin: &str) -> String {
    if matches!(initial, "j" | "q" | "x" | "y") {
        if fin == "v" {
            return format!("{}u", initial);
        }
        if fin == "ve" {
            return format!("{}ue", initial);
        }
    }
    if matches!(initial, "l" | "n") && matches!(fin, "ue" | "ve") {
        // Both `lue`/`lve` exist in valid_syllables; standardize to `lue`/`nue` (lexicon indexes both aliases)
        return format!("{}ue", initial);
    }
    format!("{}{}", initial, fin)
}

fn decode_zero_initial(c1: char, c2: char, scheme: PinyinScheme) -> Option<&'static str> {
    match scheme {
        // 小鹤双拼: 1-letter finals double (aa/ee/oo), 2-letter keep literal (ai/an/ao/ei/en/er/ou), 3-letter use first+finalKey (ah=ang, eg=eng)
        PinyinScheme::Xiaohe => match (c1, c2) {
            ('a', 'a') => Some("a"),
            ('a', 'i') => Some("ai"),
            ('a', 'n') => Some("an"),
            ('a', 'h') => Some("ang"),
            ('a', 'o') => Some("ao"),
            ('e', 'e') => Some("e"),
            ('e', 'i') => Some("ei"),
            ('e', 'n') => Some("en"),
            ('e', 'g') => Some("eng"),
            ('e', 'r') => Some("er"),
            ('o', 'o') => Some("o"),
            ('o', 'u') => Some("ou"),
            _ => None,
        },
        // 自然码双拼: supports both `first_letter + final` AND traditional `o + finalKey` zero-initial conventions
        PinyinScheme::Ziranma => match (c1, c2) {
            ('a', 'a') | ('o', 'a') => Some("a"),
            ('a', 'i') | ('o', 'l') => Some("ai"),
            ('a', 'n') | ('o', 'j') => Some("an"),
            ('a', 'h') | ('o', 'h') => Some("ang"),
            ('a', 'o') | ('o', 'k') => Some("ao"),
            ('e', 'e') | ('o', 'e') => Some("e"),
            ('e', 'i') | ('o', 'z') => Some("ei"),
            ('e', 'n') | ('o', 'f') => Some("en"),
            ('e', 'g') | ('o', 'g') => Some("eng"),
            ('e', 'r') | ('o', 'r') => Some("er"),
            ('o', 'o') => Some("o"),
            ('o', 'u') | ('o', 'b') => Some("ou"),
            _ => None,
        },
        // 微软双拼 & 搜狗双拼: zero-initial always starts with `o` + final key
        PinyinScheme::Microsoft | PinyinScheme::Sogou => {
            if c1 != 'o' {
                return None;
            }
            match c2 {
                'a' => Some("a"),
                'l' => Some("ai"),
                'j' => Some("an"),
                'h' => Some("ang"),
                'k' => Some("ao"),
                'e' => Some("e"),
                'z' => Some("ei"),
                'f' => Some("en"),
                'g' => Some("eng"),
                'r' => Some("er"),
                'o' => Some("o"),
                'b' => Some("ou"),
                _ => None,
            }
        }
        // 智能ABC双拼: zero-initial always starts with `o` + ABC final key
        PinyinScheme::ZhinengAbc => {
            if c1 != 'o' {
                return None;
            }
            match c2 {
                'a' => Some("a"),
                'l' => Some("ai"),
                'f' => Some("an"),
                'h' => Some("ang"),
                'k' => Some("ao"),
                'e' => Some("e"),
                'q' => Some("ei"),
                'w' => Some("en"),
                'g' => Some("eng"),
                'r' => Some("er"),
                'o' => Some("o"),
                'b' => Some("ou"),
                _ => None,
            }
        }
        PinyinScheme::FullPinyin => None,
    }
}

fn map_finals(c: char, scheme: PinyinScheme) -> &'static [&'static str] {
    match scheme {
        // 小鹤双拼 (Xiaohe)
        PinyinScheme::Xiaohe => match c {
            'q' => &["iu"],
            'w' => &["ei"],
            'e' => &["e"],
            'r' => &["uan"],
            't' => &["ue", "ve"],
            'y' => &["un"],
            'u' => &["u"],
            'i' => &["i"],
            'o' => &["uo", "o"],
            'p' => &["ie"],
            'a' => &["a"],
            's' => &["ong", "iong"],
            'd' => &["ai"],
            'f' => &["en"],
            'g' => &["eng"],
            'h' => &["ang"],
            'j' => &["an"],
            'k' => &["ing", "uai"],
            'l' => &["iang", "uang"],
            'z' => &["ou"],
            'x' => &["ia", "ua"],
            'c' => &["ao"],
            'v' => &["ui", "v"],
            'b' => &["in"],
            'n' => &["iao"],
            'm' => &["ian"],
            _ => &[],
        },
        // 自然码双拼 (Ziranma)
        PinyinScheme::Ziranma => match c {
            'q' => &["iu"],
            'w' => &["ia", "ua"],
            'e' => &["e"],
            'r' => &["uan"],
            't' => &["ue", "ve"],
            'y' => &["ing", "uai"],
            'u' => &["u"],
            'i' => &["i"],
            'o' => &["uo", "o"],
            'p' => &["un"],
            'a' => &["a"],
            's' => &["ong", "iong"],
            'd' => &["iang", "uang"],
            'f' => &["en"],
            'g' => &["eng"],
            'h' => &["ang"],
            'j' => &["an"],
            'k' => &["ao"],
            'l' => &["ai"],
            'z' => &["ei"],
            'x' => &["ie"],
            'c' => &["iao"],
            'v' => &["ui", "v"],
            'b' => &["ou"],
            'n' => &["in"],
            'm' => &["ian"],
            _ => &[],
        },
        // 微软双拼 (Microsoft) & 搜狗双拼 (Sogou)
        PinyinScheme::Microsoft | PinyinScheme::Sogou => match c {
            'q' => &["iu"],
            'w' => &["ia", "ua"],
            'e' => &["e"],
            'r' => &["uan", "er"],
            't' => &["ue", "ve"],
            'y' => &["uai", "v"],
            'u' => &["u"],
            'i' => &["i"],
            'o' => &["uo", "o"],
            'p' => &["un"],
            'a' => &["a"],
            's' => &["ong", "iong"],
            'd' => &["iang", "uang"],
            'f' => &["en"],
            'g' => &["eng"],
            'h' => &["ang"],
            'j' => &["an"],
            'k' => &["ao"],
            'l' => &["ai"],
            ';' => &["ing"],
            'z' => &["ei"],
            'x' => &["ie"],
            'c' => &["iao"],
            'v' => &["ui", "ve"],
            'b' => &["ou"],
            'n' => &["in"],
            'm' => &["ian"],
            _ => &[],
        },
        // 智能ABC双拼 (Zhineng ABC)
        PinyinScheme::ZhinengAbc => match c {
            'q' => &["ei"],
            'w' => &["ian"],
            'e' => &["e"],
            'r' => &["iu", "er"],
            't' => &["iang", "uang"],
            'y' => &["ing"],
            'u' => &["u"],
            'i' => &["i"],
            'o' => &["uo", "o"],
            'p' => &["uan"],
            'a' => &["a"],
            's' => &["ong", "iong"],
            'd' => &["ia", "ua"],
            'f' => &["en"],
            'g' => &["eng"],
            'h' => &["ang"],
            'j' => &["an"],
            'k' => &["ao"],
            'l' => &["ai"],
            'z' => &["iao"],
            'x' => &["ie"],
            'c' => &["in", "uai"],
            'v' => &["v", "ue", "ve"],
            'b' => &["ou"],
            'n' => &["un"],
            'm' => &["ui", "ue"],
            _ => &[],
        },
        PinyinScheme::FullPinyin => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xiaohe_shuangpin_decodes_common_phrases_and_zero_initials() {
        // 中国 = vs go
        let (_, paths) = decode_shuangpin_paths("vsgo", PinyinScheme::Xiaohe, 4);
        assert!(paths.contains(&vec!["zhong".to_string(), "guo".to_string()]));

        // 双拼 = ul pb
        let (_, paths_sp) = decode_shuangpin_paths("ulpb", PinyinScheme::Xiaohe, 4);
        assert!(paths_sp.contains(&vec!["shuang".to_string(), "pin".to_string()]));

        // 简拼 = jm pb
        let (_, paths_jp) = decode_shuangpin_paths("jmpb", PinyinScheme::Xiaohe, 4);
        assert!(paths_jp.contains(&vec!["jian".to_string(), "pin".to_string()]));

        // 好像确实 = hc xl qt ui
        let (_, paths_hq) = decode_shuangpin_paths("hcxlqtui", PinyinScheme::Xiaohe, 4);
        assert!(paths_hq.contains(&vec![
            "hao".to_string(),
            "xiang".to_string(),
            "que".to_string(),
            "shi".to_string()
        ]));

        // 零声母: 爱 = ai, 安 = an, 昂 = ah, 哦 = oo, 额 = ee
        assert_eq!(decode_pair('a', 'i', PinyinScheme::Xiaohe), vec!["ai"]);
        assert_eq!(decode_pair('a', 'h', PinyinScheme::Xiaohe), vec!["ang"]);
        assert_eq!(decode_pair('e', 'e', PinyinScheme::Xiaohe), vec!["e"]);

        // Trailing odd letter acts as incomplete initial (`ul p` -> `shuang p*`)
        let (steps, paths_odd) = decode_shuangpin_paths("ulp", PinyinScheme::Xiaohe, 4);
        assert_eq!(steps.len(), 2);
        assert!(steps[1].is_incomplete);
        assert_eq!(paths_odd[0], vec!["shuang".to_string(), "p".to_string()]);
    }

    #[test]
    fn microsoft_and_ziranma_shuangpin_work() {
        // 微软双拼: 中国 = vs go, 爱 = ol, 简拼 = jm pn
        let (_, ms) = decode_shuangpin_paths("vsgo", PinyinScheme::Microsoft, 4);
        assert!(ms.contains(&vec!["zhong".to_string(), "guo".to_string()]));
        assert_eq!(decode_pair('o', 'l', PinyinScheme::Microsoft), vec!["ai"]);

        // 自然码: 学习 = xt xi, 双拼 = ud pn
        let (_, zr) = decode_shuangpin_paths("udpn", PinyinScheme::Ziranma, 4);
        assert!(zr.contains(&vec!["shuang".to_string(), "pin".to_string()]));
    }

    #[test]
    fn xiaohe_virtual_fuzzy_pairs_decode_without_polluting_valid_pairs() {
        use crate::pinyin::parse_custom_fuzzy_rules_text;

        let mut fuzzy = FuzzyPinyinConfig::default();
        fuzzy.eng_ong = true;
        fuzzy.r_l = true;
        fuzzy.custom_rules = parse_custom_fuzzy_rules_text("^k>q");

        // `fs` -> virtual `fong` (for `feng` 风)
        let (steps_fs, paths_fs) =
            decode_shuangpin_paths_with_fuzzy("fs", PinyinScheme::Xiaohe, &fuzzy, 4);
        assert_eq!(steps_fs.len(), 1);
        assert!(!steps_fs[0].is_incomplete);
        assert_eq!(paths_fs[0], vec!["fong".to_string()]);

        // `lf` -> virtual `len` (for `ren` 人)
        let (_, paths_lf) =
            decode_shuangpin_paths_with_fuzzy("lf", PinyinScheme::Xiaohe, &fuzzy, 4);
        assert_eq!(paths_lf[0], vec!["len".to_string()]);

        // `ki` -> virtual `ki` (for `qi` 起)
        let (_, paths_ki) =
            decode_shuangpin_paths_with_fuzzy("ki", PinyinScheme::Xiaohe, &fuzzy, 4);
        assert_eq!(paths_ki[0], vec!["ki".to_string()]);

        // Already-valid pair `dk` (`ding` 定) must NEVER be polluted by virtual `duai`
        let (steps_dk, _) =
            decode_shuangpin_paths_with_fuzzy("dk", PinyinScheme::Xiaohe, &fuzzy, 4);
        assert_eq!(steps_dk[0].syllables, vec!["ding".to_string()]);
    }
}
