use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock, RwLock};

fn default_true_bool() -> bool {
    true
}

/// Scope of a user-defined custom fuzzy Pinyin mapping rule.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum FuzzyRuleScope {
    #[default]
    Auto,
    Initial,
    Final,
    Syllable,
}

/// User-defined custom fuzzy Pinyin mapping rule (`from -> to` or `from <-> to`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct FuzzyCustomRule {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default = "default_true_bool")]
    pub bidirectional: bool,
    #[serde(default)]
    pub scope: FuzzyRuleScope,
    #[serde(default = "default_true_bool")]
    pub enabled: bool,
    #[serde(default)]
    pub note: String,
}

/// Per-rule toggleable fuzzy Pinyin configuration (31 built-in rules + custom rules).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(default)]
pub struct FuzzyPinyinConfig {
    pub enabled: bool,
    // 13 Initials
    pub z_zh: bool,
    pub c_ch: bool,
    pub s_sh: bool,
    pub l_n: bool,
    pub f_h: bool,
    pub r_l: bool,
    #[serde(default)]
    pub r_y: bool,
    #[serde(default)]
    pub g_k: bool,
    #[serde(default)]
    pub b_p: bool,
    #[serde(default)]
    pub d_t: bool,
    #[serde(default)]
    pub j_z: bool,
    #[serde(default)]
    pub q_c: bool,
    #[serde(default)]
    pub x_s: bool,
    // 12 Finals
    pub an_ang: bool,
    pub en_eng: bool,
    pub in_ing: bool,
    pub ian_iang: bool,
    pub uan_uang: bool,
    #[serde(default)]
    pub eng_ong: bool,
    #[serde(default)]
    pub un_ong: bool,
    #[serde(default)]
    pub in_en: bool,
    #[serde(default)]
    pub uo_o: bool,
    #[serde(default)]
    pub ai_ei: bool,
    #[serde(default)]
    pub ao_ou: bool,
    #[serde(default)]
    pub iong_un: bool,
    // 6 Dialect Syllable Pairs
    #[serde(default)]
    pub wang_huang: bool,
    #[serde(default)]
    pub fei_hui: bool,
    #[serde(default)]
    pub fu_hu: bool,
    #[serde(default)]
    pub fen_hun: bool,
    #[serde(default)]
    pub fa_hua: bool,
    #[serde(default)]
    pub feng_hong: bool,
    // Custom mappings
    #[serde(default)]
    pub custom_rules: Vec<FuzzyCustomRule>,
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
            r_y: false,
            g_k: false,
            b_p: false,
            d_t: false,
            j_z: false,
            q_c: false,
            x_s: false,
            an_ang: true,
            en_eng: true,
            in_ing: true,
            ian_iang: false,
            uan_uang: false,
            eng_ong: false,
            un_ong: false,
            in_en: false,
            uo_o: false,
            ai_ei: false,
            ao_ou: false,
            iong_un: false,
            wang_huang: false,
            fei_hui: false,
            fu_hu: false,
            fen_hun: false,
            fa_hua: false,
            feng_hong: false,
            custom_rules: Vec::new(),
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

pub fn valid_finals() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| {
        let mut set = HashSet::with_capacity(40);
        for &syl in valid_syllables() {
            let (_, fin) = split_initial_final(syl);
            if !fin.is_empty() {
                set.insert(fin);
            }
        }
        set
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

#[inline]
fn is_pinyin_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u' | b'v')
}

#[inline]
fn split_initial_final(s: &str) -> (&str, &str) {
    for (idx, b) in s.bytes().enumerate() {
        if is_pinyin_vowel(b) {
            return (&s[..idx], &s[idx..]);
        }
    }
    (s, "")
}

#[inline]
fn has_adjacent_identical_bytes(s: &str) -> bool {
    s.as_bytes().windows(2).any(|w| w[0] == w[1])
}

/// Normalize a custom fuzzy token: trim, replace `ü`/`Ü` with `v`, lowercase ASCII,
/// and validate `1..=6` ASCII `a..=z`.
pub fn normalize_fuzzy_token(raw: &str) -> Option<String> {
    let normalized = raw
        .trim()
        .replace('ü', "v")
        .replace('Ü', "v")
        .to_ascii_lowercase();
    if (1..=6).contains(&normalized.len()) && normalized.bytes().all(|b| b.is_ascii_lowercase()) {
        Some(normalized)
    } else {
        None
    }
}

/// Resolve `FuzzyRuleScope::Auto` into `Initial`, `Final`, or `Syllable`.
pub fn resolve_fuzzy_scope(scope: FuzzyRuleScope, from: &str, to: &str) -> FuzzyRuleScope {
    match scope {
        FuzzyRuleScope::Auto => {
            let has_vowel = |s: &str| s.bytes().any(is_pinyin_vowel);
            let starts_with_vowel = |s: &str| {
                s.as_bytes()
                    .first()
                    .copied()
                    .map(is_pinyin_vowel)
                    .unwrap_or(false)
            };
            if valid_initials().contains(from)
                || valid_initials().contains(to)
                || !has_vowel(from)
                || !has_vowel(to)
            {
                FuzzyRuleScope::Initial
            } else if starts_with_vowel(from) && starts_with_vowel(to) {
                FuzzyRuleScope::Final
            } else {
                FuzzyRuleScope::Syllable
            }
        }
        explicit => explicit,
    }
}

#[derive(Debug, Clone)]
enum ElementaryRule {
    Initial {
        from: String,
        to: String,
        penalty: f64,
    },
    BuiltinFinal {
        from: &'static str,
        to: &'static str,
        exclude_palatal_jqxy: bool,
        penalty: f64,
    },
    CustomFinal {
        from: String,
        to: String,
        penalty: f64,
    },
    Syllable {
        from: String,
        to: String,
        penalty: f64,
        is_explicit_custom: bool,
    },
}

impl ElementaryRule {
    #[inline]
    fn penalty(&self) -> f64 {
        match self {
            Self::Initial { penalty, .. }
            | Self::BuiltinFinal { penalty, .. }
            | Self::CustomFinal { penalty, .. }
            | Self::Syllable { penalty, .. } => *penalty,
        }
    }

