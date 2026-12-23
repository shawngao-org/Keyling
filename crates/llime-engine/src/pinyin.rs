use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::OnceLock;

/// Per-rule toggleable fuzzy Pinyin configuration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FuzzyPinyinConfig {
    pub enabled: bool,
    pub z_zh: bool,
    pub c_ch: bool,
    pub s_sh: bool,
    pub l_n: bool,
    pub f_h: bool,
    pub r_l: bool,
    pub an_ang: bool,
    pub en_eng: bool,
    pub in_ing: bool,
    pub ian_iang: bool,
    pub uan_uang: bool,
}

impl Default for FuzzyPinyinConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            z_zh: true,
            c_ch: true,
            s_sh: true,
            l_n: true,
            f_h: false,
            r_l: false,
            an_ang: true,
            en_eng: true,
            in_ing: true,
            ian_iang: false,
            uan_uang: false,
        }
    }
}

/// Complete standard Mandarin Pinyin syllable set.
const VALID_SYLLABLES_RAW: &str = "\
a ai an ang ao \
ba bai ban bang bao bei ben beng bi bian biao bie bin bing bo bu \
ca cai can cang cao ce cen ceng cha chai chan chang chao che chen cheng chi chong chou chu chua chuai chuan chuang chui chun chuo ci cong cou cu cuan cui cun cuo \
da dai dan dang dao de dei den deng di dia dian diao die ding diu dong dou du duan dui dun duo \
e ei en eng er \
fa fan fang fei fen feng fo fou fu \
ga gai gan gang gao ge gei gen geng gong gou gu gua guai guan guang gui gun guo \
ha hai han hang hao he hei hen heng hong hou hu hua huai huan huang hui hun huo \
ji jia jian jiang jiao jie jin jing jiong jiu ju juan jue jun \
ka kai kan kang kao ke kei ken keng kong kou ku kua kuai kuan kuang kui kun kuo \
la lai lan lang lao le lei leng li lia lian liang liao lie lin ling liu lo long lou lu luan lue lun luo lv lve \
ma mai man mang mao me mei men meng mi mian miao mie min ming miu mo mou mu \
na nai nan nang nao ne nei nen neng ni nian niang niao nie nin ning niu nong nou nu nuan nue nun nuo nv nve \
o ou \
pa pai pan pang pao pei pen peng pi pian piao pie pin ping po pou pu \
qi qia qian qiang qiao qie qin qing qiong qiu qu quan que qun \
ran rang rao re ren reng ri rong rou ru rua ruan rui run ruo \
sa sai san sang sao se sen seng sha shai shan shang shao she shei shen sheng shi shou shu shua shuai shuan shuang shui shun shuo si song sou su suan sui sun suo \
ta tai tan tang tao te tei teng ti tian tiao tie ting tong tou tu tuan tui tun tuo \
wa wai wan wang wei wen weng wo wu \
xi xia xian xiang xiao xie xin xing xiong xiu xu xuan xue xun \
ya yan yang yao ye yi yin ying yo yong you yu yuan yue yun \
za zai zan zang zao ze zei zen zeng zha zhai zhan zhang zhao zhe zhei zhen zheng zhi zhong zhou zhu zhua zhuai zhuan zhuang zhui zhun zhuo zi zong zou zu zuan zui zun zuo";

pub fn valid_syllables() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| VALID_SYLLABLES_RAW.split_whitespace().collect())
}

pub fn valid_initials() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| {
        [
            "b", "p", "m", "f", "d", "t", "n", "l", "g", "k", "h", "j", "q", "x", "zh", "ch",
            "sh", "r", "z", "c", "s", "y", "w",
        ]
        .into_iter()
        .collect()
    })
}

pub fn syllable_prefixes() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| {
        let mut prefixes = HashSet::with_capacity(640);
        for &syl in valid_syllables() {
            for len in 1..=syl.len() {
                prefixes.insert(&syl[..len]);
            }
        }
        prefixes
    })
}

pub fn is_valid_syllable(s: &str) -> bool {
    valid_syllables().contains(s)
}

pub fn is_syllable_prefix(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    syllable_prefixes().contains(s)
}

