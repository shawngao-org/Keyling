use flate2::read::GzDecoder;
use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

/// Embedded CMU Pronouncing Dictionary (BSD-2-Clause, ~125,915 American English words -> IPA).
/// Decompressed once per process (zero disk IO, O(1) < 1 µs lookup on keystroke hot-path).
const EN_IPA_TSV_GZ: &[u8] = include_bytes!("../../../data/en_ipa.tsv.gz");

static EN_IPA_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();

/// Modern everyday / tech vocabulary not present in the historical CMUdict release.
const MODERN_SUPPLEMENTS: &[(&str, &str)] = &[
    ("wechat", "ˈwiːˌtʃæt"),
    ("github", "ˈɡɪtˌhʌb"),
    ("macos", "ˌmækˌoʊˈɛs"),
    ("ios", "ˌaɪˌoʊˈɛs"),
    ("iphone", "ˈaɪˌfoʊn"),
    ("ipad", "ˈaɪˌpæd"),
    ("airpods", "ˈɛrˌpɑːdz"),
    ("emoji", "ɪˈmoʊdʒi"),
    ("emojis", "ɪˈmoʊdʒiz"),
    ("pinyin", "ˈpɪnˌjɪn"),
    ("shuangpin", "ˈʃwɑːŋˌpɪn"),
    ("bilibili", "ˌbɪliˈbɪli"),
    ("tiktok", "ˈtɪkˌtɑːk"),
    ("douyin", "ˈdoʊˌjɪn"),
    ("alipay", "ˈɑːliˌpeɪ"),
    ("taobao", "ˈtaʊˌbaʊ"),
    ("chatgpt", "ˌtʃætˌdʒiːpiːˈtiː"),
    ("deepseek", "ˈdiːpˌsiːk"),
    ("openai", "ˌoʊpənˌeɪˈaɪ"),
    ("kubernetes", "ˌkuːbərˈnɛtiːz"),
    ("docker", "ˈdɑːkər"),
    ("typescript", "ˈtaɪpˌskrɪpt"),
    ("javascript", "ˈdʒɑːvəˌskrɪpt"),
    ("golang", "ˈɡoʊˌlæŋ"),
    ("markdown", "ˈmɑːrkˌdaʊn"),
    ("json", "ˈdʒeɪˌsɑːn"),
    ("yaml", "ˈjæməl"),
    ("toml", "ˈtɑːməl"),
    ("regex", "ˈrɛdʒˌɛks"),
    ("async", "ˈeɪˌsɪŋk"),
    ("frontend", "ˈfrʌntˌɛnd"),
    ("backend", "ˈbækˌɛnd"),
    ("fullstack", "ˈfʊlˌstæk"),
    ("devops", "ˈdɛvˌɑːps"),
    ("blockchain", "ˈblɑːkˌtʃeɪn"),
    ("wifi", "ˈwaɪˌfaɪ"),
    ("bluetooth", "ˈbluːˌtuːθ"),
    ("selfie", "ˈsɛlfi"),
    ("podcast", "ˈpɑːdˌkæst"),
    ("vlog", "vlɔːɡ"),
    ("meme", "miːm"),
    ("memes", "miːmz"),
    ("app", "æp"),
    ("apps", "æps"),
    ("ok", "ˌoʊˈkeɪ"),
    ("okay", "ˌoʊˈkeɪ"),
    ("ai", "ˌeɪˈaɪ"),
    ("api", "ˌeɪpiːˈaɪ"),
    ("sdk", "ˌɛsdiːˈkeɪ"),
    ("ui", "ˌjuːˈaɪ"),
    ("ux", "ˌjuːˈɛks"),
    ("llm", "ˌɛlɛlˈɛm"),
    ("cpu", "ˌsiːpiːˈjuː"),
    ("gpu", "ˌdʒiːpiːˈjuː"),
    ("url", "ˌjuːɑːrˈɛl"),
    ("ime", "ˌaɪɛmˈiː"),
    ("pdf", "ˌpiːdiːˈɛf"),
    ("vpn", "ˌviːpiːˈɛn"),
    ("qr", "ˌkjuːˈɑːr"),
];

