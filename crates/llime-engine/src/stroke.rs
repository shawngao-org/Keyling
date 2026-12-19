use std::collections::HashMap;

pub const BUILTIN_STROKES_TSV: &str = include_str!("../../../data/strokes.tsv");

/// Curated radical-split (拆字) table for `u`-mode (e.g. `uhuohuohuo` -> 焱, `uriyue` -> 明, `ubuyao` -> 嫑).
const RADICAL_SPLITS: &[(&str, &[&str])] = &[
    // Triple / Quadruple stacked characters (品字结构 / 叠字)
    ("huohuohuo", &["焱"]),
    ("huohuo", &["炎", "焱"]),
    ("mumumu", &["森"]),
    ("mumu", &["林", "森"]),
    ("jinjinjin", &["鑫"]),
    ("jinjin", &["鑫"]),
    ("shuishuishui", &["淼"]),
    ("shuishui", &["沝", "淼"]),
    ("tututu", &["垚"]),
    ("tutu", &["圭", "垚"]),
    ("shishishi", &["磊"]),
    ("renrenren", &["众", "衆"]),
    ("renren", &["从", "众"]),
    ("koukoukou", &["品"]),
    ("koukou", &["吕", "回", "品"]),
    ("ririri", &["晶"]),
    ("riri", &["昌", "晶"]),
    ("yueyue", &["朋"]),
    ("niuniuniu", &["犇"]),
    ("mamama", &["骉"]),
    ("yuyuyu", &["鱻"]),
    ("longlonglong", &["龘"]),
    ("longlong", &["龖", "龘"]),
    ("quanquantquan", &["猋"]),
    ("quanquanquan", &["猋"]),
    ("yangyangyang", &["羴"]),
    ("chongchongchong", &["蟲"]),
    ("lilili", &["劦"]),
    ("zhizhizhi", &["矗"]),
    ("shoushoushou", &["掱"]),
    ("baibaibai", &["皛"]),
    ("nvnvnv", &["姦"]),
    ("xinxxin", &["惢"]),
    ("xinxinxin", &["惢"]),
    ("youyouyou", &["叒"]),
    ("youyou", &["双", "叒"]),
    ("zhuzhu", &["竹"]),
    ("xixi", &["囍"]),
    ("jiji", &["喆"]),
    ("chichi", &["赫"]),
    ("doudou", &["敨"]),
    ("checheche", &["轟"]),
    ("maomaomao", &["毳"]),
    ("erere", &["聶"]),
    ("ererer", &["聶"]),
    ("genggen", &["屾"]),
    ("shanshan", &["屾"]),
    ("yuyu", &["羽", "双"]),
    ("xixi", &["囍"]),
    ("dada", &["夶"]),
    ("wangwang", &["玨"]),
    ("daodao", &["刕"]),
    ("tian", &["田"]),
    ("tiantian", &["畕"]),

    // Classic two-part compound splits (二合拆字)
    ("riyue", &["明"]),
    ("yueri", &["明"]),
    ("yuyang", &["鲜"]),
    ("nvzi", &["好"]),
    ("renmu", &["休"]),
    ("shoumu", &["看"]),
    ("buyao", &["嫑"]),
    ("buyong", &["甭"]),
    ("buzheng", &["歪"]),
    ("buhao", &["孬"]),
    ("xiaotu", &["尘"]),
    ("xiaoda", &["尖"]),
    ("shangxia", &["卡"]),
    ("shangshui", &["氼"]),
    ("renshui", &["氼"]),
    ("hehuo", &["秋"]),
    ("nvma", &["妈"]),
    ("kouda", &["因"]),
    ("daokou", &["叨"]),
    ("mukou", &["杏", "呆", "困"]),
    ("koumu", &["呆", "困", "杏"]),
    ("riqing", &["晴"]),
    ("shuiqing", &["清"]),
    ("xinqing", &["情"]),
    ("yanqing", &["请"]),
    ("yanzhe", &["诸"]),
    ("gongli", &["功"]),
    ("shikou", &["古", "叶"]),
    ("koushi", &["叶", "古"]),
    ("baishui", &["泉"]),
    ("baiwang", &["皇"]),
    ("wangbai", &["皇"]),
    ("yubai", &["皇"]),
    ("renyan", &["信"]),
    ("renwang", &["任", "全"]),
    ("renyi", &["大", "太"]),
    ("shanzhong", &["崇"]),
    ("shanshi", &["岩"]),
    ("shandao", &["岛"]),
    ("shanfeng", &["峰"]),
    ("tianli", &["男"]),
    ("muxin", &["想", "杺"]),
    ("lixi", &["恏"]),
    ("xinyi", &["意"]),
    ("yinxin", &["意"]),
    ("menkou", &["问"]),
    ("menri", &["间"]),
    ("menyue", &["闲"]),
    ("menmu", &["闲"]),
    ("mener", &["闻"]),
    ("menma", &["闯"]),
    ("menren", &["闪"]),
    ("menxin", &["闷"]),
    ("menhuo", &["焖"]),
    ("menkou", &["问"]),
    ("bingma", &["冯"]),
    ("shuitu", &["尘", "洼"]),
    ("shuitian", &["泊"]),
    ("shuimuyi", &["沐"]),
    ("shuimu", &["沐"]),
    ("shuiyou", &["汉"]),
    ("shuihuo", &["灭", "淡"]),
    ("yihuo", &["灭"]),
    ("baogai", &["宀"]),
    ("mazi", &["字"]),
    ("baizi", &["字"]),
    ("yuzhi", &["玌"]),
    ("caohua", &["花"]),
    ("zhuma", &["笃"]),
    ("longtian", &["龚"]),
    ("longgong", &["龚"]),
    ("longtian", &["龑"]),
    ("longtian", &["龑"]),
    ("yulong", &["珑"]),
    ("renmen", &["们"]),
    ("renshe", &["舍"]),
    ("niukou", &["告"]),
    ("yangda", &["美"]),
    ("erda", &["耷"]),
    ("zhuyi", &["竺"]),
    ("huzi", &["虓"]),
    ("baigui", &["魄"]),
    ("shuangxi", &["囍"]),
    ("guizhi", &["魅"]),
    ("yuyan", &["语"]),
    ("shiyue", &["朝"]),
    ("shizhi", &["直"]),
    ("zhongxin", &["忠"]),
    ("yixin", &["忆"]),
    ("tuye", &["地"]),
    ("nvye", &["她"]),
    ("renye", &["他"]),
    ("koushu", &["喊"]),
    ("muzi", &["李"]),
    ("muyang", &["杨"]),
    ("muji", &["机"]),
    ("muhuo", &["杰"]),
    ("huomu", &["焚"]),
    ("baishao", &["的"]),
];

