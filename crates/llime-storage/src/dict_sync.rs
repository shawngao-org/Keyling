use base64::Engine as _;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_GOOGLE_PINYIN_URL: &str =
    "https://android.googlesource.com/platform/packages/inputmethods/PinyinIME/+/refs/heads/main/jni/data/rawdict_utf16_65105_freq.txt?format=TEXT";

pub const DEFAULT_CEDICT_URL: &str =
    "https://www.mdbg.net/chinese/export/cedict/cedict_1_0_ts_utf-8_mdbg.txt.gz";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictSyncStatus {
    pub success: bool,
    pub message: String,
    pub google_path: String,
    pub cedict_path: String,
    pub synced_at_secs: u64,
}

pub fn default_dicts_dir() -> PathBuf {
    let base = dirs::data_local_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Keyling").join("dicts")
}

/// Locate the best available dictionary files:
/// 1. User's synced directory (`~/Library/Application Support/Keyling/dicts/`)
/// 2. Legacy synced directory (`~/Library/Application Support/LearnLanguageIME/dicts/`)
/// 3. App Bundle resources (`../Resources/data/synced/` relative to current executable)
/// 4. Local dev workspace (`data/synced/`)
pub fn resolve_dictionary_paths() -> (Option<PathBuf>, Option<PathBuf>) {
    let mut candidate_dirs = vec![default_dicts_dir()];
    if let Some(base) = dirs::data_local_dir().or_else(dirs::home_dir) {
        candidate_dirs.push(base.join("LearnLanguageIME").join("dicts"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(macos_dir) = exe.parent() {
            candidate_dirs.push(macos_dir.join("../Resources/data/synced"));
            // Support nested helper apps (e.g. Keyling.app/Contents/Helpers/KeylingPreferences.app/Contents/MacOS/...)
            candidate_dirs.push(macos_dir.join("../../../../Resources/data/synced"));
        }
    }
    candidate_dirs.push(PathBuf::from("data/synced"));

    let mut google_path = None;
    let mut cedict_path = None;

    for dir in candidate_dirs {
        if google_path.is_none() {
            for name in ["google_pinyin_65k.txt.gz", "google_pinyin_65k.txt"] {
                let p = dir.join(name);
                if p.exists() {
                    google_path = Some(p);
                    break;
                }
            }
        }
        if cedict_path.is_none() {
            for name in ["cedict_ts.u8.gz", "cedict_ts.u8"] {
                let p = dir.join(name);
                if p.exists() {
                    cedict_path = Some(p);
                    break;
                }
            }
        }
        if google_path.is_some() && cedict_path.is_some() {
            break;
        }
    }

    (google_path, cedict_path)
}

/// Download & convert official Google AOSP PinyinIME 65k dictionary and MDBG CC-CEDICT
/// asynchronously on a background Tokio worker. Never touches the main thread.
pub async fn sync_official_dictionaries(
    google_url: &str,
    cedict_url: &str,
    target_dir: &Path,
) -> Result<(PathBuf, PathBuf), String> {
    std::fs::create_dir_all(target_dir).map_err(|e| format!("create dicts dir failed: {}", e))?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .user_agent("Keyling/0.1")
        .build()
        .map_err(|e| e.to_string())?;

    // 1. Fetch Google AOSP PinyinIME rawdict (Gitiles base64-encoded UTF-16 -> UTF-8 gzipped)
    let google_out = target_dir.join("google_pinyin_65k.txt.gz");
    let g_resp = client
        .get(google_url)
        .send()
        .await
        .map_err(|e| format!("fetch Google Pinyin failed: {}", e))?;
    if !g_resp.status().is_success() {
        return Err(format!("Google Pinyin HTTP {}", g_resp.status()));
    }
    let g_bytes = g_resp.bytes().await.map_err(|e| e.to_string())?;
    let utf8_google = decode_google_rawdict(&g_bytes)?;
    write_gzip_atomic(&google_out, utf8_google.as_bytes())?;

    // 2. Fetch CC-CEDICT gzipped UTF-8 bilingual dictionary
    let cedict_out = target_dir.join("cedict_ts.u8.gz");
    let c_resp = client
        .get(cedict_url)
        .send()
        .await
        .map_err(|e| format!("fetch CC-CEDICT failed: {}", e))?;
    if !c_resp.status().is_success() {
        return Err(format!("CC-CEDICT HTTP {}", c_resp.status()));
    }
    let c_bytes = c_resp.bytes().await.map_err(|e| e.to_string())?;
    if c_bytes.len() >= 2 && c_bytes[0] == 0x1f && c_bytes[1] == 0x8b {
        write_bytes_atomic(&cedict_out, &c_bytes)?;
    } else {
        write_gzip_atomic(&cedict_out, &c_bytes)?;
    }

    Ok((google_out, cedict_out))
}

/// Decode Google AOSP Gitiles `?format=TEXT` (base64 of UTF-16LE/BE) or plain UTF-16/UTF-8 text.
fn decode_google_rawdict(raw: &[u8]) -> Result<String, String> {
    // Check if Gitiles base64-encoded payload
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

    // Detect UTF-16 BOM (LE: FF FE, BE: FE FF)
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
