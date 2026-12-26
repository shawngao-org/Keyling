use base64::Engine as _;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use llime_engine::parse_universal_chinese_lexicon_lines;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_GOOGLE_PINYIN_URL: &str =
    "https://android.googlesource.com/platform/packages/inputmethods/PinyinIME/+/refs/heads/main/jni/data/rawdict_utf16_65105_freq.txt?format=TEXT";

pub const DEFAULT_CEDICT_URL: &str =
    "https://www.mdbg.net/chinese/export/cedict/cedict_1_0_ts_utf-8_mdbg.txt.gz";

/// Rime Wanxiang daily-updated rolling Simplified Chinese lexicon bundle (CC-BY-4.0).
pub const DEFAULT_WANXIANG_NIGHTLY_URL: &str =
    "https://github.com/amzxyz/rime_wanxiang/releases/download/dict-nightly/base-dicts.zip";

/// Chinese Wikipedia / Wiktionary & live web-slang Pinyin lexicon releases API (`felixonmars/fcitx5-pinyin-zhwiki`).
pub const DEFAULT_ZHWIKI_RELEASES_API_URL: &str =
    "https://api.github.com/repos/felixonmars/fcitx5-pinyin-zhwiki/releases/latest";

/// Actively maintained MIT-licensed polyphone-disambiguated Chinese phrase Pinyin table (`mozillazg/phrase-pinyin-data`).
pub const DEFAULT_PHRASE_PINYIN_URL: &str =
    "https://raw.githubusercontent.com/mozillazg/phrase-pinyin-data/master/pinyin.txt";

pub const COMMUNITY_SYNCED_FILENAME: &str = "community_synced_lexicon.tsv.gz";