fn ipa_map() -> &'static HashMap<String, String> {
    EN_IPA_MAP.get_or_init(|| {
        let mut map = HashMap::with_capacity(130_000);
        let mut decoder = GzDecoder::new(EN_IPA_TSV_GZ);
        let mut text = String::new();
        if decoder.read_to_string(&mut text).is_ok() {
            for line in text.lines() {
                if let Some((word, ipa)) = line.split_once('\t') {
                    if !word.is_empty() && !ipa.is_empty() {
                        map.insert(word.to_string(), ipa.to_string());
                    }
                }
            }
        }
        for &(w, ipa) in MODERN_SUPPLEMENTS {
            map.insert(w.to_string(), ipa.to_string());
        }
        map
    })
}

/// Pre-warm the static English IPA dictionary off the keystroke hot path (e.g. during startup).
pub fn warm_up_english_ipa() {
    let _ = ipa_map();
}

/// Look up a single normalized lowercase English token (supports possessives, hyphens, and regular inflections).
fn lookup_single_token(map: &HashMap<String, String>, raw: &str) -> Option<String> {
    let w = raw.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '\'' && c != '-');
    if w.is_empty() {
        return None;
    }
    if let Some(ipa) = map.get(w) {
        return Some(ipa.clone());
    }

    // Possessive `'s`
    if let Some(stem) = w.strip_suffix("'s") {
        if let Some(base) = map.get(stem) {
            return Some(format!("{}{}", base, plural_suffix_ipa(base)));
        }
    }

    // Hyphenated compound (e.g. `well-known`, `multi-threaded`, `e-mail`)
    if w.contains('-') {
        let mut parts = Vec::new();
        for seg in w.split('-').filter(|s| !s.is_empty()) {
            parts.push(lookup_single_token(map, seg)?);
        }
        if !parts.is_empty() {
            return Some(parts.join(" "));
        }
    }

    // Regular inflectional / derivational fallbacks when base stem is in CMUdict
    if let Some(stem) = w.strip_suffix("ies") {
        if stem.len() >= 2 {
            let y_form = format!("{}y", stem);
            if let Some(base) = map.get(&y_form) {
                return Some(format!("{}z", base));
            }
        }
    }
    if let Some(stem) = w.strip_suffix("ied") {
        if stem.len() >= 2 {
            let y_form = format!("{}y", stem);
            if let Some(base) = map.get(&y_form) {
                return Some(format!("{}d", base));
            }
        }
    }
    if let Some(stem) = w.strip_suffix("ing") {
        if stem.len() >= 2 {
            let candidates = [
                stem.to_string(),
                format!("{}e", stem),
                // Doubled final consonant: running -> run
                if stem.len() >= 3 && stem.as_bytes()[stem.len() - 1] == stem.as_bytes()[stem.len() - 2] {
                    stem[..stem.len() - 1].to_string()
                } else {
                    String::new()
                },
            ];
            for c in candidates {
                if !c.is_empty() {
                    if let Some(base) = map.get(&c) {
                        return Some(format!("{}ɪŋ", base));
                    }
                }
            }
        }
    }
    if let Some(stem) = w.strip_suffix("ed") {
        if stem.len() >= 2 {
            let candidates = [
                stem.to_string(),
                format!("{}e", stem),
                if stem.len() >= 3 && stem.as_bytes()[stem.len() - 1] == stem.as_bytes()[stem.len() - 2] {
                    stem[..stem.len() - 1].to_string()
                } else {
                    String::new()
                },
            ];
            for c in candidates {
                if !c.is_empty() {
                    if let Some(base) = map.get(&c) {
                        return Some(format!("{}{}", base, past_suffix_ipa(base)));
                    }
                }
            }
        }
    }
    if let Some(stem) = w.strip_suffix("es") {
        if stem.len() >= 2 {
            if let Some(base) = map.get(stem) {
                return Some(format!("{}{}", base, plural_suffix_ipa(base)));
            }
        }
    }
    if let Some(stem) = w.strip_suffix('s') {
        if stem.len() >= 2 {
            if let Some(base) = map.get(stem) {
                return Some(format!("{}{}", base, plural_suffix_ipa(base)));
            }
        }
    }
    if let Some(stem) = w.strip_suffix("ly") {
        if stem.len() >= 2 {
            if let Some(base) = map.get(stem) {
                return Some(format!("{}li", base));
            }
        }
    }
    if let Some(stem) = w.strip_suffix("ness") {
        if stem.len() >= 2 {
            if let Some(base) = map.get(stem) {
                return Some(format!("{}nəs", base));
            }
        }
    }
    if let Some(stem) = w.strip_suffix("er") {
        if stem.len() >= 2 {
            if let Some(base) = map.get(stem).or_else(|| map.get(&format!("{}e", stem))) {
                return Some(format!("{}ər", base));
            }
        }
    }

    None
}