    #[inline]
    fn is_explicit_custom_syllable(&self) -> bool {
        matches!(
            self,
            Self::Syllable {
                is_explicit_custom: true,
                ..
            }
        )
    }
}

/// Given `cur`, find pre-image `pre` such that applying `rule` forward (`from -> to`) transforms `pre` into `cur`.
fn apply_rule_backward(cur: &str, rule: &ElementaryRule) -> Option<String> {
    match rule {
        ElementaryRule::Syllable {
            from,
            to,
            is_explicit_custom,
            ..
        } => {
            if cur == to {
                if !is_explicit_custom && has_adjacent_identical_bytes(from) {
                    return None;
                }
                Some(from.clone())
            } else {
                None
            }
        }
        ElementaryRule::Initial { from, to, .. } => {
            if !cur.starts_with(to.as_str()) {
                return None;
            }
            if from.starts_with(to.as_str()) && cur.starts_with(from.as_str()) {
                return None;
            }
            let rest = &cur[to.len()..];
            // Remaining rime must be non-empty and begin with a Pinyin vowel (prevents `z` matching `zhong` -> `zhhong`/`jhong`)
            if rest.is_empty() || !is_pinyin_vowel(rest.as_bytes()[0]) {
                return None;
            }
            if !from.is_empty() && from.as_bytes().last() == rest.as_bytes().first() {
                return None;
            }
            let cand = format!("{}{}", from, rest);
            if !(1..=6).contains(&cand.len()) || has_adjacent_identical_bytes(&cand) {
                return None;
            }
            Some(cand)
        }
        ElementaryRule::BuiltinFinal {
            from,
            to,
            exclude_palatal_jqxy,
            ..
        } => {
            let (init, fin) = split_initial_final(cur);
            if fin != *to {
                return None;
            }
            if *exclude_palatal_jqxy && matches!(init, "j" | "q" | "x" | "y" | "") {
                return None;
            }
            if (*from == "uo" || *to == "uo") && init.is_empty() {
                return None;
            }
            let cand = format!("{}{}", init, from);
            if !(1..=6).contains(&cand.len()) || has_adjacent_identical_bytes(&cand) {
                return None;
            }
            Some(cand)
        }
        ElementaryRule::CustomFinal { from, to, .. } => {
            if !cur.ends_with(to.as_str()) {
                return None;
            }
            if from.ends_with(to.as_str()) && cur.ends_with(from.as_str()) {
                return None;
            }
            let (cur_init, cur_fin) = split_initial_final(cur);
            if to.len() == 1 && is_pinyin_vowel(to.as_bytes()[0]) && cur_fin != to {
                return None;
            }
            let stem = &cur[..cur.len() - to.len()];
            if stem.is_empty() && !is_valid_syllable(from) && from.len() < 2 {
                return None;
            }
            if !stem.is_empty()
                && !from.is_empty()
                && stem.as_bytes().last() == from.as_bytes().first()
            {
                return None;
            }
            if stem.bytes().any(is_pinyin_vowel)
                && !from.is_empty()
                && is_pinyin_vowel(from.as_bytes()[0])
            {
                let after_init = &stem[cur_init.len().min(stem.len())..];
                if !matches!(after_init, "i" | "u" | "v")
                    || matches!(from.as_bytes()[0], b'i' | b'u' | b'v')
                {
                    return None;
                }
            }
            let cand = format!("{}{}", stem, from);
            if !(1..=6).contains(&cand.len()) || has_adjacent_identical_bytes(&cand) {
                return None;
            }
            Some(cand)
        }
    }
}

/// Precompiled O(1) fuzzy Pinyin lookup map and virtual syllable set for a `FuzzyPinyinConfig`.
#[derive(Debug, Clone, Default)]
pub struct CompiledFuzzyMap {
    pub enabled: bool,
    /// Maps an input syllable (valid or virtual) to `(target_valid_syllable, penalty)` sorted by penalty ascending.
    pub syllable_targets: HashMap<String, Vec<(String, f64)>>,
    /// Maps an input initial token (e.g. `"z"`, `"zh"`, `"k"`, `"g"`, `"r"`, `"s"`) to `(target_initial_or_prefix, penalty)`.
    pub initial_targets: HashMap<String, Vec<(String, f64)>>,
    /// Non-standard input syllables (e.g. `"suai"`, `"fong"`, `"len"`, `"puo"`, `"go"`, `"ki"`, `"jign"`, `"siang"`)
    /// that resolve to at least one standard Mandarin syllable under active fuzzy rules.
    pub virtual_syllables: HashSet<String>,
}

impl CompiledFuzzyMap {
    pub fn compile(cfg: &FuzzyPinyinConfig) -> Self {
        if !cfg.enabled {
            return Self::default();
        }

        const BUILTIN_PEN: f64 = 0.55;
        const CUSTOM_PEN: f64 = 0.50;
        const MAX_PEN: f64 = 1.150_001;

        let mut rules: Vec<ElementaryRule> = Vec::with_capacity(128);
        let mut custom_initials: HashSet<String> = HashSet::new();
        let mut custom_finals: HashSet<String> = HashSet::new();

        let push_bi_initial = |rules: &mut Vec<ElementaryRule>, a: &str, b: &str| {
            rules.push(ElementaryRule::Initial {
                from: a.to_string(),
                to: b.to_string(),
                penalty: BUILTIN_PEN,
            });
            rules.push(ElementaryRule::Initial {
                from: b.to_string(),
                to: a.to_string(),
                penalty: BUILTIN_PEN,
            });
        };

        let push_bi_final =
            |rules: &mut Vec<ElementaryRule>, a: &'static str, b: &'static str, excl_jqxy: bool| {
                rules.push(ElementaryRule::BuiltinFinal {
                    from: a,
                    to: b,
                    exclude_palatal_jqxy: excl_jqxy,
                    penalty: BUILTIN_PEN,
                });
                rules.push(ElementaryRule::BuiltinFinal {
                    from: b,
                    to: a,
                    exclude_palatal_jqxy: excl_jqxy,
                    penalty: BUILTIN_PEN,
                });
            };

        let push_bi_syllable = |rules: &mut Vec<ElementaryRule>, a: &str, b: &str| {
            rules.push(ElementaryRule::Syllable {
                from: a.to_string(),
                to: b.to_string(),
                penalty: BUILTIN_PEN,
                is_explicit_custom: false,
            });
            rules.push(ElementaryRule::Syllable {
                from: b.to_string(),
                to: a.to_string(),
                penalty: BUILTIN_PEN,
                is_explicit_custom: false,
            });
        };

        // 13 Built-in Initials
        if cfg.z_zh {
            push_bi_initial(&mut rules, "z", "zh");
        }
        if cfg.c_ch {
            push_bi_initial(&mut rules, "c", "ch");
        }
        if cfg.s_sh {
            push_bi_initial(&mut rules, "s", "sh");
        }
        if cfg.l_n {
            push_bi_initial(&mut rules, "l", "n");
        }
        if cfg.f_h {
            push_bi_initial(&mut rules, "f", "h");
            push_bi_initial(&mut rules, "f", "hu");
            push_bi_syllable(&mut rules, "fei", "hui");
            push_bi_syllable(&mut rules, "fen", "hun");
            push_bi_syllable(&mut rules, "feng", "hong");
        }
        if cfg.r_l {
            push_bi_initial(&mut rules, "r", "l");
        }
        if cfg.r_y {
            push_bi_initial(&mut rules, "r", "y");
            push_bi_syllable(&mut rules, "ren", "yin");
            push_bi_syllable(&mut rules, "reng", "ying");
        }
        if cfg.g_k {
            push_bi_initial(&mut rules, "g", "k");
        }
        if cfg.b_p {
            push_bi_initial(&mut rules, "b", "p");
        }
        if cfg.d_t {
            push_bi_initial(&mut rules, "d", "t");
        }
        if cfg.j_z {
            push_bi_initial(&mut rules, "j", "z");
            for (a, b) in [
                ("jia", "za"),
                ("jian", "zan"),
                ("jiang", "zang"),
                ("jiao", "zao"),
                ("jie", "ze"),
                ("jin", "zen"),
                ("jing", "zeng"),
                ("jiu", "zou"),
            ] {
                push_bi_syllable(&mut rules, a, b);
            }
        }
        if cfg.q_c {
            push_bi_initial(&mut rules, "q", "c");
            for (a, b) in [
                ("qia", "ca"),
                ("qian", "can"),
                ("qiang", "cang"),
                ("qiao", "cao"),
                ("qie", "ce"),
                ("qin", "cen"),
                ("qing", "ceng"),
                ("qiu", "cou"),
            ] {
                push_bi_syllable(&mut rules, a, b);
            }
        }
        if cfg.x_s {
            push_bi_initial(&mut rules, "x", "s");
            for (a, b) in [
                ("xia", "sa"),
                ("xian", "san"),
                ("xiang", "sang"),
                ("xiao", "sao"),
                ("xie", "se"),
                ("xin", "sen"),
                ("xing", "seng"),
                ("xiu", "sou"),
            ] {
                push_bi_syllable(&mut rules, a, b);
            }
        }

        // 12 Built-in Finals
        if cfg.an_ang {
            push_bi_final(&mut rules, "an", "ang", false);
        }
        if cfg.en_eng {
            push_bi_final(&mut rules, "en", "eng", false);
        }
        if cfg.in_ing {
            push_bi_final(&mut rules, "in", "ing", false);
        }
        if cfg.ian_iang {
            push_bi_final(&mut rules, "ian", "iang", false);
            push_bi_syllable(&mut rules, "yan", "yang");
        }
        if cfg.uan_uang {
            push_bi_final(&mut rules, "uan", "uang", false);
            push_bi_syllable(&mut rules, "wan", "wang");
        }
        if cfg.eng_ong {
            push_bi_final(&mut rules, "eng", "ong", false);
            push_bi_syllable(&mut rules, "weng", "ong");
        }
        if cfg.un_ong {
            push_bi_final(&mut rules, "un", "ong", true);
        }
        if cfg.in_en {
            push_bi_final(&mut rules, "in", "en", false);
        }
        if cfg.uo_o {
            push_bi_final(&mut rules, "uo", "o", false);
            push_bi_syllable(&mut rules, "wo", "o");
        }
        if cfg.ai_ei {
            push_bi_final(&mut rules, "ai", "ei", false);
        }
        if cfg.ao_ou {
            push_bi_final(&mut rules, "ao", "ou", false);
        }
        if cfg.iong_un {
            for (a, b) in [
                ("jiong", "jun"),
                ("qiong", "qun"),
                ("xiong", "xun"),
                ("yong", "yun"),
            ] {
                push_bi_syllable(&mut rules, a, b);
            }
        }

        // 6 Dialect Syllable Pairs
        if cfg.wang_huang {
            push_bi_syllable(&mut rules, "wang", "huang");
        }
        if cfg.fei_hui {
            push_bi_syllable(&mut rules, "fei", "hui");
        }
        if cfg.fu_hu {
            push_bi_syllable(&mut rules, "fu", "hu");
        }
        if cfg.fen_hun {
            push_bi_syllable(&mut rules, "fen", "hun");
        }
        if cfg.fa_hua {
            push_bi_syllable(&mut rules, "fa", "hua");
        }
        if cfg.feng_hong {
            push_bi_syllable(&mut rules, "feng", "hong");
        }

        // Custom Rules
        for cr in &cfg.custom_rules {
            if !cr.enabled {
                continue;
            }
            let (Some(from), Some(to)) =
                (normalize_fuzzy_token(&cr.from), normalize_fuzzy_token(&cr.to))
            else {
                continue;
            };
            if from == to {
                continue;
            }
            let scope = resolve_fuzzy_scope(cr.scope, &from, &to);
            match scope {
                FuzzyRuleScope::Initial => {
                    custom_initials.insert(from.clone());
                    rules.push(ElementaryRule::Initial {
                        from: from.clone(),
                        to: to.clone(),
                        penalty: CUSTOM_PEN,
                    });
                    if cr.bidirectional {
                        custom_initials.insert(to.clone());
                        rules.push(ElementaryRule::Initial {
                            from: to,
                            to: from,
                            penalty: CUSTOM_PEN,
                        });
                    }
                }
                FuzzyRuleScope::Final => {
                    custom_finals.insert(from.clone());
                    rules.push(ElementaryRule::CustomFinal {
                        from: from.clone(),
                        to: to.clone(),
                        penalty: CUSTOM_PEN,
                    });
                    if cr.bidirectional {
                        custom_finals.insert(to.clone());
                        rules.push(ElementaryRule::CustomFinal {
                            from: to,
                            to: from,
                            penalty: CUSTOM_PEN,
                        });
                    }
                }
                FuzzyRuleScope::Syllable | FuzzyRuleScope::Auto => {
                    rules.push(ElementaryRule::Syllable {
                        from: from.clone(),
                        to: to.clone(),
                        penalty: CUSTOM_PEN,
                        is_explicit_custom: true,
                    });
                    if cr.bidirectional {
                        rules.push(ElementaryRule::Syllable {
                            from: to,
                            to: from,
                            penalty: CUSTOM_PEN,
                            is_explicit_custom: true,
                        });
                    }
                }
            }
        }

        if rules.is_empty() {
            return Self {
                enabled: true,
                ..Self::default()
            };
        }

        // 1. Precompute 1-hop and 2-hop syllable pre-images for every valid Mandarin target syllable.
        let mut pair_best: HashMap<String, HashMap<String, f64>> = HashMap::with_capacity(640);
        let mut virtual_syllables: HashSet<String> = HashSet::new();
        let syllables = valid_syllables();
        let initials = valid_initials();
        let finals = valid_finals();

        let record_edge = |pair_best: &mut HashMap<String, HashMap<String, f64>>,
                           src: &str,
                           dst: &str,
                           pen: f64| {
            if src == dst {
                return;
            }
            let entry = pair_best
                .entry(src.to_string())
                .or_default()
                .entry(dst.to_string())
                .or_insert(pen);
            if pen < *entry {
                *entry = pen;
            }
        };

        let mut hop1_buf: Vec<(String, f64)> = Vec::with_capacity(16);
        for &target in syllables {
            hop1_buf.clear();
            for r1 in &rules {
                if let Some(pre1) = apply_rule_backward(target, r1) {
                    if pre1 == target {
                        continue;
                    }
                    let pen1 = r1.penalty();
                    record_edge(&mut pair_best, &pre1, target, pen1);
                    if !syllables.contains(pre1.as_str())
                        && ((2..=6).contains(&pre1.len())
                            || (pre1.len() == 1 && r1.is_explicit_custom_syllable()))
                    {
                        virtual_syllables.insert(pre1.clone());
                    }
                    hop1_buf.push((pre1, pen1));
                }
            }

            for (pre1, pen1) in &hop1_buf {
                for r2 in &rules {
                    let pen2 = *pen1 + r2.penalty();
                    if pen2 > MAX_PEN {
                        continue;
                    }
                    if let Some(pre2) = apply_rule_backward(pre1, r2) {
                        if pre2 == target || pre2 == *pre1 {
                            continue;
                        }
                        record_edge(&mut pair_best, &pre2, target, pen2);
                        if !syllables.contains(pre2.as_str()) && (2..=6).contains(&pre2.len()) {
                            let (init, fin) = split_initial_final(&pre2);
                            if !init.is_empty()
                                && !fin.is_empty()
                                && (initials.contains(init) || custom_initials.contains(init))
                                && (finals.contains(fin) || custom_finals.contains(fin))
                            {
                                virtual_syllables.insert(pre2);
                            }
                        }
                    }
                }
            }
        }

        let mut syllable_targets: HashMap<String, Vec<(String, f64)>> =
            HashMap::with_capacity(pair_best.len());
        for (src, dst_map) in pair_best {
            let mut vec: Vec<(String, f64)> = dst_map.into_iter().collect();
            vec.sort_by(|a, b| {
                a.1.partial_cmp(&b.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.0.cmp(&b.0))
            });
            syllable_targets.insert(src, vec);
        }

        // 2. Precompute 1-hop and 2-hop initial expansions for Jianpin & Mixed Jianpin.
        let mut init_edges: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        for r in &rules {
            if let ElementaryRule::Initial { from, to, penalty } = r {
                init_edges
                    .entry(from.clone())
                    .or_default()
                    .push((to.clone(), *penalty));
            }
        }
        // Also add palatal medial-i prefix bridges for Jianpin (`z -> ji`, `c -> qi`, `s -> xi` are covered by `z -> j`, `c -> q`, `s -> x`).
        let mut initial_targets: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        for start_init in init_edges.keys() {
            let mut best: HashMap<String, f64> = HashMap::new();
            if let Some(step1) = init_edges.get(start_init) {
                for (mid, p1) in step1 {
                    if mid != start_init && is_syllable_prefix(mid) {
                        let e = best.entry(mid.clone()).or_insert(*p1);
                        if *p1 < *e {
                            *e = *p1;
                        }
                    }
                    if let Some(step2) = init_edges.get(mid) {
                        for (dst, p2) in step2 {
                            let tot = *p1 + *p2;
                            if tot <= MAX_PEN && dst != start_init && is_syllable_prefix(dst) {
                                let e = best.entry(dst.clone()).or_insert(tot);
                                if tot < *e {
                                    *e = tot;
                                }
                            }
                        }
                    }
                }
            }
            if !best.is_empty() {
                let mut vec: Vec<(String, f64)> = best.into_iter().collect();
                vec.sort_by(|a, b| {
                    a.1.partial_cmp(&b.1)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| a.0.cmp(&b.0))
                });
                initial_targets.insert(start_init.clone(), vec);
            }
        }

