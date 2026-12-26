#!/usr/bin/env python3
"""
Compile Keyling's extended Simplified Chinese lexicon (`data/zh_lexicon_ext.tsv.gz`)
and statistical word-level Bigram Language Model (`data/zh_bigrams.tsv.gz`) from
permissively licensed open-source corpora:

1. `amzxyz/rime_wanxiang` & `amzxyz/RIME-LMDG` (CC-BY-4.0) — Daily-updated modern Chinese lexicon
   (`zi.dict.yaml`, `jichu.dict.yaml`, `duoyin.dict.yaml`, `cuoyin.dict.yaml`, `mixed.dict.yaml`,
   `abbrev.dict.yaml`, `diming.dict.yaml`, `mingren.dict.yaml`, `yiren.dict.yaml`)
2. `mozillazg/pinyin-data` (MIT License) — 8,105 General Standard Simplified Chinese Characters & polyphones
3. `mozillazg/phrase-pinyin-data` (MIT License) — 413k+ polyphone-disambiguated Chinese phrases
4. `fxsjy/jieba` (MIT License) — 349k Chinese word frequencies & POS tags
5. `thunlp/THUOCL` (MIT License) — 11 Sogou-corpus domain lexicons (IT, idioms, medical, finance, food, geography, law, car, etc.)
6. `google_pinyin_65k.txt.gz` (Apache-2.0) & `cedict_ts.u8.gz` (CC BY-SA 4.0)
7. `thu-coai/CrossWOZ` (Apache-2.0, 84k conversational utterances) + `GPT-4-LLM` (`alpaca_gpt4_data_zh.json`, Apache-2.0, ~400k modern sentences)
"""

from __future__ import annotations
import gzip
import json
import math
import re
import sys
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
    "ń": "n", "ň": "n", "ǹ": "n",
    "ḿ": "m",
})

NUMERIC_RANGE_RE = re.compile(r"^[一二三四五六七八九十百千万两零半]+到[一二三四五六七八九十百千万两零半]+")
CHEM_NOISE_RE = re.compile(r"[氨烃酰酯醚砜吡啶喹啉萘蒽菲茂膦胂硅烷硼烷]|异构体|吸收塔|防腐层|标志数|函数判据")


def normalize_syllable(raw: str) -> str | None:
    s = raw.strip().lower().translate(TONE_MAP)
    s = s.replace("u:", "v")
    s = "".join(ch for ch in s if "a" <= ch <= "z")
    if not s:
        return None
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


def normalize_mixed_token(raw: str) -> str | None:
    """Normalize a mixed Chinese/ASCII token (e.g. 'UPS' -> 'ups', 'shān' -> 'shan'). Rejects digits/punctuation."""
    t = raw.strip().lower().translate(TONE_MAP).replace("u:", "v")
    if not t or not all("a" <= c <= "z" for c in t):
        return None
    norm_py = normalize_syllable(t)
    return norm_py if norm_py else t


def iter_rime_dict_rows(lines):
    """Yield `(word, raw_code, weight)` from a Rime `*.dict.yaml` line stream."""
    in_header = False
    for raw in lines:
        s = raw.strip()
        if not s or s.startswith("#"):
            continue
        if s == "---":
            in_header = True
            continue
        if in_header:
            if s == "...":
                in_header = False
            continue
        if "\t" not in s:
            if s.startswith(("name:", "version:", "sort:", "use_preset_vocabulary:", "import_tables:")):
                continue
        cols = s.split("\t")
        if len(cols) < 2:
            continue
        w = cols[0].strip()
        code = cols[1].strip()
        wt = 1
        if len(cols) >= 3:
            w_str = cols[2].strip().rstrip("%")
            try:
                wt = max(1, int(float(w_str)))
            except ValueError:
                wt = 1
        if w and code:
            yield w, code, wt