#[derive(Debug, Clone)]
pub struct StrokeLexicon {
    /// Sorted by `(stroke_code, char)` for O(log N) prefix search.
    entries: Vec<(String, String)>,
}

impl Default for StrokeLexicon {
    fn default() -> Self {
        Self::new()
    }
}

impl StrokeLexicon {
    pub fn new() -> Self {
        let mut entries: Vec<(String, String)> = Vec::with_capacity(9600);
        // Always include the 5 canonical basic stroke characters themselves
        for (ch, code) in [
            ("一", "h"),
            ("丨", "s"),
            ("丿", "p"),
            ("丶", "n"),
            ("乙", "z"),
        ] {
            entries.push((code.to_string(), ch.to_string()));
        }

        for line in BUILTIN_STROKES_TSV.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((ch, code)) = trimmed.split_once('\t') {
                if !ch.is_empty() && !code.is_empty() && !(ch == "一" && code == "h") && !(ch == "乙" && code == "z") {
                    entries.push((code.to_string(), ch.to_string()));
                }
            }
        }
        entries.sort_unstable();
        entries.dedup();
        Self { entries }
    }

    /// Normalize a stroke string (`d` is accepted as an alias for `n` = 点/捺).
    pub fn normalize_stroke_code(raw: &str) -> Option<String> {
        if raw.is_empty() {
            return None;
        }
        let mut out = String::with_capacity(raw.len());
        for ch in raw.chars() {
            match ch.to_ascii_lowercase() {
                'h' => out.push('h'),
                's' => out.push('s'),
                'p' => out.push('p'),
                'n' | 'd' => out.push('n'),
                'z' => out.push('z'),
                _ => return None,
            }
        }
        Some(out)
    }

    /// Format a `u`-mode preedit for clean visual display:
    /// - `"u"` -> `"u (h一 s丨 p丿 n丶 z乙)"`
    /// - `"uhspn"` -> `"u 一丨丿丶"`
    /// - `"uhuohuohuo"` -> `"u huohuohuo"`
    pub fn format_display_preedit(raw_preedit: &str) -> String {
        let body = raw_preedit.strip_prefix('u').unwrap_or(raw_preedit);
        if body.is_empty() {
            return "u (h一 s丨 p丿 n丶 z乙)".to_string();
        }
        if let Some(norm) = Self::normalize_stroke_code(body) {
            let glyphs: String = norm
                .chars()
                .map(|c| match c {
                    'h' => '一',
                    's' => '丨',
                    'p' => '丿',
                    'n' => '丶',
                    'z' => '乙',
                    _ => c,
                })
                .collect();
            return format!("u {}", glyphs);
        }
        format!("u {}", body)
    }

    /// Query `u`-mode candidates (supports both stroke order `h/s/p/n/d/z` AND radical-split `u`+pinyin).
    /// Returns `(char_text, score)` sorted by relevance & corpus frequency.
    pub fn query(
        &self,
        raw_preedit: &str,
        word_freq: &HashMap<String, u32>,
        limit: usize,
    ) -> Vec<(String, f64)> {
        let body = raw_preedit
            .strip_prefix('u')
            .unwrap_or("")
            .to_ascii_lowercase();

        if body.is_empty() {
            return vec![
                ("一".to_string(), 40.0),
                ("丨".to_string(), 39.0),
                ("丿".to_string(), 38.0),
                ("丶".to_string(), 37.0),
                ("乙".to_string(), 36.0),
            ];
        }

        let mut scored: HashMap<String, f64> = HashMap::new();

        // 1. Radical-split lookup (exact & prefix) — e.g. `uhuohuohuo` -> 焱, `uriyue` -> 明, `ubuyao` -> 嫑
        for &(key, chars) in RADICAL_SPLITS {
            if key == body {
                for (i, &ch) in chars.iter().enumerate() {
                    let s = 48.0 - (i as f64) * 0.5;
                    scored
                        .entry(ch.to_string())
                        .and_modify(|v| *v = v.max(s))
                        .or_insert(s);
                }
            } else if body.len() >= 2 && key.starts_with(body.as_str()) {
                let extra = (key.len() - body.len()) as f64;
                for (i, &ch) in chars.iter().enumerate() {
                    let s = 34.0 - extra * 0.6 - (i as f64) * 0.4;
                    scored
                        .entry(ch.to_string())
                        .and_modify(|v| *v = v.max(s))
                        .or_insert(s);
                }
            }
        }

        // 2. Five-stroke prefix & exact lookup via binary search on 9,500+ MIT stroke table
        if let Some(norm) = Self::normalize_stroke_code(&body) {
            let start = self
                .entries
                .partition_point(|(code, _)| code.as_str() < norm.as_str());
            let mut scanned = 0usize;
            for (code, ch) in &self.entries[start..] {
                if !code.starts_with(norm.as_str()) {
                    break;
                }
                scanned += 1;
                let extra_strokes = (code.len() - norm.len()) as f64;
                let freq = word_freq.get(ch).copied().unwrap_or(10) as f64;
                let freq_boost = (freq + 1.0).ln() * 0.65;
                let exact_bonus = if extra_strokes == 0.0 { 12.0 } else { 0.0 };
                let s = 26.0 + exact_bonus + freq_boost - extra_strokes * 1.1;
                scored
                    .entry(ch.clone())
                    .and_modify(|v| *v = v.max(s))
                    .or_insert(s);
                if scanned >= 2000 {
                    break;
                }
            }
        }

        let mut list: Vec<(String, f64)> = scored.into_iter().collect();
        list.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        list.truncate(limit);
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_order_and_radical_split_work() {
        let lex = StrokeLexicon::new();
        let mut freq = HashMap::new();
        freq.insert("木".to_string(), 100_000);
        freq.insert("火".to_string(), 100_000);
        freq.insert("中".to_string(), 500_000);
        freq.insert("五".to_string(), 200_000);

        let mu = lex.query("uhspn", &freq, 10);
        assert_eq!(mu[0].0, "木");

        let huo = lex.query("unppn", &freq, 10);
        assert_eq!(huo[0].0, "火");
        // `d` alias for `n` (点/捺)
        let huo_d = lex.query("udppd", &freq, 10);
        assert_eq!(huo_d[0].0, "火");

        let zhong = lex.query("uszhs", &freq, 10);
        assert_eq!(zhong[0].0, "中");

        let yan = lex.query("uhuohuohuo", &freq, 10);
        assert_eq!(yan[0].0, "焱");

        let ming = lex.query("uriyue", &freq, 10);
        assert_eq!(ming[0].0, "明");

        assert_eq!(StrokeLexicon::format_display_preedit("uhspn"), "u 一丨丿丶");
    }
}