        Self {
            enabled: true,
            syllable_targets,
            initial_targets,
            virtual_syllables,
        }
    }

    #[inline]
    pub fn is_virtual_syllable(&self, s: &str) -> bool {
        self.enabled && self.virtual_syllables.contains(s)
    }

    #[inline]
    pub fn fuzzy_targets(&self, syl: &str) -> &[(String, f64)] {
        self.syllable_targets
            .get(syl)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    #[inline]
    pub fn expand_initial(&self, init: &str) -> &[(String, f64)] {
        self.initial_targets
            .get(init)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }
}

/// Cached O(1) lookup for the active `FuzzyPinyinConfig` (`< 50ns` on repeated keystrokes).
pub fn compiled_fuzzy_map(cfg: &FuzzyPinyinConfig) -> Arc<CompiledFuzzyMap> {
    static DISABLED_MAP: OnceLock<Arc<CompiledFuzzyMap>> = OnceLock::new();
    static CACHE: OnceLock<RwLock<Option<(FuzzyPinyinConfig, Arc<CompiledFuzzyMap>)>>> =
        OnceLock::new();

    if !cfg.enabled {
        return Arc::clone(DISABLED_MAP.get_or_init(|| Arc::new(CompiledFuzzyMap::default())));
    }

    let lock = CACHE.get_or_init(|| RwLock::new(None));
    if let Ok(guard) = lock.read() {
        if let Some((ref cached_cfg, ref compiled)) = *guard {
            if cached_cfg == cfg {
                return Arc::clone(compiled);
            }
        }
    }

    let compiled = Arc::new(CompiledFuzzyMap::compile(cfg));
    if let Ok(mut guard) = lock.write() {
        *guard = Some((cfg.clone(), Arc::clone(&compiled)));
    }
    compiled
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
    segment_pinyin_impl(raw, None, max_paths)
}

/// Segment an input string with active fuzzy virtual syllables (e.g. `"suaige" -> ["suai", "ge"]`,
/// `"fongkuang" -> ["fong", "kuang"]`, `"lenlei" -> ["len", "lei"]`, `"laopuo" -> ["lao", "puo"]`,
/// `"beijign" -> ["bei", "jign"]`) without regressing standard Pinyin segmentation.
pub fn segment_pinyin_with_fuzzy(
    raw: &str,
    fuzzy: &FuzzyPinyinConfig,
    max_paths: usize,
) -> Vec<Vec<String>> {
    if !fuzzy.enabled {
        return segment_pinyin(raw, max_paths);
    }
    let compiled = compiled_fuzzy_map(fuzzy);
    if compiled.virtual_syllables.is_empty() {
        return segment_pinyin(raw, max_paths);
    }
    segment_pinyin_impl(raw, Some(&compiled), max_paths)
}

fn segment_pinyin_impl(
    raw: &str,
    compiled_opt: Option<&CompiledFuzzyMap>,
    max_paths: usize,
) -> Vec<Vec<String>> {
    let cleaned = raw.trim().to_ascii_lowercase();
    if cleaned.is_empty() {
        return Vec::new();
    }

    // Split on explicit apostrophe delimiters first (`xi'an` -> ["xi", "an"])
    if cleaned.contains('\'') {
        let parts: Vec<&str> = cleaned.split('\'').filter(|p| !p.is_empty()).collect();
        let mut combined: Vec<Vec<String>> = vec![Vec::new()];
        for part in parts {
            let sub_paths = segment_continuous(part, compiled_opt, 3);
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

    segment_continuous(&cleaned, compiled_opt, max_paths)
}

fn segment_continuous(
    s: &str,
    compiled_opt: Option<&CompiledFuzzyMap>,
    max_paths: usize,
) -> Vec<Vec<String>> {
    let n = s.len();
    let bytes = s.as_bytes();
    if !bytes.iter().all(|b| b.is_ascii_alphabetic()) {
        return Vec::new();
    }

    // Build DAG edges: for each position i, find all valid full syllables, virtual fuzzy syllables, or initials/prefixes.
    let mut edges: Vec<Vec<(usize, String, i32)>> = vec![Vec::new(); n];
    let syllables = valid_syllables();
    let initials = valid_initials();

    for i in 0..n {
        let max_len = (n - i).min(6);
        let mut has_full = false;
        let mut max_standard_full_len = 0usize;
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
                if len > max_standard_full_len {
                    max_standard_full_len = len;
                }
            }
        }
        // Virtual fuzzy syllables (when NOT already in `valid_syllables()`) with slightly higher edge cost
        if let Some(compiled) = compiled_opt {
            for len in (1..=max_len).rev() {
                let slice = &s[i..i + len];
                if !syllables.contains(slice) && compiled.is_virtual_syllable(slice) {
                    let has_standard_full_ge_len = max_standard_full_len >= len;
                    let cost = 13 - (len as i32).min(4)
                        + if has_standard_full_ge_len { 3 } else { 0 }
                        + if i > 0 && len == 1 { 5 } else { 0 };
                    edges[i].push((i + len, slice.to_string(), cost));
                }
            }
        }
        // Support initialisms (zh/ch/sh or single consonant, plus custom initial rules)
        for len in [2usize, 1usize] {
            if i + len <= n {
                let slice = &s[i..i + len];
                let is_init = initials.contains(slice)
                    || compiled_opt
                        .map(|c| c.initial_targets.contains_key(slice))
                        .unwrap_or(false);
                if is_init
                    && !syllables.contains(slice)
                    && !compiled_opt
                        .map(|c| c.is_virtual_syllable(slice))
                        .unwrap_or(false)
                {
                    let cost = if has_full { 18 } else { 14 };
                    edges[i].push((i + len, slice.to_string(), cost));
                }
            }
        }
        // Support incomplete trailing prefix at the end of input (e.g. "zhongg")
        if edges[i].is_empty() || i + 1 == n || n - i <= 5 {
            let tail = &s[i..n];
            if !syllables.contains(tail)
                && !initials.contains(tail)
                && !compiled_opt
                    .map(|c| c.is_virtual_syllable(tail))
                    .unwrap_or(false)
                && is_syllable_prefix(tail)
            {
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
    let max_expansions = (n * 18).max(320);
    while !frontier.is_empty() && results.len() < max_paths && expansions < max_expansions {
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

/// Expand a single syllable (or initial) under enabled fuzzy Pinyin rules using the cached O(1) `CompiledFuzzyMap`.
/// Returns `(variant, penalty)` where penalty=0.0 for the original syllable.
pub fn expand_fuzzy_syllable(syl: &str, cfg: &FuzzyPinyinConfig) -> Vec<(String, f64)> {
    let mut results: Vec<(String, f64)> = vec![(syl.to_string(), 0.0)];
    if !cfg.enabled || syl.is_empty() {
        return results;
    }

    let compiled = compiled_fuzzy_map(cfg);
    let targets = compiled.fuzzy_targets(syl);
    if !targets.is_empty() {
        results.reserve(targets.len());
        results.extend_from_slice(targets);
        return results;
    }

    for (init_target, pen) in compiled.expand_initial(syl) {
        if valid_initials().contains(init_target.as_str()) || is_valid_syllable(init_target) {
            results.push((init_target.clone(), *pen));
        }
    }
    results
}

/// Parse batch lines / comma-separated custom fuzzy Pinyin rules into `Vec<FuzzyCustomRule>`.
/// Supports:
/// - Unidirectional: `fong->feng`, `fong=>feng`, `z>zh`, `fong→feng`
/// - Bidirectional: `wang=huang`, `wang<->huang`, `wang<=>huang`, `wang↔huang`
/// - Scope anchors: `^k>q` (`Initial`), `uan$>an` (`Final`), `^fong$>feng` (`Syllable`)
/// - Rime speller algebra: `- derive/^g/k/`, `- derive/uan$/an/`, `- derive/^hu$/fu/`
/// - Trailing `# note` or `// note` comments
pub fn parse_custom_fuzzy_rules_text(text: &str) -> Vec<FuzzyCustomRule> {
    let mut out: Vec<FuzzyCustomRule> = Vec::new();
    let mut seen: HashSet<(String, String, bool, FuzzyRuleScope)> = HashSet::new();

    for raw_line in text.lines() {
        let trimmed_line = raw_line.trim();
        if trimmed_line.is_empty() {
            continue;
        }

        // Extract trailing `# ...` or `// ...` comment
        let hash_pos = trimmed_line.find('#');
        let slash_pos = trimmed_line.find("//");
        let (code_part, line_note) = match (hash_pos, slash_pos) {
            (Some(h), Some(s)) if h <= s => (
                trimmed_line[..h].trim(),
                trimmed_line[h + 1..].trim().to_string(),
            ),
            (Some(_), Some(s)) => (
                trimmed_line[..s].trim(),
                trimmed_line[s + 2..].trim().to_string(),
            ),
            (Some(h), None) => (
                trimmed_line[..h].trim(),
                trimmed_line[h + 1..].trim().to_string(),
            ),
            (None, Some(s)) => (
                trimmed_line[..s].trim(),
                trimmed_line[s + 2..].trim().to_string(),
            ),
            (None, None) => (trimmed_line, String::new()),
        };

        if code_part.is_empty() {
            continue;
        }

        for chunk in code_part.split([',', ';']) {
            let mut item = chunk.trim();
            if item.is_empty() {
                continue;
            }
            // Strip optional YAML list bullet `- ` or `* `
            if let Some(rest) = item.strip_prefix('-').or_else(|| item.strip_prefix('*')) {
                // Only treat `-` as list bullet when not part of `->`
                if !item.starts_with("->") {
                    item = rest.trim();
                }
            }
            // Strip optional surrounding quotes (`'derive/^g/k/'` or `"fong->feng"`)
            if (item.starts_with('"') && item.ends_with('"') && item.len() >= 2)
                || (item.starts_with('\'') && item.ends_with('\'') && item.len() >= 2)
            {
                item = item[1..item.len() - 1].trim();
            }
            if item.is_empty() {
                continue;
            }

            let parsed_pair: Option<(&str, &str, bool)> =
                if let Some(rest) = item
                    .strip_prefix("derive/")
                    .or_else(|| item.strip_prefix("xform/"))
                    .or_else(|| item.strip_prefix("abbrev/"))
                {
                    let parts: Vec<&str> = rest.split('/').collect();
                    if parts.len() >= 2 {
                        Some((parts[0].trim(), parts[1].trim(), false))
                    } else {
                        None
                    }
                } else {
                    parse_operator_pair(item)
                };

            let Some((lhs_raw, rhs_raw, bidirectional)) = parsed_pair else {
                continue;
            };

            let has_caret = lhs_raw.starts_with('^') || rhs_raw.starts_with('^');
            let has_dollar = lhs_raw.ends_with('$') || rhs_raw.ends_with('$');
            let scope = match (has_caret, has_dollar) {
                (true, true) => FuzzyRuleScope::Syllable,
                (true, false) => FuzzyRuleScope::Initial,
                (false, true) => FuzzyRuleScope::Final,
                (false, false) => FuzzyRuleScope::Auto,
            };

            let lhs_clean = lhs_raw.trim_matches(|c| c == '^' || c == '$').trim();
            let rhs_clean = rhs_raw.trim_matches(|c| c == '^' || c == '$').trim();
            let (Some(from), Some(to)) = (
                normalize_fuzzy_token(lhs_clean),
                normalize_fuzzy_token(rhs_clean),
            ) else {
                continue;
            };
            if from == to {
                continue;
            }

            if !seen.insert((from.clone(), to.clone(), bidirectional, scope)) {
                continue;
            }

            let idx = out.len() + 1;
            out.push(FuzzyCustomRule {
                id: format!("custom_{}_{}_{}", idx, from, to),
                from,
                to,
                bidirectional,
                scope,
                enabled: true,
                note: line_note.clone(),
            });
        }
    }

    out
}

fn parse_operator_pair(item: &str) -> Option<(&str, &str, bool)> {
    for (op, bidir, swap) in [
        ("<->", true, false),
        ("<=>", true, false),
        ("↔", true, false),
        ("->", false, false),
        ("=>", false, false),
        ("→", false, false),
        ("<-", false, true),
        ("←", false, true),
        ("==", true, false),
        ("=", true, false),
        (">", false, false),
        ("<", false, true),
    ] {
        if let Some(pos) = item.find(op) {
            let lhs = item[..pos].trim();
            let rhs = item[pos + op.len()..].trim();
            if !lhs.is_empty() && !rhs.is_empty() {
                return if swap {
                    Some((rhs, lhs, bidir))
                } else {
                    Some((lhs, rhs, bidir))
                };
            }
        }
    }
    None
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

    fn empty_fuzzy_config() -> FuzzyPinyinConfig {
        FuzzyPinyinConfig {
            enabled: true,
            z_zh: false,
            c_ch: false,
            s_sh: false,
            l_n: false,
            f_h: false,
            r_l: false,
            r_y: false,
            g_k: false,
            b_p: false,
            d_t: false,
            j_z: false,
            q_c: false,
            x_s: false,
            an_ang: false,
            en_eng: false,
            in_ing: false,
            ian_iang: false,
            uan_uang: false,
            eng_ong: false,
            un_ong: false,
            in_en: false,
            uo_o: false,
            ai_ei: false,
            ao_ou: false,
            iong_un: false,
            wang_huang: false,
            fei_hui: false,
            fu_hu: false,
            fen_hun: false,
            fa_hua: false,
            feng_hong: false,
            custom_rules: Vec::new(),
        }
    }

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

    #[test]
    fn all_31_builtin_phonological_rules_and_no_doubled_artifacts() {
        // 1. f_h: f<->h, f<->hu, fei<->hui, fen<->hun, feng<->hong
        let mut cfg = empty_fuzzy_config();
        cfg.f_h = true;
        let m = compiled_fuzzy_map(&cfg);
        for (src, dst) in [
            ("fa", "ha"),
            ("fa", "hua"),
            ("hua", "fa"),
            ("fan", "han"),
            ("fan", "huan"),
            ("fang", "huang"),
            ("fei", "hei"),
            ("fei", "hui"),
            ("hui", "fei"),
            ("fen", "hun"),
            ("hun", "fen"),
            ("fo", "huo"),
            ("huo", "fo"),
            ("feng", "hong"),
            ("hong", "feng"),
            ("fu", "hu"),
        ] {
            assert!(
                m.fuzzy_targets(src).iter().any(|(t, _)| t == dst),
                "f_h expected {} -> {}, got {:?}",
                src,
                dst,
                m.fuzzy_targets(src)
            );
        }
        assert!(!m.virtual_syllables.contains("huu"));

        // 2. r_y: r<->y and ren<->yin, reng<->ying
        let mut cfg = empty_fuzzy_config();
        cfg.r_y = true;
        let m = compiled_fuzzy_map(&cfg);
        for (a, b) in [
            ("ri", "yi"),
            ("ran", "yan"),
            ("rang", "yang"),
            ("rao", "yao"),
            ("re", "ye"),
            ("rong", "yong"),
            ("rou", "you"),
            ("ru", "yu"),
            ("ruan", "yuan"),
            ("run", "yun"),
            ("ren", "yin"),
            ("reng", "ying"),
        ] {
            assert!(m.fuzzy_targets(a).iter().any(|(t, _)| t == b));
            assert!(m.fuzzy_targets(b).iter().any(|(t, _)| t == a));
        }

        // 3. j_z, q_c, x_s including medial-i bridges and virtual siang->xiang
        let mut cfg = empty_fuzzy_config();
        cfg.j_z = true;
        cfg.q_c = true;
        cfg.x_s = true;
        let m = compiled_fuzzy_map(&cfg);
        for (a, b) in [
            ("ji", "zi"),
            ("ju", "zu"),
            ("jia", "za"),
            ("jian", "zan"),
            ("jiang", "zang"),
            ("jiao", "zao"),
            ("jie", "ze"),
            ("jin", "zen"),
            ("jing", "zeng"),
            ("jiu", "zou"),
            ("qi", "ci"),
            ("qu", "cu"),
            ("qia", "ca"),
            ("qian", "can"),
            ("qiang", "cang"),
            ("qiao", "cao"),
            ("qie", "ce"),
            ("qin", "cen"),
            ("qing", "ceng"),
            ("qiu", "cou"),
            ("xi", "si"),
            ("xu", "su"),
            ("xuan", "suan"),
            ("xun", "sun"),
            ("xia", "sa"),
            ("xian", "san"),
            ("xiang", "sang"),
            ("xiao", "sao"),
            ("xie", "se"),
            ("xin", "sen"),
            ("xing", "seng"),
            ("xiu", "sou"),
        ] {
            assert!(
                m.fuzzy_targets(a).iter().any(|(t, _)| t == b),
                "expected {} <-> {}",
                a,
                b
            );
            assert!(
                m.fuzzy_targets(b).iter().any(|(t, _)| t == a),
                "expected {} <-> {}",
                b,
                a
            );
        }
        assert!(m.is_virtual_syllable("siang"));
        assert!(m.fuzzy_targets("siang").iter().any(|(t, _)| t == "xiang"));
        assert!(!m.virtual_syllables.contains("jhong"));
        assert!(!m.virtual_syllables.contains("qhong"));
        assert!(!m.virtual_syllables.contains("xhong"));

        // 4. g_k, b_p, d_t, r_l
        let mut cfg = empty_fuzzy_config();
        cfg.g_k = true;
        cfg.b_p = true;
        cfg.d_t = true;
        cfg.r_l = true;
        let m = compiled_fuzzy_map(&cfg);
        assert!(m.fuzzy_targets("gao").iter().any(|(t, _)| t == "kao"));
        assert!(m.fuzzy_targets("bao").iter().any(|(t, _)| t == "pao"));
        assert!(m.fuzzy_targets("dao").iter().any(|(t, _)| t == "tao"));
        assert!(m.is_virtual_syllable("len"));
        assert!(m.fuzzy_targets("len").iter().any(|(t, _)| t == "ren"));

        // 5. eng_ong, un_ong, in_en, uo_o, ai_ei, ao_ou, iong_un, ian_iang, uan_uang
        let mut cfg = empty_fuzzy_config();
        cfg.eng_ong = true;
        cfg.un_ong = true;
        cfg.in_en = true;
        cfg.uo_o = true;
        cfg.ai_ei = true;
        cfg.ao_ou = true;
        cfg.iong_un = true;
        cfg.ian_iang = true;
        cfg.uan_uang = true;
        let m = compiled_fuzzy_map(&cfg);
        for (src, dst) in [
            ("fong", "feng"),
            ("mong", "meng"),
            ("pong", "peng"),
            ("bong", "beng"),
            ("deng", "dong"),
            ("weng", "weng"), // skip self
            ("ong", "weng"),
            ("dun", "dong"),
            ("lun", "long"),
            ("min", "men"),
            ("bin", "ben"),
            ("puo", "po"),
            ("muo", "mo"),
            ("buo", "bo"),
            ("fuo", "fo"),
            ("go", "guo"),
            ("do", "duo"),
            ("to", "tuo"),
            ("no", "nuo"),
            ("lo", "luo"),
            ("ko", "kuo"),
            ("ho", "huo"),
            ("zo", "zuo"),
            ("co", "cuo"),
            ("so", "suo"),
            ("zho", "zhuo"),
            ("cho", "chuo"),
            ("sho", "shuo"),
            ("ro", "ruo"),
            ("wo", "o"),
            ("o", "wo"),
            ("bai", "bei"),
            ("gao", "gou"),
            ("jiong", "jun"),
            ("qiong", "qun"),
            ("xiong", "xun"),
            ("yong", "yun"),
            ("jian", "jiang"),
            ("guan", "guang"),
        ] {
            if src == dst {
                continue;
            }
            assert!(
                m.fuzzy_targets(src).iter().any(|(t, _)| t == dst),
                "expected {} -> {}, got {:?}",
                src,
                dst,
                m.fuzzy_targets(src)
            );
        }
        assert!(!m.virtual_syllables.contains("hauo"));

        // 6. 6 Dialect Syllable Pairs
        let mut cfg = empty_fuzzy_config();
        cfg.wang_huang = true;
        cfg.fei_hui = true;
        cfg.fu_hu = true;
        cfg.fen_hun = true;
        cfg.fa_hua = true;
        cfg.feng_hong = true;
        let m = compiled_fuzzy_map(&cfg);
        for (a, b) in [
            ("wang", "huang"),
            ("fei", "hui"),
            ("fu", "hu"),
            ("fen", "hun"),
            ("fa", "hua"),
            ("feng", "hong"),
        ] {
            assert!(m.fuzzy_targets(a).iter().any(|(t, _)| t == b));
            assert!(m.fuzzy_targets(b).iter().any(|(t, _)| t == a));
        }
    }

    #[test]
    fn custom_rules_auto_scope_unidirectional_and_no_overlap_doubling() {
        let mut cfg = empty_fuzzy_config();
        cfg.z_zh = true;
        cfg.custom_rules = parse_custom_fuzzy_rules_text(
            "fong->feng # unidirectional syllable\n\
             k>q // unidirectional initial\n\
             ign->ing\n\
             uan<->an\n\
             iang<->ang",
        );
        let m = compiled_fuzzy_map(&cfg);

        // Unidirectional `fong -> feng`: typing fong matches feng, typing feng does NOT match fong
        assert_eq!(m.fuzzy_targets("fong"), &[("feng".to_string(), 0.50)]);
        assert!(!m.fuzzy_targets("feng").iter().any(|(t, _)| t == "fong"));

        // Unidirectional `k -> q`: ki -> qi, but qi does NOT map to ki/ka
        assert!(m.is_virtual_syllable("ki"));
        assert!(m.fuzzy_targets("ki").iter().any(|(t, p)| t == "qi" && (*p - 0.50).abs() < 1e-6));
        assert!(m.fuzzy_targets("kan").iter().any(|(t, _)| t == "qian") == false); // kan -> qan (not valid)
        assert!(m.fuzzy_targets("ku").iter().any(|(t, _)| t == "qu"));
        assert!(!m.fuzzy_targets("qu").iter().any(|(t, _)| t == "ku"));

        // Custom final `ign -> ing`: jign -> jing
        assert!(m.is_virtual_syllable("jign"));
        assert!(m.fuzzy_targets("jign").iter().any(|(t, _)| t == "jing"));

        // Zero bogus doubled-letter artifacts from overlapping prefixes/suffixes
        assert!(!m.virtual_syllables.contains("zhhong"));
        assert!(!m.virtual_syllables.contains("guuan"));
        assert!(!m.virtual_syllables.contains("liiang"));

        // Virtual syllable segmentation
        let mut seg_cfg = FuzzyPinyinConfig::default();
        seg_cfg.r_l = true;
        seg_cfg.eng_ong = true;
        seg_cfg.uo_o = true;
        seg_cfg.custom_rules = parse_custom_fuzzy_rules_text("ign->ing");
        assert_eq!(
            segment_pinyin_with_fuzzy("suaige", &seg_cfg, 4)[0],
            vec!["suai".to_string(), "ge".to_string()]
        );
        assert_eq!(
            segment_pinyin_with_fuzzy("fongkuang", &seg_cfg, 4)[0],
            vec!["fong".to_string(), "kuang".to_string()]
        );
        assert_eq!(
            segment_pinyin_with_fuzzy("lenlei", &seg_cfg, 4)[0],
            vec!["len".to_string(), "lei".to_string()]
        );
        assert_eq!(
            segment_pinyin_with_fuzzy("laopuo", &seg_cfg, 4)[0],
            vec!["lao".to_string(), "puo".to_string()]
        );
        assert_eq!(
            segment_pinyin_with_fuzzy("beijign", &seg_cfg, 4)[0],
            vec!["bei".to_string(), "jign".to_string()]
        );
    }

    #[test]
    fn batch_parser_supports_arrows_anchors_rime_derive_and_comments() {
        let input = "\
            # Comment line\n\
            fong->feng, z>zh # comma batch\n\
            wang=huang; fei<->hui // semicolon batch\n\
            ^k>q\n\
            ign$>ing\n\
            ^fong$>feng\n\
            - derive/^g/k/\n\
            - derive/uan$/an/\n\
            - derive/^hu$/fu/\n\
            lü=lu\
        ";
        let rules = parse_custom_fuzzy_rules_text(input);
        assert_eq!(rules.len(), 11);

        assert_eq!(rules[0].from, "fong");
        assert_eq!(rules[0].to, "feng");
        assert!(!rules[0].bidirectional);
        assert_eq!(rules[0].scope, FuzzyRuleScope::Auto);
        assert_eq!(rules[0].note, "comma batch");

        assert_eq!(rules[1].from, "z");
        assert_eq!(rules[1].to, "zh");
        assert!(!rules[1].bidirectional);

        assert_eq!(rules[2].from, "wang");
        assert_eq!(rules[2].to, "huang");
        assert!(rules[2].bidirectional);
        assert_eq!(rules[2].note, "semicolon batch");

        assert!(rules[3].bidirectional);
        assert_eq!(rules[4].scope, FuzzyRuleScope::Initial);
        assert_eq!(rules[5].from, "ign");
        assert_eq!(rules[5].to, "ing");
        assert_eq!(rules[5].scope, FuzzyRuleScope::Final);
        assert_eq!(rules[6].scope, FuzzyRuleScope::Syllable);

        // Rime derive rules
        assert_eq!(rules[7].from, "g");
        assert_eq!(rules[7].to, "k");
        assert_eq!(rules[7].scope, FuzzyRuleScope::Initial);
        assert!(!rules[7].bidirectional);

        assert_eq!(rules[8].from, "uan");
        assert_eq!(rules[8].to, "an");
        assert_eq!(rules[8].scope, FuzzyRuleScope::Final);

        assert_eq!(rules[9].from, "hu");
        assert_eq!(rules[9].to, "fu");
        assert_eq!(rules[9].scope, FuzzyRuleScope::Syllable);

        // ü -> v normalization
        assert_eq!(rules[10].from, "lv");
        assert_eq!(rules[10].to, "lu");
        assert!(rules[10].bidirectional);
    }

    #[test]
    fn compiled_fuzzy_cache_reuses_same_arc_in_o1() {
        let cfg = FuzzyPinyinConfig::default();
        let a1 = compiled_fuzzy_map(&cfg);
        let a2 = compiled_fuzzy_map(&cfg);
        assert!(Arc::ptr_eq(&a1, &a2));
    }
}