def main() -> None:
    repo_root = Path(__file__).resolve().parent.parent
    scratch = Path(
        sys.argv[1]
        if len(sys.argv) > 1
        else "/Users/zetohkr/.gemini/antigravity/brain/3a34dfe9-c904-4179-9f72-e525d5210af7/scratch/lexicon_research"
    )

    print("[1/7] Loading 8,105 General Standard Simplified Chinese Characters & readings...")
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

    print("[2/7] Loading authoritative phrase Pinyin tables (phrase_pinyin + Google + CEDICT + curated)...")
    phrase_py: dict[str, tuple[str, ...]] = {}
    core_phrases: set[str] = set()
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

    for fname, is_core in [("phrase_pinyin.txt", True), ("large_phrase_pinyin.txt", False)]:
        with open(scratch / fname, "r", encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if not line or line.startswith("#") or ":" not in line:
                    continue
                w, py_raw = line.split(":", 1)
                w = w.strip()
                if not (2 <= len(w) <= 8) or not all(c in std_8105 for c in w):
                    continue
                raw_tokens = py_raw.strip().split()
                if len(raw_tokens) != len(w):
                    continue
                syls = [normalize_syllable(t) for t in raw_tokens]
                if all(syls):
                    register_phrase_py(w, syls, is_core=is_core, overwrite=is_core)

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
            if 2 <= len(simp) <= 8 and all(c in std_8105 for c in simp):
                toks = raw_py.split()
                if len(toks) == len(simp):
                    syls = [normalize_syllable(t) for t in toks]
                    if all(syls):
                        register_phrase_py(simp, syls, is_core=True, overwrite=False)
                        cedict_words.add(simp)

    curated_words: dict[str, tuple[tuple[str, ...], int]] = {}
    mixed_entries: dict[tuple[str, tuple[str, ...]], int] = {}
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
                raw_parts = cols[1].strip().split("'")
                fr = int(cols[2].strip()) * 10
                if all(c in std_8105 for c in w) and len(raw_parts) == len(w):
                    syls = [normalize_syllable(s) for s in raw_parts]
                    if all(syls):
                        tup = tuple(syls)
                        curated_words[w] = (tup, max(fr, curated_words.get(w, (tup, 0))[1]))
                        register_phrase_py(w, syls, is_core=True, overwrite=True)
                else:
                    mtoks = [normalize_mixed_token(s) for s in raw_parts]
                    if all(mtoks) and any("\u4e00" <= c <= "\u9fff" for c in w):
                        tup = tuple(mtoks)
                        mixed_entries[(w, tup)] = max(mixed_entries.get((w, tup), 0), fr)

    print("[3/7] Loading Rime Wanxiang daily-updated lexicon (`wanxiang-base-dicts.zip`, CC-BY-4.0)...")
    wx_char_freq: dict[tuple[str, str], int] = {}
    wx_multi_entries: dict[tuple[str, tuple[str, ...]], int] = {}
    wx_word_max: dict[str, int] = {}
    wx_special_entries: dict[tuple[str, tuple[str, ...]], int] = {}
    abbrev_boost_words: Counter[str] = Counter()

    wx_zip_path = scratch / "wanxiang-base-dicts.zip"
    if wx_zip_path.exists():
        with zipfile.ZipFile(wx_zip_path) as z:
            # 3a. Single characters (`zi.dict.yaml`)
            for w, code, wt in iter_rime_dict_rows(z.read("zi.dict.yaml").decode("utf-8", errors="replace").splitlines()):
                if len(w) == 1 and w in std_8105:
                    ns = normalize_syllable(code)
                    if ns:
                        wx_char_freq[(w, ns)] = max(wx_char_freq.get((w, ns), 0), wt)

            # 3b. Super-Jianpin priority phrases (`abbrev.dict.yaml`: boost top 3 phrases per acronym!)
            abbrev_rank_per_code: Counter[str] = Counter()
            for w, code, _ in iter_rime_dict_rows(z.read("abbrev.dict.yaml").decode("utf-8", errors="replace").splitlines()):
                code_l = code.lower()
                if 2 <= len(code_l) <= 6 and code_l.isalpha():
                    abbrev_rank_per_code[code_l] += 1
                    rk = abbrev_rank_per_code[code_l]
                    if rk <= 4:
                        boost = [0, 38_000, 22_000, 14_000, 9_000][rk]
                        if boost > abbrev_boost_words[w]:
                            abbrev_boost_words[w] = boost

            # 3c. Core 1.57M foundation lexicon (`jichu.dict.yaml`)
            for w, code, wt in iter_rime_dict_rows(z.read("jichu.dict.yaml").decode("utf-8", errors="replace").splitlines()):
                L = len(w)
                if not (2 <= L <= 8) or not all(c in std_8105 for c in w):
                    continue
                if L >= 5 and (NUMERIC_RANGE_RE.search(w) or CHEM_NOISE_RE.search(w)):
                    continue
                toks = code.replace("'", " ").split()
                if len(toks) != L:
                    continue
                syls = [normalize_syllable(t) for t in toks]
                if not all(syls):
                    continue
                tup = tuple(syls)
                if wt >= 60:
                    register_phrase_py(w, syls, is_core=(wt >= 500), overwrite=False)
                # Scale Wanxiang phrase weights 2.3x onto Google*10 corpus scale
                scaled = int(wt * 2.3) if L <= 4 else max(320 + wt * 14, int(wt * 2.5))
                if scaled > wx_multi_entries.get((w, tup), 0):
                    wx_multi_entries[(w, tup)] = scaled
                if wt > wx_word_max.get(w, 0):
                    wx_word_max[w] = wt

            # 3d. Colloquial polyphonic phrases (`duoyin.dict.yaml`)
            for w, code, wt in iter_rime_dict_rows(z.read("duoyin.dict.yaml").decode("utf-8", errors="replace").splitlines()):
                L = len(w)
                if not (2 <= L <= 8) or not all(c in std_8105 for c in w):
                    continue
                toks = code.replace("'", " ").split()
                if len(toks) != L:
                    continue
                syls = [normalize_syllable(t) for t in toks]
                if all(syls):
                    tup = tuple(syls)
                    scaled = max(360, wt * 4)
                    wx_special_entries[(w, tup)] = max(wx_special_entries.get((w, tup), 0), scaled)

            # 3e. Everyday colloquial mispronunciation tolerance (`cuoyin.dict.yaml` + Sogou classic aliases)
            for w, code, wt in iter_rime_dict_rows(z.read("cuoyin.dict.yaml").decode("utf-8", errors="replace").splitlines()):
                L = len(w)
                if not (2 <= L <= 6) or not all(c in std_8105 for c in w):
                    continue
                toks = code.replace("'", " ").split()
                if len(toks) != L:
                    continue
                syls = [normalize_syllable(t) for t in toks]
                if all(syls):
                    tup = tuple(syls)
                    scaled = min(1_600, max(280, int(wt * 0.6) + 260))
                    wx_special_entries[(w, tup)] = max(wx_special_entries.get((w, tup), 0), scaled)

            # 3f. Mixed Chinese + English everyday terms (`mixed.dict.yaml`)
            for w, code, wt in iter_rime_dict_rows(z.read("mixed.dict.yaml").decode("utf-8", errors="replace").splitlines()):
                if not any("\u4e00" <= c <= "\u9fff" for c in w):
                    continue
                raw_parts = re.split(r"['\s]+", code)
                mtoks = [normalize_mixed_token(p) for p in raw_parts if p]
                if mtoks and all(mtoks):
                    tup = tuple(mtoks)
                    mixed_entries[(w, tup)] = max(mixed_entries.get((w, tup), 0), max(1_400, wt * 10))

            # 3g. High-weight Geography (`diming`), Public Figures (`mingren`), and Artists (`yiren`)
            for dname, min_wt, scale, cap in [
                ("diming.dict.yaml", 320, 1.35, 32_000),
                ("mingren.dict.yaml", 280, 1.30, 28_000),
                ("yiren.dict.yaml", 360, 1.25, 24_000),
            ]:
                for w, code, wt in iter_rime_dict_rows(z.read(dname).decode("utf-8", errors="replace").splitlines()):
                    L = len(w)
                    if wt < min_wt or not (2 <= L <= 6) or not all(c in std_8105 for c in w):
                        continue
                    toks = code.replace("'", " ").split()
                    if len(toks) != L:
                        continue
                    syls = [normalize_syllable(t) for t in toks]
                    if all(syls):
                        tup = tuple(syls)
                        scaled = min(cap, max(320, int(wt * scale)))
                        wx_special_entries[(w, tup)] = max(wx_special_entries.get((w, tup), 0), scaled)

    # Classic Sogou colloquial reading aliases users commonly type
    for w, alias_syls, alias_fr in [
        ("角色", ("jiao", "se"), 1_200),
        ("说服", ("shui", "fu"), 1_200),
        ("给予", ("gei", "yu"), 1_200),
        ("秘鲁", ("bi", "lu"), 1_100),
        ("呆板", ("ai", "ban"), 900),
        ("确凿", ("que", "zuo"), 900),
        ("毛坯房", ("mao", "pei", "fang"), 1_200),
        ("称职", ("cheng", "zhi"), 1_100),
        ("掺和", ("chan", "he"), 950),
        ("槟榔", ("bing", "lang"), 950),
    ]:
        wx_special_entries[(w, alias_syls)] = max(wx_special_entries.get((w, alias_syls), 0), alias_fr)

    print(
        f"  Wanxiang loaded: chars={len(wx_char_freq):,}, jichu={len(wx_multi_entries):,}, "
        f"special(duoyin/cuoyin/names/places)={len(wx_special_entries):,}, mixed={len(mixed_entries):,}"
    )

    def infer_word_pinyin(word: str) -> tuple[str, ...] | None:
        if word in phrase_py:
            return phrase_py[word]
        if len(word) == 1:
            p = char_primary_py.get(word)
            return (p,) if p else None
        if not all(c in std_8105 for c in word):
            return None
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

    print("[4/7] Loading Jieba 349k & THUOCL 11 Sogou-corpus domain lexicons...")
    jieba_freq: dict[str, int] = {}
    with open(scratch / "jieba_dict.txt", "r", encoding="utf-8") as f:
        for line in f:
            parts = line.strip().split()
            if len(parts) < 2:
                continue
            w = parts[0]
            if not (1 <= len(w) <= 8) or not all(c in std_8105 for c in w):
                continue
            try:
                fr = int(parts[1])
            except ValueError:
                continue
            pos = parts[2] if len(parts) >= 3 else ""
            if pos == "nr" and fr < 120 and w not in core_phrases and w not in google_word_max and wx_word_max.get(w, 0) < 300:
                continue
            if fr > jieba_freq.get(w, 0):
                jieba_freq[w] = fr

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
                if not (2 <= len(w) <= 8) or not all(c in std_8105 for c in w):
                    continue
                try:
                    raw_df = int(parts[1])
                except ValueError:
                    continue
                if raw_df <= 2:
                    continue
                mapped = int(min(cap, max(220.0, (raw_df ** 0.72) * 18.0 * scale)))
                if mapped > thuocl_scaled.get(w, 0):
                    thuocl_scaled[w] = mapped

    print(f"  Clean Jieba words: {len(jieba_freq):,}, Clean THUOCL words: {len(thuocl_scaled):,}")

    # Build segmentation dictionary (including high-frequency 2-4 char Wanxiang conversational chunks!)
    seg_logp: dict[str, float] = {}
    seg_vocab = (
        set(google_word_max.keys())
        | set(jieba_freq.keys())
        | set(thuocl_scaled.keys())
        | {w for w, wt in wx_word_max.items() if wt >= 900 and len(w) <= 4}
        | core_phrases
        | cedict_words
        | set(curated_words.keys())
        | std_8105
    )
    prelim_freq: dict[str, int] = {}
    for w in seg_vocab:
        if len(w) > 6 or (len(w) >= 2 and not all(c in std_8105 for c in w)):
            continue
        fg = google_word_max.get(w, 0)
        fj = jieba_freq.get(w, 0) * 22
        ft = thuocl_scaled.get(w, 0)
        fw = int(wx_word_max.get(w, 0) * 2.1) if wx_word_max.get(w, 0) >= 900 else 0
        fc = curated_words.get(w, ((), 0))[1]
        base = max(fg, fj, ft, fw, fc, 60 if w in core_phrases or w in cedict_words else 15)
        prelim_freq[w] = base

    total_prelim = float(sum(prelim_freq.values()))
    log_total_prelim = math.log(max(total_prelim, 1.0))
    for w, fr in prelim_freq.items():
        seg_logp[w] = math.log(fr + 1.0) - log_total_prelim

    def segment_clause(clause: str) -> list[str]:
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

    print("[5/7] Segmenting ~500,000 modern 2020s Chinese sentences (CrossWOZ + Alpaca-ZH)...")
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
                if len(a) <= 4 and len(b) <= 4:
                    modern_bigram[(a, b)] += weight

    with zipfile.ZipFile(scratch / "crosswoz_train.json.zip") as z:
        data = json.loads(z.read(z.namelist()[0]))
        for dlg in data.values():
            for msg in dlg.get("messages", []):
                ingest_text(msg.get("content", ""), weight=1)

    with open(scratch / "alpaca_gpt4_data_zh.json", "r", encoding="utf-8") as f:
        alpaca = json.load(f)
        for item in alpaca:
            ingest_text(item.get("instruction", ""), weight=2)
            ingest_text(item.get("input", ""), weight=1)
            ingest_text(item.get("output", ""), weight=1)

    total_modern_tokens = sum(modern_unigram.values())
    print(f"  Processed {clause_count:,} clauses, {total_modern_tokens:,} tokens, {len(modern_bigram):,} raw bigrams!")

    print("[6/7] Fusing & calibrating final Simplified Chinese lexicon (`data/zh_lexicon_ext.tsv.gz`)...")
    final_single_entries: dict[tuple[str, tuple[str, ...]], int] = {}

    for ch in sorted(std_8105):
        prim = char_primary_py.get(ch)
        if not prim:
            continue
        fg = google_entries.get((ch, (prim,)), 0)
        fw = wx_char_freq.get((ch, prim), 0)
        fj = jieba_freq.get(ch, 0) * 22
        fm = modern_unigram.get(ch, 0) * 36
        base_c = max(fg, fw, fj)
        freq_prim = max(fg, fw, int(0.55 * base_c + 0.45 * fm) if fm > 0 else base_c, 45)
        final_single_entries[(ch, (prim,))] = freq_prim

        for rank, sec in enumerate(char_secondary_py.get(ch, [])):
            fg_sec = google_entries.get((ch, (sec,)), 0)
            fw_sec = wx_char_freq.get((ch, sec), 0)
            hits = char_reading_phrase_hits.get((ch, sec), 0)
            if fg_sec > 0 or fw_sec >= 50 or hits >= 3 or rank == 0:
                sec_freq = max(
                    fg_sec,
                    fw_sec,
                    min(int(freq_prim * 0.42), 120 + hits * 35),
                    35 if hits >= 3 else 18,
                )
                final_single_entries[(ch, (sec,))] = sec_freq

    # Collect all candidate `(word, syl_tuple)` multi-char pairs
    candidate_pairs: dict[tuple[str, tuple[str, ...]], int] = {}

    # 1. Start from all Wanxiang `jichu` entries meeting quality thresholds:
    #    - 2..=4 chars: `raw_wt >= 580` OR (`raw_wt >= 15` and corroborated by another source)
    #    - 5..=8 chars: `raw_wt >= 10` (clean idioms, sayings, classical poetry lines, proverbs)
    for (w, syls), fw_scaled in wx_multi_entries.items():
        L = len(w)
        raw_wt = wx_word_max.get(w, 0)
        corroborated = (
            w in google_word_max
            or jieba_freq.get(w, 0) >= 3
            or w in thuocl_scaled
            or w in core_phrases
            or w in cedict_words
            or modern_unigram.get(w, 0) >= 1
            or w in curated_words
            or abbrev_boost_words[w] > 0
        )
        if L <= 4:
            if raw_wt >= 580 or (raw_wt >= 15 and corroborated):
                candidate_pairs[(w, syls)] = max(candidate_pairs.get((w, syls), 0), fw_scaled)
        else:
            if raw_wt >= 10 or corroborated:
                candidate_pairs[(w, syls)] = max(candidate_pairs.get((w, syls), 0), fw_scaled)

    # 2. Add all Wanxiang `duoyin` / `cuoyin` / high-weight `diming` / `mingren` / `yiren`
    for key, sc in wx_special_entries.items():
        candidate_pairs[key] = max(candidate_pairs.get(key, 0), sc)

    # 3. Add all corroborated words from Google 65k, Jieba, THUOCL, phrase_pinyin, CC-CEDICT, modern corpus, curated
    extra_words = (
        set(google_word_max.keys())
        | set(jieba_freq.keys())
        | set(thuocl_scaled.keys())
        | core_phrases
        | cedict_words
        | set(curated_words.keys())
    )
    for w in extra_words:
        if not (2 <= len(w) <= 8) or not all(c in std_8105 for c in w):
            continue
        syls = curated_words[w][0] if w in curated_words else infer_word_pinyin(w)
        if not syls or len(syls) != len(w):
            continue
        candidate_pairs.setdefault((w, syls), 0)

    scored_multi: list[tuple[int, str, tuple[str, ...], bool]] = []
    known_word_freq: dict[str, int] = {ch: fr for (ch, _), fr in final_single_entries.items()}

    for (w, syls), fw_seed in candidate_pairs.items():
        fg = google_entries.get((w, syls), 0)
        fj_raw = jieba_freq.get(w, 0)
        fj = fj_raw * 22
        ft = thuocl_scaled.get(w, 0)
        fm_raw = modern_unigram.get(w, 0)
        fm = fm_raw * 42
        fc = curated_words.get(w, ((), 0))[1] if w in curated_words and curated_words[w][0] == syls else 0
        fab = abbrev_boost_words.get(w, 0)

        sources_present = sum([
            1 if fg > 0 else 0,
            1 if fw_seed > 0 else 0,
            1 if fj_raw >= 3 else 0,
            1 if ft > 0 else 0,
            1 if fm_raw >= 2 else 0,
            1 if w in core_phrases else 0,
            1 if w in cedict_words else 0,
        ])

        if fc == 0 and fg == 0 and fw_seed == 0 and ft == 0 and fm_raw == 0 and w not in core_phrases and w not in cedict_words:
            if fj_raw < 8:
                continue

        best_base = max(fg, fw_seed, fj, ft)
        if fm > 0 and best_base > 0:
            fused = int(max(fg, fw_seed, 0.55 * best_base + 0.50 * fm))
        elif fm > 0:
            fused = max(fm, 320 if sources_present >= 2 else 180)
        elif best_base > 0:
            if fg == 0 and fw_seed == 0 and fm_raw == 0 and ft == 0 and fj_raw < 8:
                fused = fj_raw * 18
            elif fg == 0 and fw_seed == 0 and fm_raw == 0 and ft == 0 and fj > 8000:
                fused = int(8000 + (fj - 8000) * 0.35)
            else:
                fused = best_base
        elif w in core_phrases and w in cedict_words:
            fused = 115
        elif w in core_phrases:
            fused = 85
        elif w in cedict_words:
            fused = 75
        else:
            continue

        fused = max(fused, fc, fab, 45)
        known_word_freq[w] = max(known_word_freq.get(w, 0), fused)
        scored_multi.append((fused, w, syls, (w, syls) in google_entries))

    # Add mixed Chinese-English terms (`B站`, `A股`, `UP主`, `P图`, `T恤`, `U盘`, `瞎BB`, etc.)
    for (w, mtoks), mfr in mixed_entries.items():
        scored_multi.append((mfr, w, mtoks, False))
        known_word_freq[w] = max(known_word_freq.get(w, 0), mfr)

    scored_multi.sort(key=lambda x: (-x[0], len(x[1]), x[1]))

    ext_rows: list[tuple[str, str, int]] = []
    kept_new_multi = 0
    upgraded_google = 0
    MAX_NEW_MULTI = 325_000

    for ch_key, fr in sorted(final_single_entries.items(), key=lambda kv: (-kv[1], kv[0][0])):
        w, syls = ch_key
        old_g = google_entries.get((w, syls), 0)
        if old_g == 0:
            ext_rows.append((w, "'".join(syls), fr))
        elif fr >= max(old_g + 1500, int(old_g * 1.40)):
            ext_rows.append((w, "'".join(syls), fr))
            upgraded_google += 1

    for fused, w, syls, in_google in scored_multi:
        old_g = google_entries.get((w, syls), 0)
        if in_google and old_g > 0:
            if fused >= max(old_g + 900, int(old_g * 1.30)):
                ext_rows.append((w, "'".join(syls), fused))
                upgraded_google += 1
        else:
            if kept_new_multi < MAX_NEW_MULTI:
                ext_rows.append((w, "'".join(syls), fused))
                kept_new_multi += 1

    ext_out_path = repo_root / "data" / "zh_lexicon_ext.tsv.gz"
    with gzip.open(ext_out_path, "wt", encoding="utf-8", compresslevel=9) as gz:
        gz.write("# Keyling Extended Simplified Chinese Lexicon (MIT / Apache-2.0 / CC-BY-4.0 Open Corpora)\n")
        gz.write("# Sources: Rime Wanxiang (CC-BY-4.0), mozillazg pinyin/phrase-pinyin (MIT), THUOCL (MIT), Jieba (MIT), Google AOSP (Apache-2.0)\n")
        gz.write("# Format: word\tpinyin_apostrophe\tcalibrated_freq\n")
        for w, py, fr in ext_rows:
            gz.write(f"{w}\t{py}\t{fr}\n")

    print(
        f"  Wrote {len(ext_rows):,} entries to {ext_out_path.name} "
        f"(new_multi={kept_new_multi:,}, upgraded_google={upgraded_google:,}, size={ext_out_path.stat().st_size / 1024:.1f} KB)"
    )

    print("[7/7] Calibrating 130,000 Statistical + Phrase-Transition Bigrams (`data/zh_bigrams.tsv.gz`)...")
    bigram_candidates: list[tuple[float, tuple[str, str], float]] = []

    for (a, b), cnt in modern_bigram.items():
        if cnt < 4:
            continue
        ca = modern_unigram[a]
        cb = modern_unigram[b]
        if ca < 4 or cb < 4:
            continue
        cond_p = cnt / (ca + 25.0)
        pmi = math.log((cnt * total_modern_tokens) / (float(ca) * float(cb) + 1.0))
        if pmi < 0.50 and cond_p < 0.045:
            continue
        capped_pmi = min(max(0.0, pmi), 5.2)
        selection_rank = (cnt ** 0.62) * (0.6 + capped_pmi * 0.55)
        weight = 1.10 + (math.log(cnt) * 0.92) + (capped_pmi * 0.42) + (min(0.40, cond_p) * 3.5)
        weight = round(max(1.40, min(8.85, weight)), 2)
        bigram_candidates.append((selection_rank, (a, b), weight))

    bigram_candidates.sort(key=lambda x: (-x[0], -x[2], x[1][0], x[1][1]))
    bigram_scores: dict[tuple[str, str], float] = {}
    for _, pair, w in bigram_candidates[:105_000]:
        bigram_scores[pair] = w

    # Harvest structural sub-phrase transition bigrams from high-weight 3..=6 char Wanxiang phrases
    # (e.g. `产品经理` -> `产品 -> 经理`, `没有任何` -> `没有 -> 任何`, `上下乱飞` -> `上下 -> 乱飞`, `定时更新` -> `定时 -> 更新`)
    structural_candidates: list[tuple[int, tuple[str, str], float]] = []
    for w, raw_wt in wx_word_max.items():
        if raw_wt < 700 or not (3 <= len(w) <= 6):
            continue
        splits = []
        if len(w) == 3:
            splits.extend([(w[:2], w[2:]), (w[:1], w[1:])])
        elif len(w) == 4:
            splits.append((w[:2], w[2:]))
        elif len(w) == 5:
            splits.extend([(w[:2], w[2:]), (w[:3], w[3:])])
        elif len(w) == 6:
            splits.extend([(w[:2], w[2:]), (w[:3], w[3:]), (w[:4], w[4:])])
        for a, b in splits:
            if known_word_freq.get(a, 0) >= 400 and known_word_freq.get(b, 0) >= 400:
                sw = round(min(7.80, max(2.20, 1.45 + math.log(raw_wt + 1.0) * 0.52)), 2)
                structural_candidates.append((raw_wt, (a, b), sw))

    structural_candidates.sort(key=lambda x: -x[0])
    for _, pair, sw in structural_candidates[:45_000]:
        if sw > bigram_scores.get(pair, 0.0):
            bigram_scores[pair] = sw

    curated_bigrams = [
        ("我", "觉得", 9.6), ("我觉得", "还是", 9.5), ("还是", "不够", 9.3),
        ("还是", "达不到", 9.6), ("达不到", "搜狗", 9.4), ("那种", "感觉", 9.7),
        ("的", "那种", 9.3), ("搜狗输入法", "的", 9.4), ("输入法", "的", 9.3),
        ("需要", "再次", 9.4), ("再次", "优化", 9.6), ("或者", "扩展", 9.3),
        ("扩展", "更多", 9.6), ("更多", "词库", 9.5), ("词库", "来源", 9.6),
        ("依旧", "需要", 9.5), ("需要", "定时", 9.4), ("定时", "更新", 9.7),
        ("候选词", "感觉", 9.4), ("候选词框", "在", 9.3), ("上下", "乱飞", 9.6),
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

    top_bigrams = sorted(bigram_scores.items(), key=lambda kv: (-kv[1], kv[0][0], kv[0][1]))[:130_000]
    bg_out_path = repo_root / "data" / "zh_bigrams.tsv.gz"
    with gzip.open(bg_out_path, "wt", encoding="utf-8", compresslevel=9) as gz:
        gz.write("# Keyling Statistical Simplified Chinese Bigram Language Model (Apache-2.0 / MIT / CC-BY-4.0 Open Corpora)\n")
        gz.write("# Format: prev_word\tnext_word\tweight\n")
        for (a, b), w in top_bigrams:
            gz.write(f"{a}\t{b}\t{w:.2f}\n")

    print(
        f"  Wrote {len(top_bigrams):,} statistical bigrams to {bg_out_path.name} "
        f"(size={bg_out_path.stat().st_size / 1024:.1f} KB)"
    )


if __name__ == "__main__":
    main()