#[derive(Debug, Clone, Default)]
pub struct ResolvedDictionaryPaths {
    pub google_path: Option<PathBuf>,
    pub cedict_path: Option<PathBuf>,
    pub community_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictSyncStatus {
    pub success: bool,
    pub message: String,
    pub google_path: String,
    pub cedict_path: String,
    pub community_path: String,
    pub updated_sources: usize,
    pub total_sources: usize,
    pub community_entries: usize,
    pub synced_at_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CachedHttpMeta {
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    last_modified: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SyncMetadataStore {
    #[serde(default)]
    entries: HashMap<String, CachedHttpMeta>,
}

impl SyncMetadataStore {
    fn load(dir: &Path) -> Self {
        let p = dir.join("sync_metadata.json");
        std::fs::read_to_string(&p)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save(&self, dir: &Path) {
        let p = dir.join("sync_metadata.json");
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = write_bytes_atomic(&p, json.as_bytes());
        }
    }
}

pub fn default_dicts_dir() -> PathBuf {
    let base = dirs::data_local_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Keyling").join("dicts")
}

/// Locate the best available dictionary files across user Application Support, bundle Resources, and local workspace.
pub fn resolve_all_dictionary_paths() -> ResolvedDictionaryPaths {
    let mut candidate_dirs = vec![default_dicts_dir()];
    if let Some(base) = dirs::data_local_dir().or_else(dirs::home_dir) {
        candidate_dirs.push(base.join("LearnLanguageIME").join("dicts"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(macos_dir) = exe.parent() {
            candidate_dirs.push(macos_dir.join("../Resources/data/synced"));
            candidate_dirs.push(macos_dir.join("../../../../Resources/data/synced"));
        }
    }
    candidate_dirs.push(PathBuf::from("data/synced"));

    let mut out = ResolvedDictionaryPaths::default();
    for dir in candidate_dirs {
        if out.google_path.is_none() {
            for name in ["google_pinyin_65k.txt.gz", "google_pinyin_65k.txt"] {
                let p = dir.join(name);
                if p.exists() {
                    out.google_path = Some(p);
                    break;
                }
            }
        }
        if out.cedict_path.is_none() {
            for name in ["cedict_ts.u8.gz", "cedict_ts.u8"] {
                let p = dir.join(name);
                if p.exists() {
                    out.cedict_path = Some(p);
                    break;
                }
            }
        }
        if out.community_path.is_none() {
            let p = dir.join(COMMUNITY_SYNCED_FILENAME);
            if p.exists() {
                out.community_path = Some(p);
            }
        }
    }
    out
}

/// Backward-compatible tuple helper returning `(google_path, cedict_path)`.
pub fn resolve_dictionary_paths() -> (Option<PathBuf>, Option<PathBuf>) {
    let all = resolve_all_dictionary_paths();
    (all.google_path, all.cedict_path)
}

#[derive(Debug, Clone)]
pub struct MultiSourceSyncConfig {
    pub google_url: String,
    pub cedict_url: String,
    pub enable_wanxiang_nightly: bool,
    pub wanxiang_url: String,
    pub enable_zhwiki_slang: bool,
    pub zhwiki_api_url: String,
    pub enable_phrase_pinyin: bool,
    pub phrase_pinyin_url: String,
    pub custom_dict_urls: Vec<String>,
}

impl Default for MultiSourceSyncConfig {
    fn default() -> Self {
        Self {
            google_url: DEFAULT_GOOGLE_PINYIN_URL.to_string(),
            cedict_url: DEFAULT_CEDICT_URL.to_string(),
            enable_wanxiang_nightly: true,
            wanxiang_url: DEFAULT_WANXIANG_NIGHTLY_URL.to_string(),
            enable_zhwiki_slang: true,
            zhwiki_api_url: DEFAULT_ZHWIKI_RELEASES_API_URL.to_string(),
            enable_phrase_pinyin: true,
            phrase_pinyin_url: DEFAULT_PHRASE_PINYIN_URL.to_string(),
            custom_dict_urls: Vec::new(),
        }
    }
}

enum ConditionalFetchOutcome {
    NotModified,
    Downloaded(Vec<u8>),
}

async fn fetch_with_etag(
    client: &reqwest::Client,
    url: &str,
    cache_file_exists: bool,
    meta: &mut SyncMetadataStore,
) -> Result<ConditionalFetchOutcome, String> {
    let mut req = client.get(url);
    if cache_file_exists {
        if let Some(prev) = meta.entries.get(url) {
            if let Some(ref etag) = prev.etag {
                req = req.header(reqwest::header::IF_NONE_MATCH, etag);
            }
            if let Some(ref lm) = prev.last_modified {
                req = req.header(reqwest::header::IF_MODIFIED_SINCE, lm);
            }
        }
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("request {} failed: {}", url, e))?;
    if resp.status() == reqwest::StatusCode::NOT_MODIFIED && cache_file_exists {
        return Ok(ConditionalFetchOutcome::NotModified);
    }
    if !resp.status().is_success() {
        return Err(format!("HTTP {} for {}", resp.status(), url));
    }
    let new_etag = resp
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let new_lm = resp
        .headers()
        .get(reqwest::header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("read body {} failed: {}", url, e))?;
    meta.entries.insert(
        url.to_string(),
        CachedHttpMeta {
            etag: new_etag,
            last_modified: new_lm,
        },
    );
    Ok(ConditionalFetchOutcome::Downloaded(bytes.to_vec()))
}

/// Synchronize all enabled open-source Chinese Pinyin, slang, Wiktionary, bilingual, and user-custom
/// dictionary sources asynchronously off the main thread, using HTTP `ETag`/`Last-Modified` conditional
/// caching and fault-tolerant per-source isolation.
pub async fn sync_multi_source_dictionaries(
    cfg: &MultiSourceSyncConfig,
    target_dir: &Path,
) -> Result<DictSyncStatus, String> {
    std::fs::create_dir_all(target_dir).map_err(|e| format!("create dicts dir failed: {}", e))?;
    let raw_cache_dir = target_dir.join("sources_cache");
    std::fs::create_dir_all(&raw_cache_dir)
        .map_err(|e| format!("create sources_cache dir failed: {}", e))?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .user_agent("Keyling/0.7 (+https://github.com/shawngao-org/Keyling)")
        .build()
        .map_err(|e| e.to_string())?;

    let mut meta = SyncMetadataStore::load(target_dir);
    let mut ok_sources = 0usize;
    let mut total_sources = 0usize;
    let mut changed_community = false;
    let mut errors: Vec<String> = Vec::new();

    // 1. Official Google AOSP PinyinIME 65k (fault-isolated so mainland/offline mirror failures don't block other sources!)
    let google_out = target_dir.join("google_pinyin_65k.txt.gz");
    if !cfg.google_url.trim().is_empty() {
        total_sources += 1;
        match fetch_with_etag(&client, cfg.google_url.trim(), google_out.exists(), &mut meta).await
        {
            Ok(ConditionalFetchOutcome::NotModified) => {
                ok_sources += 1;
            }
            Ok(ConditionalFetchOutcome::Downloaded(g_bytes)) => match decode_google_rawdict(&g_bytes) {
                Ok(utf8_google) => {
                    if write_gzip_atomic(&google_out, utf8_google.as_bytes()).is_ok() {
                        ok_sources += 1;
                    }
                }
                Err(e) => errors.push(format!("Google Pinyin decode: {}", e)),
            },
            Err(e) => errors.push(format!("Google Pinyin: {}", e)),
        }
    }

    // 2. Official MDBG CC-CEDICT bilingual dictionary
    let cedict_out = target_dir.join("cedict_ts.u8.gz");
    if !cfg.cedict_url.trim().is_empty() {
        total_sources += 1;
        match fetch_with_etag(&client, cfg.cedict_url.trim(), cedict_out.exists(), &mut meta).await
        {
            Ok(ConditionalFetchOutcome::NotModified) => {
                ok_sources += 1;
            }
            Ok(ConditionalFetchOutcome::Downloaded(c_bytes)) => {
                let res = if c_bytes.len() >= 2 && c_bytes[0] == 0x1f && c_bytes[1] == 0x8b {
                    write_bytes_atomic(&cedict_out, &c_bytes)
                } else {
                    write_gzip_atomic(&cedict_out, &c_bytes)
                };
                match res {
                    Ok(()) => ok_sources += 1,
                    Err(e) => errors.push(format!("CC-CEDICT save: {}", e)),
                }
            }
            Err(e) => errors.push(format!("CC-CEDICT: {}", e)),
        }
    }

    // 3. Rime Wanxiang Rolling Nightly (`base-dicts.zip`, CC-BY-4.0 — updated daily!)
    let wanxiang_cache = raw_cache_dir.join("wanxiang_base_dicts.zip");
    if cfg.enable_wanxiang_nightly && !cfg.wanxiang_url.trim().is_empty() {
        total_sources += 1;
        match fetch_with_etag(
            &client,
            cfg.wanxiang_url.trim(),
            wanxiang_cache.exists(),
            &mut meta,
        )
        .await
        {
            Ok(ConditionalFetchOutcome::NotModified) => {
                ok_sources += 1;
            }
            Ok(ConditionalFetchOutcome::Downloaded(zbytes)) => {
                if write_bytes_atomic(&wanxiang_cache, &zbytes).is_ok() {
                    ok_sources += 1;
                    changed_community = true;
                }
            }
            Err(e) => errors.push(format!("Wanxiang Nightly: {}", e)),
        }
    }

    // 4. Chinese Wikipedia / Wiktionary & Web-Slang (`felixonmars/fcitx5-pinyin-zhwiki` latest release)
    let slang_cache = raw_cache_dir.join("zhwiki_web_slang.dict.yaml");
    let wikt_cache = raw_cache_dir.join("zhwiktionary.dict.yaml");
    if cfg.enable_zhwiki_slang && !cfg.zhwiki_api_url.trim().is_empty() {
        total_sources += 1;
        match sync_zhwiki_release_assets(
            &client,
            cfg.zhwiki_api_url.trim(),
            &slang_cache,
            &wikt_cache,
            &mut meta,
        )
        .await
        {
            Ok(did_change) => {
                ok_sources += 1;
                if did_change {
                    changed_community = true;
                }
            }
            Err(e) => errors.push(format!("zhwiki/web-slang: {}", e)),
        }
    }

    // 5. MIT `mozillazg/phrase-pinyin-data` (`pinyin.txt`)
    let phrase_py_cache = raw_cache_dir.join("phrase_pinyin.txt");
    if cfg.enable_phrase_pinyin && !cfg.phrase_pinyin_url.trim().is_empty() {
        total_sources += 1;
        match fetch_with_etag(
            &client,
            cfg.phrase_pinyin_url.trim(),
            phrase_py_cache.exists(),
            &mut meta,
        )
        .await
        {
            Ok(ConditionalFetchOutcome::NotModified) => {
                ok_sources += 1;
            }
            Ok(ConditionalFetchOutcome::Downloaded(pbytes)) => {
                if write_bytes_atomic(&phrase_py_cache, &pbytes).is_ok() {
                    ok_sources += 1;
                    changed_community = true;
                }
            }
            Err(e) => errors.push(format!("phrase-pinyin: {}", e)),
        }
    }

    // 6. Optional user-custom Rime `.dict.yaml` / `.tsv` / `.zip` subscription URLs
    let mut custom_caches: Vec<PathBuf> = Vec::new();
    for (idx, raw_url) in cfg.custom_dict_urls.iter().enumerate() {
        let u = raw_url.trim();
        if u.is_empty() {
            continue;
        }
        total_sources += 1;
        let ext = if u.ends_with(".zip") {
            "zip"
        } else if u.ends_with(".gz") {
            "gz"
        } else {
            "txt"
        };
        let cpath = raw_cache_dir.join(format!("custom_source_{}.{}", idx, ext));
        match fetch_with_etag(&client, u, cpath.exists(), &mut meta).await {
            Ok(ConditionalFetchOutcome::NotModified) => {
                ok_sources += 1;
                custom_caches.push(cpath);
            }
            Ok(ConditionalFetchOutcome::Downloaded(cbytes)) => {
                if write_bytes_atomic(&cpath, &cbytes).is_ok() {
                    ok_sources += 1;
                    changed_community = true;
                    custom_caches.push(cpath);
                }
            }
            Err(e) => {
                errors.push(format!("custom[{}]: {}", idx + 1, e));
                if cpath.exists() {
                    custom_caches.push(cpath);
                }
            }
        }
    }

    meta.save(target_dir);

    if ok_sources == 0 && total_sources > 0 {
        return Err(errors.join("; "));
    }

    // Compile / refresh `community_synced_lexicon.tsv.gz` whenever any community source updated or output is missing
    let community_out = target_dir.join(COMMUNITY_SYNCED_FILENAME);
    let community_entries = if changed_community || !community_out.exists() {
        compile_community_synced_lexicon(
            if cfg.enable_wanxiang_nightly && wanxiang_cache.exists() {
                Some(wanxiang_cache.as_path())
            } else {
                None
            },
            if cfg.enable_zhwiki_slang && slang_cache.exists() {
                Some(slang_cache.as_path())
            } else {
                None
            },
            if cfg.enable_zhwiki_slang && wikt_cache.exists() {
                Some(wikt_cache.as_path())
            } else {
                None
            },
            if cfg.enable_phrase_pinyin && phrase_py_cache.exists() {
                Some(phrase_py_cache.as_path())
            } else {
                None
            },
            &custom_caches,
            &community_out,
        )?
    } else {
        count_tsv_gz_lines(&community_out)
    };

    let resolved = resolve_all_dictionary_paths();
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let msg = if errors.is_empty() {
        format!(
            "已同步 {}/{} 个词库源（新增/更新扩展词条 {}）",
            ok_sources, total_sources, community_entries
        )
    } else {
        format!(
            "已同步 {}/{} 个词库源（部分源暂缓：{}）",
            ok_sources,
            total_sources,
            errors[0]
        )
    };

    Ok(DictSyncStatus {
        success: true,
        message: msg,
        google_path: resolved
            .google_path
            .unwrap_or(google_out)
            .display()
            .to_string(),
        cedict_path: resolved
            .cedict_path
            .unwrap_or(cedict_out)
            .display()
            .to_string(),
        community_path: community_out.display().to_string(),
        updated_sources: ok_sources,
        total_sources,
        community_entries,
        synced_at_secs: now_secs,
    })
}

/// Backward-compatible wrapper preserving `(google_out, cedict_out)` signature while also syncing multi-source feeds.
pub async fn sync_official_dictionaries(
    google_url: &str,
    cedict_url: &str,
    target_dir: &Path,
) -> Result<(PathBuf, PathBuf), String> {
    let cfg = MultiSourceSyncConfig {
        google_url: google_url.to_string(),
        cedict_url: cedict_url.to_string(),
        ..MultiSourceSyncConfig::default()
    };
    let st = sync_multi_source_dictionaries(&cfg, target_dir).await?;
    Ok((PathBuf::from(st.google_path), PathBuf::from(st.cedict_path)))
}

async fn sync_zhwiki_release_assets(
    client: &reqwest::Client,
    api_url: &str,
    slang_cache: &Path,
    wikt_cache: &Path,
    meta: &mut SyncMetadataStore,
) -> Result<bool, String> {
    let json_cache = slang_cache.with_file_name("zhwiki_release_latest.json");
    let release_json_bytes = match fetch_with_etag(client, api_url, json_cache.exists(), meta).await
    {
        Ok(ConditionalFetchOutcome::NotModified) if slang_cache.exists() => {
            return Ok(false);
        }
        Ok(ConditionalFetchOutcome::NotModified) => {
            std::fs::read(&json_cache).map_err(|e| e.to_string())?
        }
        Ok(ConditionalFetchOutcome::Downloaded(b)) => {
            let _ = write_bytes_atomic(&json_cache, &b);
            b
        }
        Err(e) => return Err(e),
    };

    let val: serde_json::Value =
        serde_json::from_slice(&release_json_bytes).map_err(|e| e.to_string())?;
    let mut slang_url: Option<String> = None;
    let mut wikt_url: Option<String> = None;
    if let Some(assets) = val.get("assets").and_then(|a| a.as_array()) {
        for asset in assets {
            let name = asset.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let dl = asset
                .get("browser_download_url")
                .and_then(|u| u.as_str())
                .unwrap_or("");
            if dl.is_empty() {
                continue;
            }
            if name.starts_with("web-slang-") && name.ends_with(".dict.yaml") {
                slang_url = Some(dl.to_string());
            } else if name.starts_with("zhwiktionary-") && name.ends_with(".dict.yaml") {
                wikt_url = Some(dl.to_string());
            }
        }
    }

    let mut did_change = false;
    if let Some(u) = slang_url {
        if let ConditionalFetchOutcome::Downloaded(b) =
            fetch_with_etag(client, &u, slang_cache.exists(), meta).await?
        {
            write_bytes_atomic(slang_cache, &b)?;
            did_change = true;
        }
    }
    if let Some(u) = wikt_url {
        if let ConditionalFetchOutcome::Downloaded(b) =
            fetch_with_etag(client, &u, wikt_cache.exists(), meta).await?
        {
            write_bytes_atomic(wikt_cache, &b)?;
            did_change = true;
        }
    }
    Ok(did_change)
}

/// Merge and calibrate downloaded multi-source dictionaries into a compact, fast-loading
/// `community_synced_lexicon.tsv.gz` (`word\tpinyin_apostrophe\tfreq`).
pub fn compile_community_synced_lexicon(
    wanxiang_zip: Option<&Path>,
    slang_yaml: Option<&Path>,
    wiktionary_yaml: Option<&Path>,
    phrase_pinyin_txt: Option<&Path>,
    custom_files: &[PathBuf],
    output_gz: &Path,
) -> Result<usize, String> {
    let mut merged: HashMap<(String, String), u32> = HashMap::with_capacity(128_000);

    let mut ingest_entry = |word: String, syls: Vec<String>, freq: u32| {
        if word.is_empty() || syls.is_empty() {
            return;
        }
        let py_apos = syls.join("'");
        merged
            .entry((word, py_apos))
            .and_modify(|f| *f = (*f).max(freq))
            .or_insert(freq);
    };

    // 1. Rime Wanxiang Nightly zip (`zi`, `jichu` high-weight + 5..8 char idioms/sayings, `duoyin`, `cuoyin`, `mixed`, `diming`, `mingren`, `yiren`)
    if let Some(zp) = wanxiang_zip {
        if let Ok(bytes) = std::fs::read(zp) {
            if let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(bytes)) {
                let table_specs: &[(&str, f64, u32, u32, u32)] = &[
                    // (filename, scale, default_freq, min_raw_weight_for_2_4, max_cap)
                    ("zi.dict.yaml", 1.0, 200, 30, u32::MAX),
                    ("jichu.dict.yaml", 2.3, 400, 1250, u32::MAX),
                    ("duoyin.dict.yaml", 3.5, 380, 5, u32::MAX),
                    ("cuoyin.dict.yaml", 0.7, 360, 1, 1_600),
                    ("mixed.dict.yaml", 10.0, 1_600, 1, 18_000),
                    ("diming.dict.yaml", 1.35, 360, 400, 32_000),
                    ("mingren.dict.yaml", 1.30, 360, 320, 28_000),
                    ("yiren.dict.yaml", 1.25, 360, 400, 24_000),
                ];
                for &(fname, scale, def_f, min_scaled_2_4, max_cap) in table_specs {
                    if let Ok(mut zf) = archive.by_name(fname) {
                        let mut text = String::new();
                        if zf.read_to_string(&mut text).is_ok() {
                            let is_jichu = fname == "jichu.dict.yaml";
                            for (w, syls, mut fr) in
                                parse_universal_chinese_lexicon_lines(&text, scale, def_f)
                            {
                                let char_len = w.chars().count();
                                if is_jichu {
                                    if char_len <= 4 && fr < min_scaled_2_4 {
                                        continue;
                                    }
                                    if char_len >= 5 {
                                        fr = fr.max(320);
                                    }
                                } else if fr < min_scaled_2_4 {
                                    continue;
                                }
                                ingest_entry(w, syls, fr.min(max_cap));
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Live Chinese Web Slang (`web-slang-*.dict.yaml` — modern internet memes & colloquialisms!)
    if let Some(sp) = slang_yaml {
        if let Ok(text) = read_any_text_file(sp) {
            for (w, syls, fr) in parse_universal_chinese_lexicon_lines(&text, 1.0, 2_400) {
                ingest_entry(w, syls, fr.max(1_800));
            }
        }
    }

    // 3. Chinese Wiktionary (`zhwiktionary-*.dict.yaml` — modern words, idioms & readings)
    if let Some(wp) = wiktionary_yaml {
        if let Ok(text) = read_any_text_file(wp) {
            for (w, syls, fr) in parse_universal_chinese_lexicon_lines(&text, 1.0, 380) {
                ingest_entry(w, syls, fr.clamp(220, 12_000));
            }
        }
    }

    // 4. MIT `mozillazg/phrase-pinyin-data` (`pinyin.txt`)
    if let Some(pp) = phrase_pinyin_txt {
        if let Ok(text) = read_any_text_file(pp) {
            for (w, syls, fr) in parse_universal_chinese_lexicon_lines(&text, 1.0, 260) {
                ingest_entry(w, syls, fr);
            }
        }
    }

    // 5. User-configured custom Rime `.dict.yaml` / `.tsv` / `.zip` files
    for cp in custom_files {
        let is_zip = cp
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("zip"))
            .unwrap_or(false);
        if is_zip {
            if let Ok(bytes) = std::fs::read(cp) {
                if let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(bytes)) {
                    for i in 0..archive.len() {
                        if let Ok(mut zf) = archive.by_index(i) {
                            let name = zf.name().to_string();
                            if name.ends_with(".yaml")
                                || name.ends_with(".tsv")
                                || name.ends_with(".txt")
                            {
                                let mut text = String::new();
                                if zf.read_to_string(&mut text).is_ok() {
                                    for (w, syls, fr) in
                                        parse_universal_chinese_lexicon_lines(&text, 1.5, 600)
                                    {
                                        ingest_entry(w, syls, fr);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        } else if let Ok(text) = read_any_text_file(cp) {
            for (w, syls, fr) in parse_universal_chinese_lexicon_lines(&text, 1.5, 600) {
                ingest_entry(w, syls, fr);
            }
        }
    }

    let mut rows: Vec<(String, String, u32)> = merged
        .into_iter()
        .map(|((w, py), f)| (w, py, f))
        .collect();
    rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));

    let mut out_buf = String::with_capacity(rows.len() * 24 + 128);
    out_buf.push_str("# Keyling Periodically Synced Multi-Source Community Lexicon\n");
    for (w, py, f) in &rows {
        out_buf.push_str(w);
        out_buf.push('\t');
        out_buf.push_str(py);
        out_buf.push('\t');
        out_buf.push_str(&f.to_string());
        out_buf.push('\n');
    }

    write_gzip_atomic(output_gz, out_buf.as_bytes())?;
    Ok(rows.len())
}

fn read_any_text_file(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        let mut dec = GzDecoder::new(&bytes[..]);
        let mut s = String::new();
        dec.read_to_string(&mut s).map_err(|e| e.to_string())?;
        Ok(s)
    } else {
        String::from_utf8(bytes).map_err(|e| e.to_string())
    }
}

fn count_tsv_gz_lines(path: &Path) -> usize {
    read_any_text_file(path)
        .map(|s| {
            s.lines()
                .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
                .count()
        })
        .unwrap_or(0)
}

/// Decode Google AOSP Gitiles `?format=TEXT` (base64 of UTF-16LE/BE) or plain UTF-16/UTF-8 text.
fn decode_google_rawdict(raw: &[u8]) -> Result<String, String> {
    let decoded_buf: Vec<u8> = if raw.iter().take(64).all(|&b| {
        b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=' || b == b'\n' || b == b'\r'
    }) {
        let compact: Vec<u8> = raw
            .iter()
            .copied()
            .filter(|b| !b.is_ascii_whitespace())
            .collect();
        base64::engine::general_purpose::STANDARD
            .decode(&compact)
            .unwrap_or_else(|_| raw.to_vec())
    } else {
        raw.to_vec()
    };

    if decoded_buf.len() >= 2 && decoded_buf[0] == 0xFF && decoded_buf[1] == 0xFE {
        let u16s: Vec<u16> = decoded_buf[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    if decoded_buf.len() >= 2 && decoded_buf[0] == 0xFE && decoded_buf[1] == 0xFF {
        let u16s: Vec<u16> = decoded_buf[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }

    String::from_utf8(decoded_buf).map_err(|e| format!("UTF-8 decode error: {}", e))
}

fn write_gzip_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(data).map_err(|e| e.to_string())?;
    let compressed = enc.finish().map_err(|e| e.to_string())?;
    std::fs::write(&tmp, compressed).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn write_bytes_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_multi_format_rime_yaml_phrase_pinyin_and_mixed_sources() {
        let tmp = std::env::temp_dir().join(format!(
            "keyling_dict_sync_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let slang = tmp.join("web-slang.dict.yaml");
        std::fs::write(
            &slang,
            "---\nname: web-slang\nversion: \"0.1\"\n...\n世界是个草台班子\tshi jie shi ge cao tai ban zi\nB站\tB zhan\n遥遥领先\tyáo yáo lǐng xiān\t3200\n",
        )
        .unwrap();

        let phrase_py = tmp.join("phrase.txt");
        std::fs::write(&phrase_py, "# comment\n开箱即用: kāi xiāng jí yòng\n").unwrap();

        let out_gz = tmp.join(COMMUNITY_SYNCED_FILENAME);
        let count = compile_community_synced_lexicon(
            None,
            Some(&slang),
            None,
            Some(&phrase_py),
            &[],
            &out_gz,
        )
        .unwrap();
        assert_eq!(count, 4);

        let lex = llime_engine::StaticLexicon::load_with_all_dicts(None, None, Some(&out_gz));
        let engine = llime_engine::LanguageEngine::from_lexicon(lex);
        let fuzzy = llime_engine::FuzzyPinyinConfig::default();

        let c1 = engine.query_chinese("shijieshigecaotaibanzi", &fuzzy, None, 1_000, 5);
        assert_eq!(c1[0].text, "世界是个草台班子");

        let c2 = engine.query_chinese("bzhan", &fuzzy, None, 1_000, 5);
        assert_eq!(c2[0].text, "B站");

        let c3 = engine.query_chinese("kaixiangjiyong", &fuzzy, None, 1_000, 5);
        assert_eq!(c3[0].text, "开箱即用");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn multi_source_etag_304_and_fault_isolation_sync_works() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let phrase_hits = Arc::new(AtomicUsize::new(0));
        let custom_hits = Arc::new(AtomicUsize::new(0));
        let phrase_hits_srv = Arc::clone(&phrase_hits);
        let custom_hits_srv = Arc::clone(&custom_hits);

        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let ph = Arc::clone(&phrase_hits_srv);
                let ch = Arc::clone(&custom_hits_srv);
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let has_etag_v1 = req
                        .lines()
                        .any(|l| l.to_ascii_lowercase().starts_with("if-none-match:") && l.contains("\"v1\""));

                    let resp = if first_line.contains("GET /phrase.txt") {
                        ph.fetch_add(1, Ordering::SeqCst);
                        if has_etag_v1 {
                            "HTTP/1.1 304 Not Modified\r\nETag: \"v1\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                        } else {
                            let body = "热词同步测试: rè cí tóng bù cè shì\n";
                            format!(
                                "HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                body.len(),
                                body
                            )
                        }
                    } else if first_line.contains("GET /custom.dict.yaml") {
                        ch.fetch_add(1, Ordering::SeqCst);
                        if has_etag_v1 {
                            "HTTP/1.1 304 Not Modified\r\nETag: \"v1\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                        } else {
                            let body = "---\nname: custom\n...\n云端新热梗\tyun duan xin re geng\t6800\n";
                            format!(
                                "HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                body.len(),
                                body
                            )
                        }
                    } else {
                        // Simulate one broken/unreachable upstream mirror (fault isolation check!)
                        "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                    };
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });

        let tmp = std::env::temp_dir().join(format!(
            "keyling_etag_sync_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let cfg = MultiSourceSyncConfig {
            google_url: format!("http://{}/broken_google", addr),
            cedict_url: String::new(),
            enable_wanxiang_nightly: false,
            wanxiang_url: String::new(),
            enable_zhwiki_slang: false,
            zhwiki_api_url: String::new(),
            enable_phrase_pinyin: true,
            phrase_pinyin_url: format!("http://{}/phrase.txt", addr),
            custom_dict_urls: vec![format!("http://{}/custom.dict.yaml", addr)],
        };

        // 1st sync: broken Google mirror is isolated; phrase.txt & custom.dict.yaml download & compile!
        let st1 = sync_multi_source_dictionaries(&cfg, &tmp).await.unwrap();
        assert!(st1.success);
        assert_eq!(st1.updated_sources, 2);
        assert_eq!(st1.total_sources, 3);
        assert_eq!(st1.community_entries, 2);
        assert!(tmp.join("sync_metadata.json").exists());

        // Verify hot-loaded engine immediately ranks both synced phrases at #1
        let lex = llime_engine::StaticLexicon::load_with_all_dicts(
            None,
            None,
            Some(&tmp.join(COMMUNITY_SYNCED_FILENAME)),
        );
        let engine = llime_engine::LanguageEngine::from_lexicon(lex);
        let fuzzy = llime_engine::FuzzyPinyinConfig::default();
        assert_eq!(
            engine.query_chinese("recitongbuceshi", &fuzzy, None, 1_000, 5)[0].text,
            "热词同步测试"
        );
        assert_eq!(
            engine.query_chinese("yunduanxinregeng", &fuzzy, None, 1_000, 5)[0].text,
            "云端新热梗"
        );

        // 2nd sync: server receives `If-None-Match: "v1"` and returns 304 Not Modified!
        let st2 = sync_multi_source_dictionaries(&cfg, &tmp).await.unwrap();
        assert!(st2.success);
        assert_eq!(st2.updated_sources, 2);
        assert_eq!(st2.community_entries, 2);
        assert_eq!(phrase_hits.load(Ordering::SeqCst), 2);
        assert_eq!(custom_hits.load(Ordering::SeqCst), 2);

        srv.abort();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
