#!/usr/bin/env python3
"""
Compile Keyling's extended Simplified Chinese lexicon (`data/zh_lexicon_ext.tsv.gz`)
and statistical word-level Bigram Language Model (`data/zh_bigrams.tsv.gz`) from
permissively licensed open-source corpora:

1. `mozillazg/pinyin-data` (MIT License) — 8,105 General Standard Simplified Chinese Characters & polyphones
2. `mozillazg/phrase-pinyin-data` (MIT License) — 413k+ polyphone-disambiguated Chinese phrases
3. `fxsjy/jieba` (MIT License) — 349k Chinese word frequencies & POS tags
4. `thunlp/THUOCL` (Open Commercial/Research License) — 11 Sogou-corpus domain lexicons (IT, idioms, medical, finance, food, geography, law, automotive, etc.)
5. `google_pinyin_65k.txt.gz` (Apache-2.0) & `cedict_ts.u8.gz` (CC BY-SA 4.0)
6. `thu-coai/CrossWOZ` (Apache-2.0, 84k conversational utterances) + `GPT-4-LLM` (`alpaca_gpt4_data_zh.json`, Apache-2.0, ~400k modern general/tech/daily sentences)
"""

from __future__ import annotations
import gzip
import json
import math
import re
import sys
import unicodedata
import zipfile
from collections import Counter, defaultdict
from pathlib import Path

VALID_SYLLABLES = set("""
a ai an ang ao
ba bai ban bang bao bei ben beng bi bian biao bie bin bing bo bu
ca cai can cang cao ce cen ceng cha chai chan chang chao che chen cheng chi chong chou chu chua chuai chuan chuang chui chun chuo ci cong cou cu cuan cui cun cuo
da dai dan dang dao de dei den deng di dia dian diao die ding diu dong dou du duan dui dun duo
e ei en eng er
fa fan fang fei fen feng fo fou fu
ga gai gan gang gao ge gei gen geng gong gou gu gua guai guan guang gui gun guo
ha hai han hang hao he hei hen heng hong hou hu hua huai huan huang hui hun huo
ji jia jian jiang jiao jie jin jing jiong jiu ju juan jue jun
ka kai kan kang kao ke kei ken keng kong kou ku kua kuai kuan kuang kui kun kuo
la lai lan lang lao le lei leng li lia lian liang liao lie lin ling liu lo long lou lu luan lue lun luo lv lve
ma mai man mang mao me mei men meng mi mian miao mie min ming miu mo mou mu
na nai nan nang nao ne nei nen neng ni nian niang niao nie nin ning niu nong nou nu nuan nue nun nuo nv nve
o ou
pa pai pan pang pao pei pen peng pi pian piao pie pin ping po pou pu
qi qia qian qiang qiao qie qin qing qiong qiu qu quan que qun
ran rang rao re ren reng ri rong rou ru rua ruan rui run ruo
sa sai san sang sao se sen seng sha shai shan shang shao she shei shen sheng shi shou shu shua shuai shuan shuang shui shun shuo si song sou su suan sui sun suo
ta tai tan tang tao te tei teng ti tian tiao tie ting tong tou tu tuan tui tun tuo
wa wai wan wang wei wen weng wo wu
xi xia xian xiang xiao xie xin xing xiong xiu xu xuan xue xun
ya yan yang yao ye yi yin ying yo yong you yu yuan yue yun
za zai zan zang zao ze zei zen zeng zha zhai zhan zhang zhao zhe zhei zhen zheng zhi zhong zhou zhu zhua zhuai zhuan zhuang zhui zhun zhuo zi zong zou zu zuan zui zun zuo
""".split())

TONE_MAP = str.maketrans({
    "ā": "a", "á": "a", "ǎ": "a", "à": "a",
    "ē": "e", "é": "e", "ě": "e", "è": "e",
    "ī": "i", "í": "i", "ǐ": "i", "ì": "i",
    "ō": "o", "ó": "o", "ǒ": "o", "ò": "o",
    "ū": "u", "ú": "u", "ǔ": "u", "ù": "u",
    "ǖ": "v", "ǘ": "v", "ǚ": "v", "ǜ": "v", "ü": "v",
})