/// O(1) precomputed lookup table mapping any 1..=6 letter Pinyin prefix (e.g. `"g"`, `"zh"`, `"zho"`, `"d"`)
/// to all valid complete Mandarin syllables starting with that prefix (including `z->zh*`, `c->ch*`, `s->sh*`
/// automatically because `"zh..."` starts with `"z"`!).
pub fn syllables_starting_with(prefix: &str) -> &'static [&'static str] {
    static MAP: OnceLock<HashMap<&'static str, Vec<&'static str>>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut m: HashMap<&'static str, Vec<&'static str>> = HashMap::with_capacity(640);
        let mut all_syls: Vec<&'static str> = valid_syllables().iter().copied().collect();
        all_syls.sort_unstable();
        for syl in all_syls {
            for len in 1..=syl.len() {
                m.entry(&syl[..len]).or_default().push(syl);
            }
        }
        m
    });
    map.get(prefix).map(|v| v.as_slice()).unwrap_or(&[])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyllableSpan {
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub is_full: bool,
    pub is_initial: bool,
}

/// Segment an input string (with optional `'` separators) into top candidate syllable paths.
/// Supports full syllables, initialisms (简拼), and incomplete trailing prefixes.
pub fn segment_pinyin(raw: &str, max_paths: usize) -> Vec<Vec<String>> {
    let cleaned = raw.trim().to_ascii_lowercase();
    if cleaned.is_empty() {
        return Vec::new();
    }

    // Split on explicit apostrophe delimiters first (`xi'an` -> ["xi", "an"])
    if cleaned.contains('\'') {
        let parts: Vec<&str> = cleaned.split('\'').filter(|p| !p.is_empty()).collect();
        let mut combined: Vec<Vec<String>> = vec![Vec::new()];
        for part in parts {
            let sub_paths = segment_continuous(part, 3);
            if sub_paths.is_empty() {
                for c in &mut combined {
                    c.push(part.to_string());
                }
            } else {
                let mut next_combined = Vec::new();
                for prefix in &combined {
                    for sp in &sub_paths {
                        let mut p = prefix.clone();
                        p.extend(sp.iter().cloned());
                        next_combined.push(p);
                        if next_combined.len() >= max_paths {
                            break;
                        }
                    }
                    if next_combined.len() >= max_paths {
                        break;
                    }
                }
                combined = next_combined;
            }
        }
        return combined;
    }

    segment_continuous(&cleaned, max_paths)
}

fn segment_continuous(s: &str, max_paths: usize) -> Vec<Vec<String>> {
    let n = s.len();
    let bytes = s.as_bytes();
    if !bytes.iter().all(|b| b.is_ascii_alphabetic()) {
        return Vec::new();
    }

    // Build DAG edges: for each position i, find all valid full syllables, or initials/prefixes.
    let mut edges: Vec<Vec<(usize, String, i32)>> = vec![Vec::new(); n];
    let syllables = valid_syllables();
    let initials = valid_initials();

    for i in 0..n {
        let max_len = (n - i).min(6);
        let mut has_full = false;
        // Prefer longer full syllables first
        for len in (1..=max_len).rev() {
            let slice = &s[i..i + len];
            if syllables.contains(slice) {
                // Penalize bare 1-letter mid-word vowel splits (`a`/`e`/`o`) strongly so `qu na` beats `qun a`,
                // while keeping multi-letter vowel-initial syllables (`an`/`ang`/`ai`/`ao`/`en`/`er`/`ou`) competitive
                // so ambiguous boundaries like `fang'an` (方案), `ping'an` (平安), `dang'an` (档案), `jin'e` (金额),
                // and `qin'ai` (亲爱) are always explored alongside `fan'gan` / `pin'gan` / `dan'gan`!
                let mid_vowel_pen = if i > 0 && matches!(slice.as_bytes()[0], b'a' | b'e' | b'o') {
                    if len == 1 { 4 } else { 1 }
                } else {
                    0
                };
                edges[i].push((i + len, slice.to_string(), 10 - (len as i32) + mid_vowel_pen));
                has_full = true;
            }
        }
        // Support initialisms (zh/ch/sh or single consonant)
        for len in [2usize, 1usize] {
            if i + len <= n {
                let slice = &s[i..i + len];
                if initials.contains(slice) && !syllables.contains(slice) {
                    let cost = if has_full { 18 } else { 14 };
                    edges[i].push((i + len, slice.to_string(), cost));
                }
            }
        }
        // Support incomplete trailing prefix at the end of input (e.g. "zhongg")
        if edges[i].is_empty() || i + 1 == n || n - i <= 5 {
            let tail = &s[i..n];
            if !syllables.contains(tail) && !initials.contains(tail) && is_syllable_prefix(tail) {
                edges[i].push((n, tail.to_string(), 20));
            }
        }
    }

    // Best-first search over DAG to return up to `max_paths` cleanest segmentations.
    #[derive(Clone)]
    struct State {
        pos: usize,
        cost: i32,
        path: Vec<String>,
    }

    let mut frontier: Vec<State> = vec![State {
        pos: 0,
        cost: 0,
        path: Vec::new(),
    }];
    let mut results: Vec<(i32, Vec<String>)> = Vec::new();
    let mut seen: HashSet<Vec<String>> = HashSet::new();
    let mut pos_visits: Vec<usize> = vec![0; n + 1];
    let per_pos_cap = (max_paths * 3).max(8);

    let mut expansions = 0usize;
    while !frontier.is_empty() && results.len() < max_paths && expansions < 256 {
        expansions += 1;
        // Pop minimum cost state
        let mut best_idx = 0;
        for (idx, st) in frontier.iter().enumerate() {
            if st.cost < frontier[best_idx].cost {
                best_idx = idx;
            }
        }
        let cur = frontier.swap_remove(best_idx);

        if cur.pos == n {
            if seen.insert(cur.path.clone()) {
                results.push((cur.cost, cur.path));
            }
            continue;
        }

        if pos_visits[cur.pos] >= per_pos_cap {
            continue;
        }
        pos_visits[cur.pos] += 1;

        for (next_pos, seg, edge_cost) in &edges[cur.pos] {
            let mut next_path = cur.path.clone();
            next_path.push(seg.clone());
            frontier.push(State {
                pos: *next_pos,
                cost: cur.cost + *edge_cost,
                path: next_path,
            });
        }
    }

    results.sort_by_key(|(c, _)| *c);
    results.into_iter().map(|(_, p)| p).collect()
}