fn plural_suffix_ipa(base: &str) -> &'static str {
    if base.ends_with("s")
        || base.ends_with("z")
        || base.ends_with("ʃ")
        || base.ends_with("ʒ")
        || base.ends_with("tʃ")
        || base.ends_with("dʒ")
    {
        "ɪz"
    } else if base.ends_with('p')
        || base.ends_with('t')
        || base.ends_with('k')
        || base.ends_with('f')
        || base.ends_with('θ')
    {
        "s"
    } else {
        "z"
    }
}

fn past_suffix_ipa(base: &str) -> &'static str {
    if base.ends_with('t') || base.ends_with('d') {
        "ɪd"
    } else if base.ends_with('p')
        || base.ends_with('k')
        || base.ends_with('f')
        || base.ends_with('s')
        || base.ends_with("ʃ")
        || base.ends_with("tʃ")
        || base.ends_with('θ')
    {
        "t"
    } else {
        "d"
    }
}

/// Strip parenthetical gloss notes like `twist (sth)` or `to study (hard)` and take the primary clause.
fn clean_english_gloss(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    for ch in text.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    let primary = out
        .split([';', '/', ','])
        .next()
        .unwrap_or("")
        .trim();
    primary.to_string()
}

/// Convert an English word or short phrase (1..=5 words) into IPA wrapped in `/.../`.
/// Returns an empty string for non-English text or long full sentences where inline IPA would overflow.
pub fn lookup_english_ipa(text: &str) -> String {
    let cleaned = clean_english_gloss(text);
    if cleaned.is_empty() {
        return String::new();
    }

    let tokens: Vec<String> = cleaned
        .split_whitespace()
        .map(|t| {
            t.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '\'' && c != '-')
                .to_ascii_lowercase()
        })
        .filter(|t| !t.is_empty() && t.chars().any(|c| c.is_ascii_alphabetic()))
        .collect();

    if tokens.is_empty() || tokens.len() > 5 {
        return String::new();
    }

    let map = ipa_map();

    // If a dictionary gloss starts with infinitive `to <verb>` (common in CC-CEDICT like `to twist`, `to study`),
    // prefer clean IPA for the head verb when 2 words, or full short-phrase IPA otherwise.
    let effective_tokens: &[String] = if tokens.len() == 2 && tokens[0] == "to" {
        &tokens[1..]
    } else {
        &tokens[..]
    };

    let mut ipas = Vec::with_capacity(effective_tokens.len());
    for tok in effective_tokens {
        match lookup_single_token(map, tok) {
            Some(ipa) => ipas.push(ipa),
            None => return String::new(),
        }
    }

    let joined = ipas.join(" ");
    if joined.is_empty() || joined.chars().count() > 56 {
        return String::new();
    }
    format!("/{}/", joined)
}

/// Resolve the best IPA from a slice of English translations (tries primary first, then secondary concise glosses).
pub fn lookup_english_ipa_from_translations(translations: &[String]) -> String {
    for tr in translations.iter().take(3) {
        let ipa = lookup_english_ipa(tr);
        if !ipa.is_empty() {
            return ipa;
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_common_words_inflections_and_phrases_to_ipa() {
        assert_eq!(lookup_english_ipa("twist"), "/twɪst/");
        assert_eq!(lookup_english_ipa("to twist"), "/twɪst/");
        assert_eq!(lookup_english_ipa("computer"), "/kəmˈpjuːtər/");
        assert_eq!(lookup_english_ipa("WeChat"), "/ˈwiːˌtʃæt/");
        assert_eq!(lookup_english_ipa("good morning"), "/ɡʊd ˈmɔːrnɪŋ/");
        assert_eq!(lookup_english_ipa("well-known"), "/ˈwɛlˈnoʊn/");
        assert_eq!(lookup_english_ipa("code-review"), "/koʊd ˌriːˈvjuː/");
        assert_eq!(lookup_english_ipa("twist (sth)"), "/twɪst/");
        assert!(!lookup_english_ipa("artificial intelligence").is_empty());
        // Long full sentences gracefully omit IPA instead of overflowing the UI bar
        assert_eq!(
            lookup_english_ipa("I have been working for more than five hours today"),
            ""
        );
    }
}