def normalize_syllable(raw: str) -> str | None:
    s = raw.strip().lower().translate(TONE_MAP)
    s = s.replace("u:", "v")
    s = "".join(ch for ch in s if "a" <= ch <= "z")
    if not s:
        return None
    # Canonicalize j/q/x/y + v -> u, and lve/nve -> lue/nue (matching Google 65k)
    if s in ("jv", "qv", "xv", "yv"):
        s = s[0] + "u"
    elif s in ("jve", "qve", "xve", "yve"):
        s = s[0] + "ue"
    elif s == "lve":
        s = "lue"
    elif s == "nve":
        s = "nue"
    elif s == "lvan":
        s = "luan"
    elif s == "nvan":
        s = "nuan"
    return s if s in VALID_SYLLABLES else None


def is_cjk(ch: str) -> bool:
    cp = ord(ch)
    return (0x4E00 <= cp <= 0x9FFF) or (0x3400 <= cp <= 0x4DBF) or cp == 0x3007


def main() -> None:
    repo_root = Path(__file__).resolve().parent.parent
    scratch = Path(
        sys.argv[1]
        if len(sys.argv) > 1
        else "/Users/zetohkr/.gemini/antigravity/brain/3a34dfe9-c904-4179-9f72-e525d5210af7/scratch/lexicon_research"
    )

    print("[1/6] Loading 8,105 General Standard Simplified Chinese Characters & readings...")
    std_8105: set[str] = {"〇"}
    char_primary_py: dict[str, str] = {"〇": "ling"}
    char_secondary_py: dict[str, list[str]] = defaultdict(list)

    with open(scratch / "kMandarin_8105.txt", "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#") or ":" not in line:
                continue
            left, right = line.split(":", 1)
            cp = int(left.replace("U+", "").strip(), 16)
            ch = chr(cp)
            std_8105.add(ch)
            py_part, *comment_parts = right.split("#", 1)
            for idx, raw_py in enumerate(py_part.strip().split(",")):
                norm = normalize_syllable(raw_py)
                if norm:
                    if idx == 0 and ch not in char_primary_py:
                        char_primary_py[ch] = norm
                    elif norm != char_primary_py.get(ch) and norm not in char_secondary_py[ch]:
                        char_secondary_py[ch].append(norm)
            # Also parse `# 行 -> háng` style primary polyphone notes in kMandarin_8105
            if comment_parts and "->" in comment_parts[0]:
                after_arrow = comment_parts[0].split("->", 1)[1].strip()
                for tok in re.split(r"[,/\s]+", after_arrow):
                    norm = normalize_syllable(tok)
                    if norm and norm != char_primary_py.get(ch) and norm not in char_secondary_py[ch]:
                        char_secondary_py[ch].append(norm)

    with open(scratch / "char_pinyin.txt", "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#") or ":" not in line:
                continue
            left, right = line.split(":", 1)
            cp = int(left.replace("U+", "").strip(), 16)
            ch = chr(cp)
            py_part = right.split("#", 1)[0].strip()
            for idx, raw_py in enumerate(py_part.split(",")):
                norm = normalize_syllable(raw_py)
                if not norm:
                    continue
                if ch not in char_primary_py:
                    char_primary_py[ch] = norm
                elif idx <= 2 and ch in std_8105 and norm != char_primary_py[ch] and norm not in char_secondary_py[ch]:
                    char_secondary_py[ch].append(norm)

    print(f"  STD_8105 chars: {len(std_8105)}, total char_primary_py: {len(char_primary_py)}")

    print("[2/6] Loading authoritative phrase Pinyin tables (phrase_pinyin + large_phrase_pinyin + Google + CEDICT)...")
    phrase_py: dict[str, tuple[str, ...]] = {}
    core_phrases: set[str] = set()
    # Count how often each (char, syllable) actually appears in verified multi-char phrases
    # so we only expose genuine modern polyphone readings on single characters!
    char_reading_phrase_hits: Counter[tuple[str, str]] = Counter()

    def register_phrase_py(word: str, syls: list[str], is_core: bool = False, overwrite: bool = False) -> None:
        if len(word) != len(syls) or not (1 <= len(word) <= 8):
            return
        if len(word) >= 2 and not all(c in std_8105 for c in word):
            return
        tup = tuple(syls)
        if overwrite or word not in phrase_py:
            phrase_py[word] = tup
        if is_core:
            core_phrases.add(word)
        if len(word) >= 2:
            for c, s in zip(word, syls):
                char_reading_phrase_hits[(c, s)] += 1

    # Load core phrase_pinyin.txt first (highest editorial accuracy)
    for fname, is_core in [("phrase_pinyin.txt", True), ("large_phrase_pinyin.txt", False)]:
        with open(scratch / fname, "r", encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if not line or line.startswith("#") or ":" not in line:
                    continue
                w, py_raw = line.split(":", 1)
                w = w.strip()
                if not (2 <= len(w) <= 6) or not all(c in std_8105 for c in w):
                    continue
                raw_tokens = py_raw.strip().split()
                if len(raw_tokens) != len(w):
                    continue
                syls = [normalize_syllable(t) for t in raw_tokens]
                if all(syls):
                    register_phrase_py(w, syls, is_core=is_core, overwrite=is_core)

    # Load Google 65k existing entries
    google_entries: dict[tuple[str, tuple[str, ...]], int] = {}
    google_word_max: dict[str, int] = {}
    with gzip.open(repo_root / "data/synced/google_pinyin_65k.txt.gz", "rt", encoding="utf-8") as f:
        for line in f:
            parts = line.strip().split()
            if len(parts) < 4:
                continue
            w = parts[0]
            raw_f = float(parts[1])
            is_gbk = int(parts[2])
            raw_syls = [normalize_syllable(s) for s in parts[3:]]
            if not all(raw_syls) or len(raw_syls) != len(w):
                continue
            syl_tup = tuple(raw_syls)
            min_floor = 10 if is_gbk == 0 else 3
            freq = max(min_floor, int(round(raw_f * 10.0)))
            google_entries[(w, syl_tup)] = max(google_entries.get((w, syl_tup), 0), freq)
            google_word_max[w] = max(google_word_max.get(w, 0), freq)
            if len(w) >= 2 and all(c in std_8105 for c in w):
                register_phrase_py(w, raw_syls, is_core=True, overwrite=False)

    # Load CC-CEDICT readings
    cedict_words: set[str] = set()
    with gzip.open(repo_root / "data/synced/cedict_ts.u8.gz", "rt", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            b1 = line.find("[")
            b2 = line.find("]", b1 + 1)
            s1 = line.find("/", b2 + 1)
            if b1 < 0 or b2 < 0 or s1 < 0:
                continue
            head = line[:b1].split()
            if len(head) < 2:
                continue
            simp = head[1]
            raw_py = line[b1 + 1:b2].strip()
            defs = line[s1 + 1:]
            if defs.startswith("surname ") or not raw_py or raw_py[0].isupper():
                continue
            if 2 <= len(simp) <= 6 and all(c in std_8105 for c in simp):
                toks = raw_py.split()
                if len(toks) == len(simp):
                    syls = [normalize_syllable(t) for t in toks]
                    if all(syls):
                        register_phrase_py(simp, syls, is_core=True, overwrite=False)
                        cedict_words.add(simp)

    # Load curated modern_lexicon.tsv & mock_lexicon.tsv
    curated_words: dict[str, tuple[tuple[str, ...], int]] = {}
    for tsv_name in ["mock_lexicon.tsv", "modern_lexicon.tsv"]:
        with open(repo_root / "data" / tsv_name, "r", encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if not line or line.startswith("#"):
                    continue
                cols = line.split("\t")
                if len(cols) < 3:
                    continue
                w = cols[0].strip()
                syls = [normalize_syllable(s) for s in cols[1].strip().split("'")]
                if not all(syls) or len(syls) != len(w):
                    continue
                fr = int(cols[2].strip()) * 10
                tup = tuple(syls)
                curated_words[w] = (tup, max(fr, curated_words.get(w, (tup, 0))[1]))
                register_phrase_py(w, syls, is_core=True, overwrite=True)

    print(f"  phrase_py disambiguated phrases: {len(phrase_py)}, google_entries: {len(google_entries)}")

    def infer_word_pinyin(word: str) -> tuple[str, ...] | None:
        if word in phrase_py:
            return phrase_py[word]
        if len(word) == 1:
            p = char_primary_py.get(word)
            return (p,) if p else None
        if not all(c in std_8105 for c in word):
            return None
        # Greedy sub-phrase composition so polyphones inside compound words (e.g. 银行卡 -> yin hang ka, 重工业 -> zhong gong ye) stay accurate!
        out: list[str] = []
        i = 0
        n = len(word)
        while i < n:
            matched = False
            for span in range(min(4, n - i), 1, -1):
                sub = word[i:i + span]
                if sub in phrase_py:
                    out.extend(phrase_py[sub])
                    i += span
                    matched = True
                    break
            if not matched:
                p = char_primary_py.get(word[i])
                if not p:
                    return None
                out.append(p)
                i += 1
        return tuple(out) if len(out) == n else None

    print("[3/6] Loading Jieba 349k & THUOCL 11 Sogou-corpus domain lexicons...")
    jieba_freq: dict[str, int] = {}
    jieba_pos: dict[str, str] = {}
    with open(scratch / "jieba_dict.txt", "r", encoding="utf-8") as f:
        for line in f:
            parts = line.strip().split()
            if len(parts) < 2:
                continue
            w = parts[0]
            if not (1 <= len(w) <= 6) or not all(c in std_8105 for c in w):
                continue
            try:
                fr = int(parts[1])
            except ValueError:
                continue
            pos = parts[2] if len(parts) >= 3 else ""
            # Filter out low-frequency synthesized person names (`nr`) that pollute homophones
            if pos == "nr" and fr < 120 and w not in core_phrases and w not in google_word_max:
                continue
            if fr > jieba_freq.get(w, 0):
                jieba_freq[w] = fr
                jieba_pos[w] = pos

    # THUOCL domain weights (calibrated against Sogou doc frequency distributions)
    thuocl_domains = {
        "THUOCL_IT.txt": (0.28, 52000),
        "THUOCL_chengyu.txt": (0.35, 36000),
        "THUOCL_caijing.txt": (0.30, 42000),
        "THUOCL_medical.txt": (0.22, 28000),
        "THUOCL_food.txt": (0.30, 34000),
        "THUOCL_diming.txt": (0.24, 38000),
        "THUOCL_law.txt": (0.22, 28000),
        "THUOCL_car.txt": (0.25, 28000),
        "THUOCL_animal.txt": (0.16, 18000),
        "THUOCL_lishimingren.txt": (0.20, 22000),
        "THUOCL_poem.txt": (0.14, 14000),
    }
    thuocl_scaled: dict[str, int] = {}
    for fname, (scale, cap) in thuocl_domains.items():
        fpath = scratch / "thuocl" / fname
        if not fpath.exists():
            continue
        with open(fpath, "r", encoding="utf-8") as f:
            for line in f:
                parts = line.strip().split()
                if len(parts) < 2:
                    continue
                w = parts[0].strip()
                if not (2 <= len(w) <= 6) or not all(c in std_8105 for c in w):
                    continue
                try:
                    raw_df = int(parts[1])
                except ValueError:
                    continue
                if raw_df <= 2:
                    continue
                # Dampened power-law mapping from Sogou doc counts onto Google-x10 word scale
                mapped = int(min(cap, max(220.0, (raw_df ** 0.72) * 18.0 * scale)))
                if mapped > thuocl_scaled.get(w, 0):
                    thuocl_scaled[w] = mapped

    print(f"  Clean Jieba words: {len(jieba_freq)}, Clean THUOCL words: {len(thuocl_scaled)}")

    # Build segmentation dictionary for mining our 15M-char modern 2020s sentence corpus
    seg_logp: dict[str, float] = {}
    all_candidate_words = (
        set(google_word_max.keys())
        | set(jieba_freq.keys())
        | set(thuocl_scaled.keys())
        | core_phrases
        | cedict_words
        | set(curated_words.keys())
        | std_8105
    )
    prelim_freq: dict[str, int] = {}
    for w in all_candidate_words:
        if len(w) > 6 or (len(w) >= 2 and not all(c in std_8105 for c in w)):
            continue
        fg = google_word_max.get(w, 0)
        fj = jieba_freq.get(w, 0) * 22
        ft = thuocl_scaled.get(w, 0)
        fc = curated_words.get(w, ((), 0))[1]
        base = max(fg, fj, ft, fc, 60 if w in core_phrases or w in cedict_words else 15)
        prelim_freq[w] = base

    total_prelim = float(sum(prelim_freq.values()))
    log_total_prelim = math.log(max(total_prelim, 1.0))
    for w, fr in prelim_freq.items():
        seg_logp[w] = math.log(fr + 1.0) - log_total_prelim

    def segment_clause(clause: str) -> list[str]:
        """Exact DAG maximum-probability segmentation (Jieba-style Viterbi without HMM hallucination)."""
        n = len(clause)
        if n == 0:
            return []
        best_score = [-1e18] * (n + 1)
        best_next = [1] * n
        best_score[n] = 0.0
        for i in range(n - 1, -1, -1):
            max_k = min(6, n - i)
            b_sc = -1e18
            b_len = 1
            for k in range(1, max_k + 1):
                sub = clause[i:i + k]
                lp = seg_logp.get(sub)
                if lp is not None:
                    sc = lp + best_score[i + k]
                    if sc > b_sc:
                        b_sc = sc
                        b_len = k
                elif k == 1:
                    sc = -16.5 + best_score[i + 1]
                    if sc > b_sc:
                        b_sc = sc
                        b_len = 1
            best_score[i] = b_sc
            best_next[i] = b_len
        tokens: list[str] = []
        idx = 0
        while idx < n:
            step = best_next[idx]
            tokens.append(clause[idx:idx + step])
            idx += step
        return tokens

    print("[4/6] Segmenting ~500,000 modern 2020s Chinese sentences (CrossWOZ + Alpaca-ZH) to mine unigrams & bigrams...")
    cjk_clause_re = re.compile(r"[\u4e00-\u9fff〇]{2,64}")
    modern_unigram: Counter[str] = Counter()
    modern_bigram: Counter[tuple[str, str]] = Counter()
    clause_count = 0

    def ingest_text(text: str, weight: int = 1) -> None:
        nonlocal clause_count
        for m in cjk_clause_re.finditer(text):
            clause = m.group(0)
            if not all(c in std_8105 for c in clause):
                continue
            clause_count += 1
            toks = segment_clause(clause)
            for t in toks:
                modern_unigram[t] += weight
            for i in range(len(toks) - 1):
                a, b = toks[i], toks[i + 1]
                # Skip trivial duplicate character stutter or ultra-long rare pairs
                if len(a) <= 4 and len(b) <= 4:
                    modern_bigram[(a, b)] += weight

    # 1. Spoken everyday dialogue (CrossWOZ: weight=1 so Beijing sightseeing entities don't dominate general bigrams)
    with zipfile.ZipFile(scratch / "crosswoz_train.json.zip") as z:
        data = json.loads(z.read(z.namelist()[0]))
        for dlg in data.values():
            for msg in dlg.get("messages", []):
                ingest_text(msg.get("content", ""), weight=1)

    # 2. Broad modern general / tech / office / daily Chinese (Alpaca-GPT4-ZH: 52k items)
    with open(scratch / "alpaca_gpt4_data_zh.json", "r", encoding="utf-8") as f:
        alpaca = json.load(f)
        for item in alpaca:
            ingest_text(item.get("instruction", ""), weight=2)
            ingest_text(item.get("input", ""), weight=1)
            ingest_text(item.get("output", ""), weight=1)

    total_modern_tokens = sum(modern_unigram.values())
    print(f"  Processed {clause_count:,} clauses, {total_modern_tokens:,} segmented word tokens, {len(modern_bigram):,} distinct word bigrams!")

    print("[5/6] Fusing & calibrating final Simplified Chinese lexicon (`data/zh_lexicon_ext.tsv.gz`)...")
    # Map (word, syl_tuple) -> calibrated frequency
    final_entries: dict[tuple[str, tuple[str, ...]], int] = {}

    # A. Ensure all 8,105 standard single characters + verified modern polyphone readings are present
    for ch in sorted(std_8105):
        prim = char_primary_py.get(ch)
        if not prim:
            continue
        fg = google_entries.get((ch, (prim,)), 0)
        fj = jieba_freq.get(ch, 0) * 22
        fm = modern_unigram.get(ch, 0) * 36
        freq_prim = max(fg, int(0.55 * max(fg, fj) + 0.45 * fm) if fm > 0 else max(fg, fj), 45)
        final_entries[(ch, (prim,))] = freq_prim

        # Authentic secondary polyphone readings: include if in Google 65k, kMandarin_8105 arrow note, or >= 3 phrase hits
        for rank, sec in enumerate(char_secondary_py.get(ch, [])):
            fg_sec = google_entries.get((ch, (sec,)), 0)
            hits = char_reading_phrase_hits.get((ch, sec), 0)
            if fg_sec > 0 or hits >= 3 or rank == 0:
                sec_freq = max(
                    fg_sec,
                    min(int(freq_prim * 0.42), 120 + hits * 35),
                    35 if hits >= 3 else 18,
                )
                final_entries[(ch, (sec,))] = sec_freq

    # B. Score all multi-character Simplified Chinese words (2..=6 chars)
    multi_candidates: set[str] = set()
    for w in all_candidate_words:
        if 2 <= len(w) <= 6 and all(c in std_8105 for c in w):
            multi_candidates.add(w)
    for w in phrase_py:
        if 2 <= len(w) <= 6 and all(c in std_8105 for c in w):
            multi_candidates.add(w)

    scored_multi: list[tuple[int, str, tuple[str, ...], bool]] = []
    for w in multi_candidates:
        syls = curated_words[w][0] if w in curated_words else infer_word_pinyin(w)
        if not syls or len(syls) != len(w):
            continue

        fg = google_entries.get((w, syls), google_word_max.get(w, 0))
        fj_raw = jieba_freq.get(w, 0)
        fj = fj_raw * 22
        ft = thuocl_scaled.get(w, 0)
        fm_raw = modern_unigram.get(w, 0)
        fm = fm_raw * 42
        fc = curated_words.get(w, ((), 0))[1]

        sources_present = sum([
            1 if fg > 0 else 0,
            1 if fj_raw >= 3 else 0,
            1 if ft > 0 else 0,
            1 if fm_raw >= 2 else 0,
            1 if w in core_phrases else 0,
            1 if w in cedict_words else 0,
        ])

        # Filter noisy single-source uncorroborated tail entries from `large_phrase_pinyin` or `jieba_freq <= 2`
        if fc == 0 and fg == 0 and ft == 0 and fm_raw == 0 and w not in core_phrases and w not in cedict_words:
            if fj_raw < 6:
                continue

        # Calibrated fusion:
        # - Modern 2020s usage (`fm`) upgrades outdated 2012 frequencies (e.g. 二维码, 小程序, 客户端, 性价比, 方案, 逻辑)
        # - Multi-source corroboration guarantees clean common words rank well above obscure single-source entries
        best_classic = max(fg, fj, ft)
        if fm > 0 and best_classic > 0:
            fused = int(max(fg, 0.55 * best_classic + 0.55 * fm))
        elif fm > 0:
            fused = max(fm, 320 if sources_present >= 2 else 180)
        elif best_classic > 0:
            # Keep ultra-low Jieba-only 1998 newspaper hapax compounds (`fj_raw < 8`) in literary tail (< 180)
            # so natural spoken Viterbi clauses (`你去`, `我去`, `打满`) always beat obscure compounds,
            # and dampen high Jieba-only 1998 terms absent from Google, THUOCL, and modern 2020s sentences.
            if fg == 0 and fm_raw == 0 and ft == 0 and fj_raw < 8:
                fused = fj_raw * 18
            elif fg == 0 and fm_raw == 0 and ft == 0 and fj > 8000:
                fused = int(8000 + (fj - 8000) * 0.35)
            else:
                fused = best_classic
        elif w in core_phrases and w in cedict_words:
            fused = 115
        elif w in core_phrases:
            fused = 85
        elif w in cedict_words:
            fused = 75
        else:
            continue

        fused = max(fused, fc, 45)
        scored_multi.append((fused, w, syls, (w, syls) in google_entries))

    scored_multi.sort(key=lambda x: (-x[0], len(x[1]), x[1]))

    # Emit into `zh_lexicon_ext.tsv.gz`:
    # 1. Include any word already in Google 65k ONLY if our modernized frequency upgrades it significantly (>= 1.35x and +800)!
    # 2. Include top 210,000 additional multi-character words + all 8,105 standard single-char readings missing/upgraded from Google 65k!
    ext_rows: list[tuple[str, str, int]] = []
    kept_new_multi = 0
    upgraded_google = 0
    MAX_NEW_MULTI = 215_000

    for ch_key, fr in sorted(final_entries.items(), key=lambda kv: (-kv[1], kv[0][0])):
        w, syls = ch_key
        old_g = google_entries.get((w, syls), 0)
        if old_g == 0:
            ext_rows.append((w, "'".join(syls), fr))
        elif fr >= max(old_g + 1500, int(old_g * 1.45)):
            ext_rows.append((w, "'".join(syls), fr))
            upgraded_google += 1

    for fused, w, syls, in_google in scored_multi:
        old_g = google_entries.get((w, syls), 0)
        if in_google and old_g > 0:
            if fused >= max(old_g + 1000, int(old_g * 1.35)):
                ext_rows.append((w, "'".join(syls), fused))
                upgraded_google += 1
        else:
            if kept_new_multi < MAX_NEW_MULTI:
                ext_rows.append((w, "'".join(syls), fused))
                kept_new_multi += 1

    ext_out_path = repo_root / "data" / "zh_lexicon_ext.tsv.gz"
    with gzip.open(ext_out_path, "wt", encoding="utf-8", compresslevel=9) as gz:
        gz.write("# Keyling Extended Simplified Chinese Lexicon (MIT / Apache-2.0 / THUOCL Open Sources)\n")
        gz.write("# Format: word\tpinyin_apostrophe\tcalibrated_freq\n")
        for w, py, fr in ext_rows:
            gz.write(f"{w}\t{py}\t{fr}\n")

    print(
        f"  Wrote {len(ext_rows):,} entries to {ext_out_path.name} "
        f"(new_multi={kept_new_multi:,}, upgraded_google={upgraded_google:,}, size={ext_out_path.stat().st_size / 1024:.1f} KB)"
    )

    print("[6/6] Calibrating Statistical Bigram Language Model (`data/zh_bigrams.tsv.gz`)...")
    # Select & weight bigrams by frequency-damped Mutual Information (prevents rare 3-count proper-noun pairs
    # with extreme raw PMI from outranking genuinely common everyday Chinese collocations!).
    bigram_candidates: list[tuple[float, tuple[str, str], float]] = []

    for (a, b), cnt in modern_bigram.items():
        if cnt < 5:
            continue
        ca = modern_unigram[a]
        cb = modern_unigram[b]
        if ca < 5 or cb < 5:
            continue
        cond_p = cnt / (ca + 25.0)
        pmi = math.log((cnt * total_modern_tokens) / (float(ca) * float(cb) + 1.0))
        # Require genuine positive association so random function-word collisions don't bloat the table
        if pmi < 0.55 and cond_p < 0.05:
            continue
        capped_pmi = min(max(0.0, pmi), 5.2)
        # Selection utility favors high corpus count * positive association (Weighted MI)
        selection_rank = (cnt ** 0.62) * (0.6 + capped_pmi * 0.55)
        # Calibrated Viterbi transition weight on [1.40 .. 8.80] scale (multiplied by 0.45 in engine.rs -> +0.63..+3.96 log-prob)
        weight = 1.10 + (math.log(cnt) * 0.92) + (capped_pmi * 0.42) + (min(0.40, cond_p) * 3.5)
        weight = round(max(1.40, min(8.85, weight)), 2)
        bigram_candidates.append((selection_rank, (a, b), weight))

    bigram_candidates.sort(key=lambda x: (-x[0], -x[2], x[1][0], x[1][1]))
    bigram_scores: dict[tuple[str, str], float] = {}
    for _, pair, w in bigram_candidates[:80_000]:
        bigram_scores[pair] = w

    # Overlay curated conversational, grammatical & IME/tech collocations
    curated_bigrams = [
        ("我", "觉得", 9.6), ("我觉得", "还是", 9.5), ("还是", "不够", 9.3),
        ("不够", "全", 9.1), ("不够", "准", 9.2), ("不够", "好", 9.0),
        ("并", "没有", 9.5), ("没有", "达到", 9.4), ("并不", "够", 9.0),
        ("用户", "觉得", 9.2), ("不", "跟手", 9.5), ("很", "跟手", 9.3),
        ("也", "不够", 9.1), ("简体", "中文", 9.8), ("中文", "词库", 9.5),
        ("搜狗", "输入法", 9.8), ("微信", "输入法", 9.6), ("苹果", "输入法", 9.4),
        ("系统", "自带", 9.5), ("自带", "输入法", 9.5), ("第三方", "输入法", 9.5),
        ("输入法", "词库", 9.3), ("候选", "词", 9.7), ("候选词", "数量", 9.2),
        ("第一", "页", 9.3), ("第一", "个", 9.6), ("第二", "个", 9.4),
        ("不好", "意思", 9.8), ("怎么", "回事", 9.7), ("什么", "情况", 9.6),
        ("稍等", "一下", 9.7), ("等", "一下", 9.6), ("看", "一下", 9.7),
        ("试", "一下", 9.6), ("改", "一下", 9.5), ("修", "一下", 9.4),
        ("测", "一下", 9.4), ("查", "一下", 9.5), ("发", "一下", 9.5),
        ("发给", "我", 9.6), ("发给", "你", 9.5), ("告诉", "我", 9.6),
        ("麻烦", "你", 9.5), ("辛苦", "了", 9.6), ("没", "问题", 9.8),
        ("没有", "问题", 9.7), ("没", "关系", 9.8), ("不", "知道", 9.8),
        ("为什么", "会", 9.3), ("怎么", "样", 9.7), ("差", "不多", 9.7),
        ("来", "不及", 9.6), ("来", "得及", 9.5), ("找", "不到", 9.6),
        ("看", "不见", 9.5), ("用", "不了", 9.5), ("打", "不开", 9.6),
        ("切", "不了", 9.3), ("选", "不到", 9.3), ("搞", "不定", 9.4),
        ("提交", "代码", 9.5), ("合并", "冲突", 9.6), ("拉取", "请求", 9.4),
        ("偏好", "设置", 9.6), ("系统", "设置", 9.6), ("快捷", "键", 9.7),
        ("剪贴", "板", 9.6), ("内存", "泄漏", 9.6), ("空", "指针", 9.5),
        ("大", "模型", 9.6), ("智能", "体", 9.5), ("提示", "词", 9.6),
        ("知识", "库", 9.5), ("工作", "流", 9.5), ("深色", "模式", 9.6),
        ("英文", "模式", 9.5), ("中文", "模式", 9.5), ("大写", "锁定", 9.6),
    ]
    for a, b, w in curated_bigrams:
        bigram_scores[(a, b)] = max(bigram_scores.get((a, b), 0.0), w)

    # Keep top 80,000 highest-value statistical bigrams
    top_bigrams = sorted(bigram_scores.items(), key=lambda kv: (-kv[1], kv[0][0], kv[0][1]))[:80_000]
    bg_out_path = repo_root / "data" / "zh_bigrams.tsv.gz"
    with gzip.open(bg_out_path, "wt", encoding="utf-8", compresslevel=9) as gz:
        gz.write("# Keyling Statistical Simplified Chinese Bigram Language Model (Apache-2.0 / MIT Open Corpora)\n")
        gz.write("# Format: prev_word\tnext_word\tweight\n")
        for (a, b), w in top_bigrams:
            gz.write(f"{a}\t{b}\t{w:.2f}\n")

    print(
        f"  Wrote {len(top_bigrams):,} statistical bigrams to {bg_out_path.name} "
        f"(size={bg_out_path.stat().st_size / 1024:.1f} KB)"
    )


if __name__ == "__main__":
    main()