/// Expand a single syllable under enabled fuzzy Pinyin rules.
/// Returns `(variant, penalty)` where penalty=0.0 for the original syllable.
pub fn expand_fuzzy_syllable(syl: &str, cfg: &FuzzyPinyinConfig) -> Vec<(String, f64)> {
    let mut results: Vec<(String, f64)> = vec![(syl.to_string(), 0.0)];
    if !cfg.enabled || syl.is_empty() {
        return results;
    }

    let mut queue: VecDeque<(String, f64)> = VecDeque::new();
    let mut visited: HashSet<String> = HashSet::new();
    visited.insert(syl.to_string());
    queue.push_back((syl.to_string(), 0.0));

    let initial_rules: &[(&str, &str, bool)] = &[
        ("zh", "z", cfg.z_zh),
        ("ch", "c", cfg.c_ch),
        ("sh", "s", cfg.s_sh),
        ("l", "n", cfg.l_n),
        ("f", "h", cfg.f_h),
        ("r", "l", cfg.r_l),
    ];

    let final_rules: &[(&str, &str, bool)] = &[
        ("iang", "ian", cfg.ian_iang),
        ("uang", "uan", cfg.uan_uang),
        ("ang", "an", cfg.an_ang),
        ("eng", "en", cfg.en_eng),
        ("ing", "in", cfg.in_ing),
    ];

    while let Some((cur, pen)) = queue.pop_front() {
        if pen >= 1.2 {
            continue;
        }
        // Apply initial swaps
        for &(a, b, on) in initial_rules {
            if !on {
                continue;
            }
            let candidates = [
                swap_prefix(&cur, a, b),
                swap_prefix(&cur, b, a),
            ];
            for cand in candidates.into_iter().flatten() {
                if (is_valid_syllable(&cand) || valid_initials().contains(cand.as_str()))
                    && visited.insert(cand.clone())
                {
                    let next_pen = pen + 0.55;
                    results.push((cand.clone(), next_pen));
                    queue.push_back((cand, next_pen));
                }
            }
        }
        // Apply final swaps
        for &(a, b, on) in final_rules {
            if !on {
                continue;
            }
            let candidates = [
                swap_suffix(&cur, a, b),
                swap_suffix(&cur, b, a),
            ];
            for cand in candidates.into_iter().flatten() {
                if is_valid_syllable(&cand) && visited.insert(cand.clone()) {
                    let next_pen = pen + 0.55;
                    results.push((cand.clone(), next_pen));
                    queue.push_back((cand, next_pen));
                }
            }
        }
    }

    results
}

fn swap_prefix(s: &str, from: &str, to: &str) -> Option<String> {
    if !s.starts_with(from) {
        return None;
    }
    // Avoid turning "zh..." into "zhh..." when swapping "z" -> "zh"
    if from.len() == 1 && to.len() == 2 && s.starts_with(to) {
        return None;
    }
    Some(format!("{}{}", to, &s[from.len()..]))
}

fn swap_suffix(s: &str, from: &str, to: &str) -> Option<String> {
    if !s.ends_with(from) {
        return None;
    }
    if from.len() < to.len() && s.ends_with(to) {
        return None;
    }
    let stem = &s[..s.len() - from.len()];
    if stem.is_empty() && from.len() < 2 {
        return None;
    }
    Some(format!("{}{}", stem, to))
}

/// QWERTY keyboard adjacent keys for typo correction.
pub fn qwerty_neighbors(c: char) -> &'static str {
    match c {
        'q' => "wa",
        'w' => "qesa",
        'e' => "wrsd",
        'r' => "etdf",
        't' => "ryfg",
        'y' => "tugh",
        'u' => "yihj",
        'i' => "uojk",
        'o' => "ipkl",
        'p' => "ol",
        'a' => "qwsz",
        's' => "qwedxza",
        'd' => "erfcxs",
        'f' => "rtgvcd",
        'g' => "tyhbvf",
        'h' => "yujnbg",
        'j' => "uikmnh",
        'k' => "iolmj",
        'l' => "opk",
        'z' => "asx",
        'x' => "zsdc",
        'c' => "xdfv",
        'v' => "cfgb",
        'b' => "vghn",
        'n' => "bhjm",
        'm' => "njk",
        _ => "",
    }
}

/// Generate bounded typo-corrected variants for an input string:
/// 1. Adjacent character transpositions (e.g., `zohngguo` -> `zhongguo`, `xuxe` -> `xuex`)
/// 2. Single QWERTY neighbor key substitutions (e.g., `zhonhguo` -> `zhongguo`)
pub fn generate_typo_variants(input: &str, max_variants: usize) -> Vec<(String, f64)> {
    let s = input.to_ascii_lowercase();
    let bytes = s.as_bytes();
    if bytes.len() < 3 || bytes.len() > 24 || !bytes.iter().all(|b| b.is_ascii_alphabetic()) {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    seen.insert(s.clone());

    // 1. Adjacent transpositions (lowest typo penalty)
    for i in 0..bytes.len() - 1 {
        if bytes[i] == bytes[i + 1] {
            continue;
        }
        let mut v = bytes.to_vec();
        v.swap(i, i + 1);
        let cand = String::from_utf8(v).unwrap();
        if seen.insert(cand.clone()) {
            out.push((cand, 1.1));
            if out.len() >= max_variants {
                return out;
            }
        }
    }

    // 2. QWERTY adjacent-key substitutions
    for i in 0..bytes.len() {
        let ch = bytes[i] as char;
        for nb in qwerty_neighbors(ch).bytes() {
            let mut v = bytes.to_vec();
            v[i] = nb;
            let cand = String::from_utf8(v).unwrap();
            if seen.insert(cand.clone()) {
                out.push((cand, 1.4));
                if out.len() >= max_variants {
                    return out;
                }
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_full_and_apostrophe_and_initials() {
        let p = segment_pinyin("zhongguo", 5);
        assert!(p.contains(&vec!["zhong".to_string(), "guo".to_string()]));

        let xian_sep = segment_pinyin("xi'an", 5);
        assert_eq!(xian_sep[0], vec!["xi".to_string(), "an".to_string()]);

        let zg = segment_pinyin("zg", 5);
        assert!(zg.contains(&vec!["z".to_string(), "g".to_string()]));
    }

    #[test]
    fn expands_fuzzy_pinyin_rules() {
        let cfg = FuzzyPinyinConfig::default();
        let zh = expand_fuzzy_syllable("zong", &cfg);
        assert!(zh.iter().any(|(s, _)| s == "zhong"));

        let ln = expand_fuzzy_syllable("lan", &cfg);
        assert!(ln.iter().any(|(s, _)| s == "nan"));
        assert!(ln.iter().any(|(s, _)| s == "lang"));
    }

    #[test]
    fn generates_transposition_and_qwerty_typos() {
        let vars = generate_typo_variants("zhonhguo", 128);
        assert!(vars.iter().any(|(s, _)| s == "zhongguo"));

        let vars2 = generate_typo_variants("zohngguo", 128);
        assert!(vars2.iter().any(|(s, _)| s == "zhongguo"));
    }
}
