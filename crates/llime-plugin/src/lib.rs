use boa_engine::{Context, Source};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;

pub const BUILTIN_GOOGLE_PLUGIN_JSON: &str =
    include_str!("../../../plugins/google-translate.json");
pub const BUILTIN_MYMEMORY_PLUGIN_JSON: &str =
    include_str!("../../../plugins/mymemory-free.json");
pub const BUILTIN_OPENAI_PLUGIN_JSON: &str = include_str!("../../../plugins/openai-ai.json");
pub const BUILTIN_OLLAMA_PLUGIN_JSON: &str = include_str!("../../../plugins/ollama-local.json");
pub const BUILTIN_SAMPLE_JS_PLUGIN: &str = include_str!("../../../plugins/sample-custom.js");

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("network disabled by offline privacy gate")]
    NetworkBlocked,
    #[error("plugin parse error: {0}")]
    Parse(String),
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("js runtime error: {0}")]
    Js(String),
    #[error("plugin returned empty translation")]
    EmptyResult,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PluginKind {
    Traditional,
    Ai,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PluginRuntimeConfig {
    Http {
        method: String,
        url: String,
        #[serde(default)]
        headers: HashMap<String, String>,
        #[serde(default)]
        body_template: Option<String>,
        #[serde(default = "default_timeout_ms")]
        timeout_ms: u64,
        #[serde(default)]
        response_path: String,
    },
    Js {
        source_code: String,
    },
}

fn default_timeout_ms() -> u64 {
    2500
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: PluginKind,
    pub enabled: bool,
    #[serde(default = "default_priority")]
    pub priority: i32,
    #[serde(default = "default_true")]
    pub requires_network: bool,
    #[serde(default)]
    pub is_local_loopback: bool,
    pub runtime: PluginRuntimeConfig,
}

fn default_priority() -> i32 {
    50
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PluginTranslationOutput {
    pub translations: Vec<String>,
    pub ipa: String,
    pub pos: String,
    pub meaning: String,
    pub example: String,
    pub polished: Option<String>,
    pub grammar_note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginSecretsAndConfig {
    #[serde(default)]
    pub secrets: HashMap<String, String>,
    #[serde(default)]
    pub config: HashMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersistedPluginSettings {
    #[serde(default)]
    pub enabled_overrides: HashMap<String, bool>,
    #[serde(default)]
    pub settings: HashMap<String, PluginSecretsAndConfig>,
}

#[derive(Debug, Clone)]
pub struct PluginManager {
    plugins: Vec<PluginManifest>,
    /// plugin_id -> secrets & custom params
    settings: HashMap<String, PluginSecretsAndConfig>,
    http_client: reqwest::Client,
}

impl Default for PluginManager {
    fn default() -> Self {
        Self::with_builtins()
    }
}

impl PluginManager {
    pub fn default_plugins_dir() -> PathBuf {
        let base = dirs::config_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("Keyling").join("plugins")
    }

    pub fn default_settings_path() -> PathBuf {
        let base = dirs::config_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let target = base.join("Keyling").join("plugin_settings.json");
        if !target.exists() {
            let legacy = base.join("learn-language-ime").join("plugin_settings.json");
            if legacy.exists() {
                if let Some(parent) = target.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::copy(&legacy, &target);
            }
        }
        target
    }

    pub fn load_settings_file(&mut self, path: &Path) {
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let Ok(persisted) = serde_json::from_str::<PersistedPluginSettings>(&text) else {
            return;
        };
        for (id, enabled) in persisted.enabled_overrides {
            self.set_enabled(&id, enabled);
        }
        self.settings = persisted.settings;
    }

    pub fn save_settings_file(&self, path: &Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let persisted = PersistedPluginSettings {
            enabled_overrides: self
                .plugins
                .iter()
                .map(|p| (p.id.clone(), p.enabled))
                .collect(),
            settings: self.settings.clone(),
        };
        let json = serde_json::to_string_pretty(&persisted)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn reload_from_disk(&mut self, plugins_dir: &Path, settings_path: &Path) {
        self.plugins.clear();
        self.settings.clear();
        for raw in [
            BUILTIN_GOOGLE_PLUGIN_JSON,
            BUILTIN_MYMEMORY_PLUGIN_JSON,
            BUILTIN_OPENAI_PLUGIN_JSON,
            BUILTIN_OLLAMA_PLUGIN_JSON,
        ] {
            if let Ok(m) = serde_json::from_str::<PluginManifest>(raw) {
                self.register(m);
            }
        }
        if let Ok(js_manifest) = load_js_plugin_manifest(BUILTIN_SAMPLE_JS_PLUGIN) {
            self.register(js_manifest);
        }
        self.load_directory(plugins_dir);
        self.load_settings_file(settings_path);
    }

    pub fn with_builtins() -> Self {
        let mut mgr = Self {
            plugins: Vec::new(),
            settings: HashMap::new(),
            http_client: reqwest::Client::builder()
                .timeout(Duration::from_millis(4000))
                .build()
                .expect("failed to build reqwest client"),
        };
        for raw in [
            BUILTIN_GOOGLE_PLUGIN_JSON,
            BUILTIN_MYMEMORY_PLUGIN_JSON,
            BUILTIN_OPENAI_PLUGIN_JSON,
            BUILTIN_OLLAMA_PLUGIN_JSON,
        ] {
            if let Ok(m) = serde_json::from_str::<PluginManifest>(raw) {
                mgr.register(m);
            }
        }
        if let Ok(js_manifest) = load_js_plugin_manifest(BUILTIN_SAMPLE_JS_PLUGIN) {
            mgr.register(js_manifest);
        }
        mgr
    }

    pub fn load_directory(&mut self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "json" {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    if let Ok(manifest) = serde_json::from_str::<PluginManifest>(&text) {
                        self.register(manifest);
                    }
                }
            } else if ext == "js" {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    if let Ok(manifest) = load_js_plugin_manifest(&text) {
                        self.register(manifest);
                    }
                }
            }
        }
    }

    pub fn register(&mut self, manifest: PluginManifest) {
        if let Some(existing) = self.plugins.iter_mut().find(|p| p.id == manifest.id) {
            *existing = manifest;
        } else {
            self.plugins.push(manifest);
        }
        self.plugins.sort_by(|a, b| b.priority.cmp(&a.priority));
    }

    pub fn list(&self) -> &[PluginManifest] {
        &self.plugins
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> bool {
        if let Some(p) = self.plugins.iter_mut().find(|p| p.id == id) {
            p.enabled = enabled;
            true
        } else {
            false
        }
    }

    pub fn set_plugin_secret(&mut self, plugin_id: &str, key: &str, value: &str) {
        self.settings
            .entry(plugin_id.to_string())
            .or_default()
            .secrets
            .insert(key.to_string(), value.to_string());
    }

    pub fn set_plugin_config(&mut self, plugin_id: &str, key: &str, value: &str) {
        self.settings
            .entry(plugin_id.to_string())
            .or_default()
            .config
            .insert(key.to_string(), value.to_string());
    }

    /// Execute local (non-network) JS plugins synchronously in-memory.
    pub fn execute_offline_js_plugins(
        &self,
        kind: PluginKind,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Option<(String, PluginTranslationOutput)> {
        for plugin in &self.plugins {
            if !plugin.enabled || plugin.kind != kind || plugin.requires_network {
                continue;
            }
            if let PluginRuntimeConfig::Js { ref source_code } = plugin.runtime {
                if let Ok(out) = run_js_translate(source_code, text, source_lang, target_lang) {
                    if !out.translations.is_empty() {
                        return Some((plugin.id.clone(), out));
                    }
                }
            }
        }
        None
    }

    /// Execute enabled plugins for `kind` respecting the `network_enabled` privacy gate.
    pub async fn execute_plugins_async(
        &self,
        kind: PluginKind,
        text: &str,
        source_lang: &str,
        target_lang: &str,
        network_enabled: bool,
    ) -> Result<(String, PluginTranslationOutput), PluginError> {
        self.execute_plugins_with_hint_async(
            kind,
            text,
            "",
            source_lang,
            target_lang,
            network_enabled,
        )
        .await
    }

    /// Execute enabled plugins with optional pronunciation/polyphone disambiguation hint for AI LLMs.
    pub async fn execute_plugins_with_hint_async(
        &self,
        kind: PluginKind,
        text: &str,
        reading_hint: &str,
        source_lang: &str,
        target_lang: &str,
        network_enabled: bool,
    ) -> Result<(String, PluginTranslationOutput), PluginError> {
        let mut saw_network_blocked = false;
        for plugin in &self.plugins {
            if !plugin.enabled || plugin.kind != kind {
                continue;
            }
            // Enforce strict privacy gate: when offline, disallow network plugins
            // (and disallow all external HTTP sockets).
            if !network_enabled && (plugin.requires_network || matches!(plugin.runtime, PluginRuntimeConfig::Http { .. })) {
                saw_network_blocked = true;
                continue;
            }
            let res = match &plugin.runtime {
                PluginRuntimeConfig::Js { source_code } => {
                    run_js_translate(source_code, text, source_lang, target_lang)
                }
                PluginRuntimeConfig::Http {
                    method,
                    url,
                    headers,
                    body_template,
                    timeout_ms,
                    response_path,
                } => {
                    let cfg = self
                        .settings
                        .get(&plugin.id)
                        .cloned()
                        .unwrap_or_default();
                    self.execute_http_plugin(
                        method,
                        url,
                        headers,
                        body_template.as_deref(),
                        *timeout_ms,
                        response_path,
                        text,
                        reading_hint,
                        source_lang,
                        target_lang,
                        &cfg,
                    )
                    .await
                }
            };
            if let Ok(out) = res {
                if !out.translations.is_empty() {
                    return Ok((plugin.id.clone(), out));
                }
            }
        }
        if saw_network_blocked {
            Err(PluginError::NetworkBlocked)
        } else {
            Err(PluginError::EmptyResult)
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_http_plugin(
        &self,
        method: &str,
        url_tpl: &str,
        headers: &HashMap<String, String>,
        body_tpl: Option<&str>,
        timeout_ms: u64,
        response_path: &str,
        text: &str,
        reading_hint: &str,
        source_lang: &str,
        target_lang: &str,
        cfg: &PluginSecretsAndConfig,
    ) -> Result<PluginTranslationOutput, PluginError> {
        let url = render_template_with_hint(url_tpl, text, reading_hint, source_lang, target_lang, cfg);
        let req_method = match method.to_ascii_uppercase().as_str() {
            "POST" => reqwest::Method::POST,
            "PUT" => reqwest::Method::PUT,
            _ => reqwest::Method::GET,
        };
        let mut req = self
            .http_client
            .request(req_method, &url)
            .timeout(Duration::from_millis(timeout_ms));

        for (k, v) in headers {
            let rendered = render_template_with_hint(v, text, reading_hint, source_lang, target_lang, cfg);
            req = req.header(k, rendered);
        }
        if let Some(bt) = body_tpl {
            let body = render_template_with_hint(bt, text, reading_hint, source_lang, target_lang, cfg);
            req = req.body(body);
        }

        let resp = match req.send().await {
            Ok(r) => r,
            Err(_) => {
                // macOS system proxy (Clash/Surge/V2Ray) may have been toggled after Keyling launched;
                // build a fresh reqwest Client once to re-read live macOS SystemConfiguration proxy settings!
                let fresh_client = reqwest::Client::builder()
                    .timeout(Duration::from_millis(timeout_ms))
                    .build()?;
                let mut retry_req = fresh_client
                    .request(
                        match method.to_ascii_uppercase().as_str() {
                            "POST" => reqwest::Method::POST,
                            "PUT" => reqwest::Method::PUT,
                            _ => reqwest::Method::GET,
                        },
                        &url,
                    )
                    .timeout(Duration::from_millis(timeout_ms));
                for (k, v) in headers {
                    let rendered = render_template_with_hint(v, text, reading_hint, source_lang, target_lang, cfg);
                    retry_req = retry_req.header(k, rendered);
                }
                if let Some(bt) = body_tpl {
                    let body = render_template_with_hint(bt, text, reading_hint, source_lang, target_lang, cfg);
                    retry_req = retry_req.body(body);
                }
                retry_req.send().await?
            }
        };
        if !resp.status().is_success() {
            return Err(PluginError::Parse(format!("HTTP {}", resp.status())));
        }
        let body_text = resp.text().await?;
        let extracted = extract_response(&body_text, response_path)?;
        parse_translation_payload(&extracted)
    }
}

/// Extract plugin metadata from a JS plugin's global `pluginMeta` object.
pub fn load_js_plugin_manifest(source_code: &str) -> Result<PluginManifest, PluginError> {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(10_000);
    ctx.runtime_limits_mut().set_recursion_limit(64);
    ctx.eval(Source::from_bytes(source_code))
        .map_err(|e| PluginError::Js(e.to_string()))?;
    let meta_json = ctx
        .eval(Source::from_bytes("JSON.stringify(pluginMeta)"))
        .map_err(|e| PluginError::Js(e.to_string()))?
        .to_string(&mut ctx)
        .map_err(|e| PluginError::Js(e.to_string()))?
        .to_std_string_escaped();

    #[derive(Deserialize)]
    struct JsMeta {
        id: String,
        name: String,
        version: String,
        kind: PluginKind,
        #[serde(default = "default_true")]
        enabled: bool,
        #[serde(default = "default_priority")]
        priority: i32,
        #[serde(default)]
        requires_network: bool,
    }
    let meta: JsMeta = serde_json::from_str(&meta_json)
        .map_err(|e| PluginError::Parse(format!("invalid pluginMeta: {}", e)))?;

    Ok(PluginManifest {
        id: meta.id,
        name: meta.name,
        version: meta.version,
        kind: meta.kind,
        enabled: meta.enabled,
        priority: meta.priority,
        requires_network: meta.requires_network,
        is_local_loopback: false,
        runtime: PluginRuntimeConfig::Js {
            source_code: source_code.to_string(),
        },
    })
}

/// Execute `translate(text, sourceLang, targetLang)` in a sandboxed `boa_engine` JS context.
pub fn run_js_translate(
    source_code: &str,
    text: &str,
    source_lang: &str,
    target_lang: &str,
) -> Result<PluginTranslationOutput, PluginError> {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(10_000);
    ctx.runtime_limits_mut().set_recursion_limit(64);

    ctx.eval(Source::from_bytes(source_code))
        .map_err(|e| PluginError::Js(e.to_string()))?;

    let call_code = format!(
        "String(translate({}, {}, {}) || '')",
        serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into()),
        serde_json::to_string(source_lang).unwrap_or_else(|_| "\"zh-CN\"".into()),
        serde_json::to_string(target_lang).unwrap_or_else(|_| "\"en\"".into()),
    );
    let raw = ctx
        .eval(Source::from_bytes(&call_code))
        .map_err(|e| PluginError::Js(e.to_string()))?
        .to_string(&mut ctx)
        .map_err(|e| PluginError::Js(e.to_string()))?
        .to_std_string_escaped();

    if raw.trim().is_empty() {
        return Err(PluginError::EmptyResult);
    }
    parse_translation_payload(&raw)
}

pub fn render_template(
    tpl: &str,
    text: &str,
    source_lang: &str,
    target_lang: &str,
    cfg: &PluginSecretsAndConfig,
) -> String {
    render_template_with_hint(tpl, text, "", source_lang, target_lang, cfg)
}

pub fn render_template_with_hint(
    tpl: &str,
    text: &str,
    reading_hint: &str,
    source_lang: &str,
    target_lang: &str,
    cfg: &PluginSecretsAndConfig,
) -> String {
    let encoded = urlencoding::encode(text);
    let json_escaped = serde_json::to_string(text)
        .unwrap_or_else(|_| "\"\"".into())
        .trim_matches('"')
        .to_string();
    let hint_json = serde_json::to_string(reading_hint)
        .unwrap_or_else(|_| "\"\"".into())
        .trim_matches('"')
        .to_string();

    let mut out = tpl
        .replace("{{text_urlencoded}}", &encoded)
        .replace("{{text_json}}", &json_escaped)
        .replace("{{text}}", text)
        .replace("{{reading_hint_json}}", &hint_json)
        .replace("{{reading_hint}}", reading_hint)
        .replace("{{source_lang}}", source_lang)
        .replace("{{target_lang}}", target_lang);

    // Resolve {{secret.key}} and {{config.key|default}}
    while let Some(start) = out.find("{{") {
        let Some(end_rel) = out[start + 2..].find("}}") else {
            break;
        };
        let end = start + 2 + end_rel;
        let expr = &out[start + 2..end];
        let (key_part, default_part) = match expr.split_once('|') {
            Some((k, d)) => (k.trim(), d.trim()),
            None => (expr.trim(), ""),
        };
        let replacement = if let Some(sk) = key_part.strip_prefix("secret.") {
            cfg.secrets
                .get(sk)
                .cloned()
                .unwrap_or_else(|| default_part.to_string())
        } else if let Some(ck) = key_part.strip_prefix("config.") {
            cfg.config
                .get(ck)
                .cloned()
                .unwrap_or_else(|| default_part.to_string())
        } else {
            default_part.to_string()
        };
        out.replace_range(start..end + 2, &replacement);
    }
    out
}

pub fn extract_response(raw_body: &str, dot_path: &str) -> Result<String, PluginError> {
    if dot_path.trim().is_empty() {
        return Ok(raw_body.trim().to_string());
    }
    let val: serde_json::Value =
        serde_json::from_str(raw_body).map_err(|e| PluginError::Parse(e.to_string()))?;

    // Support wildcard array join (e.g. Google Translate multi-clause path `0.*.0`)
    let segs: Vec<&str> = dot_path.split('.').collect();
    if let Some(star_pos) = segs.iter().position(|&s| s == "*") {
        let mut cur = &val;
        for seg in &segs[..star_pos] {
            cur = step_json(cur, seg)?;
        }
        let arr = cur
            .as_array()
            .ok_or_else(|| PluginError::Parse("wildcard expects JSON array".into()))?;
        let mut joined = String::new();
        for item in arr {
            let mut sub = item;
            let mut ok = true;
            for seg in &segs[star_pos + 1..] {
                match step_json(sub, seg) {
                    Ok(next) => sub = next,
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                if let Some(s) = sub.as_str() {
                    joined.push_str(s);
                }
            }
        }
        let res = joined.trim().to_string();
        if res.is_empty() {
            return Err(PluginError::EmptyResult);
        }
        return Ok(res);
    }

    let mut cur = &val;
    for seg in segs {
        cur = step_json(cur, seg)?;
    }
    match cur {
        serde_json::Value::String(s) => Ok(s.trim().to_string()),
        other => Ok(other.to_string()),
    }
}

fn step_json<'a>(cur: &'a serde_json::Value, seg: &str) -> Result<&'a serde_json::Value, PluginError> {
    if let Ok(idx) = seg.parse::<usize>() {
        cur.get(idx)
            .ok_or_else(|| PluginError::Parse(format!("missing array index {}", idx)))
    } else {
        cur.get(seg)
            .ok_or_else(|| PluginError::Parse(format!("missing key {}", seg)))
    }
}

pub fn parse_translation_payload(raw: &str) -> Result<PluginTranslationOutput, PluginError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(PluginError::EmptyResult);
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper.starts_with("MYMEMORY WARNING")
        || upper.contains("INVALID LANGUAGE PAIR")
        || upper.starts_with("QUERY LENGTH LIMIT EXCEEDED")
    {
        return Err(PluginError::EmptyResult);
    }
    // Check if the payload itself is structured JSON (Google `dj=1` dictionary+MT, AI JSON, or JS plugin)
    let json_candidate = extract_markdown_json_block(trimmed);
    if json_candidate.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(json_candidate) {
            // 1. Google Translate `dj=1` structured response (`sentences` + `dict` + `alternative_translations` + `translit`)
            if let Some(sentences) = v.get("sentences").and_then(|x| x.as_array()) {
                let mut primary = String::new();
                let mut translit = String::new();
                for item in sentences {
                    if let Some(t) = item.get("trans").and_then(|x| x.as_str()) {
                        primary.push_str(t);
                    }
                    if let Some(rm) = item.get("translit").and_then(|x| x.as_str()) {
                        if !rm.trim().is_empty() {
                            if !translit.is_empty() {
                                translit.push(' ');
                            }
                            translit.push_str(rm.trim());
                        }
                    }
                }
                let primary_trimmed = primary.trim().to_string();
                let mut translations: Vec<String> = Vec::new();
                if !primary_trimmed.is_empty() {
                    translations.push(primary_trimmed.clone());
                }

                let mut pos = String::new();
                if let Some(dict_arr) = v.get("dict").and_then(|x| x.as_array()) {
                    for d_entry in dict_arr {
                        if pos.is_empty() {
                            if let Some(p) = d_entry.get("pos").and_then(|x| x.as_str()) {
                                pos = p.trim().to_string();
                            }
                        }
                        if let Some(terms) = d_entry.get("terms").and_then(|x| x.as_array()) {
                            for term in terms {
                                if let Some(s) = term.as_str() {
                                    let st = s.trim();
                                    if !st.is_empty()
                                        && !translations.iter().any(|e| e.eq_ignore_ascii_case(st))
                                    {
                                        translations.push(st.to_string());
                                        if translations.len() >= 5 {
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                        if translations.len() >= 5 {
                            break;
                        }
                    }
                }

                // Single-phrase alternative translations (for non-English targets like Japanese/Korean/French/German)
                if translations.len() < 4 {
                    if let Some(alt_arr) = v.get("alternative_translations").and_then(|x| x.as_array()) {
                        if alt_arr.len() == 1 {
                            if let Some(alts) = alt_arr[0].get("alternative").and_then(|x| x.as_array()) {
                                for alt in alts {
                                    if let Some(w) = alt.get("word_postproc").and_then(|x| x.as_str()) {
                                        let wt = w.trim();
                                        if !wt.is_empty()
                                            && !translations.iter().any(|e| e.eq_ignore_ascii_case(wt))
                                        {
                                            translations.push(wt.to_string());
                                            if translations.len() >= 4 {
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                if !translations.is_empty() {
                    let ipa = if !translit.is_empty()
                        && !translit.eq_ignore_ascii_case(&translations[0])
                    {
                        translit
                    } else {
                        String::new()
                    };
                    return Ok(PluginTranslationOutput {
                        translations,
                        ipa,
                        pos,
                        ..Default::default()
                    });
                }
            }

            // 2. AI or JS structured JSON payload (`translation` / `translations`)
            let mut translations = Vec::new();
            if let Some(t) = v.get("translation").and_then(|x| x.as_str()) {
                if !t.trim().is_empty() {
                    translations.push(t.trim().to_string());
                }
            }
            if let Some(arr) = v.get("translations").and_then(|x| x.as_array()) {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        let st = s.trim();
                        if !st.is_empty() && !translations.iter().any(|e| e.eq_ignore_ascii_case(st)) {
                            translations.push(st.to_string());
                        }
                    }
                }
            }
            if !translations.is_empty() {
                return Ok(PluginTranslationOutput {
                    translations,
                    ipa: v
                        .get("ipa")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    pos: v
                        .get("pos")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    meaning: v
                        .get("meaning")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    example: v
                        .get("example")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    polished: v
                        .get("polish")
                        .or_else(|| v.get("polished"))
                        .and_then(|x| x.as_str())
                        .map(|s| s.to_string())
                        .filter(|s| !s.is_empty()),
                    grammar_note: v
                        .get("grammar_note")
                        .and_then(|x| x.as_str())
                        .map(|s| s.to_string())
                        .filter(|s| !s.is_empty()),
                });
            }
        }
    }

    Ok(PluginTranslationOutput {
        translations: vec![trimmed.to_string()],
        ..Default::default()
    })
}

/// Strip optional ```json ... ``` markdown code fences often wrapped by OpenAI-compatible LLMs!
fn extract_markdown_json_block(raw: &str) -> &str {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix("```") {
        let after_lang = rest
            .strip_prefix("json")
            .or_else(|| rest.strip_prefix("JSON"))
            .unwrap_or(rest)
            .trim_start();
        if let Some(end) = after_lang.rfind("```") {
            return after_lang[..end].trim();
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_builtin_manifests_and_executes_sandboxed_js_plugin() {
        let mgr = PluginManager::with_builtins();
        assert!(mgr.list().len() >= 4);

        let hit = mgr
            .execute_offline_js_plugins(PluginKind::Traditional, "你好世界", "zh-CN", "en")
            .expect("sample JS plugin should match 你好世界");
        assert_eq!(hit.0, "sample-js-phrasebook");
        assert_eq!(hit.1.translations[0], "Hello, World!");
        assert_eq!(hit.1.ipa, "/həˈloʊ wɜːrld/");
    }

    #[test]
    fn template_and_json_path_extraction_works() {
        let mut cfg = PluginSecretsAndConfig::default();
        cfg.secrets.insert("api_key".into(), "sk-test-123".into());
        let url = render_template(
            "{{config.base_url|https://api.openai.com/v1}}/chat?q={{text_urlencoded}}",
            "中国",
            "zh-CN",
            "en",
            &cfg,
        );
        assert_eq!(
            url,
            "https://api.openai.com/v1/chat?q=%E4%B8%AD%E5%9B%BD"
        );

        let google_mock = r#"[[["Hello, ","你好，",null,null,1],["let me try","我来试试",null,null,1]],null,"zh-CN"]"#;
        let extracted = extract_response(google_mock, "0.*.0").unwrap();
        assert_eq!(extracted, "Hello, let me try");
    }

    #[test]
    fn offline_privacy_gate_blocks_http_plugins() {
        let mgr = PluginManager::with_builtins();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let res = rt.block_on(mgr.execute_plugins_async(
            PluginKind::Traditional,
            "未收录的句子",
            "zh-CN",
            "en",
            false, // network OFF!
        ));
        assert!(matches!(res, Err(PluginError::NetworkBlocked)));
    }

    #[test]
    fn parses_google_dj1_dictionary_translit_and_fenced_ai_json() {
        let dj1_ja = r#"{"sentences":[{"trans":"音楽","orig":"音乐","backend":10},{"translit":"Ongaku","src_translit":"Yīnyuè"}],"src":"zh-CN"}"#;
        let out_ja = parse_translation_payload(dj1_ja).unwrap();
        assert_eq!(out_ja.translations, vec!["音楽"]);
        assert_eq!(out_ja.ipa, "Ongaku");

        let dj1_en = r#"{"sentences":[{"trans":"music","orig":"音乐","backend":10},{"src_translit":"Yīnyuè"}],"dict":[{"pos":"名词","terms":["music","musical","melody"]}]}"#;
        let out_en = parse_translation_payload(dj1_en).unwrap();
        assert_eq!(out_en.translations, vec!["music", "musical", "melody"]);
        assert_eq!(out_en.pos, "名词");
        assert!(out_en.ipa.is_empty());

        let dj1_alt = r#"{"sentences":[{"trans":"幸福","orig":"快乐"},{"translit":"Kōfuku"}],"alternative_translations":[{"src_phrase":"快乐","alternative":[{"word_postproc":"幸福"},{"word_postproc":"しあわせ"}]}]}"#;
        let out_alt = parse_translation_payload(dj1_alt).unwrap();
        assert_eq!(out_alt.translations, vec!["幸福", "しあわせ"]);
        assert_eq!(out_alt.ipa, "Kōfuku");

        let fenced_ai = "```json\n{\"translation\":\"music\",\"translations\":[\"music\",\"melody\"],\"ipa\":\"/ˈmjuːzɪk/\",\"pos\":\"n.\"}\n```";
        let out_ai = parse_translation_payload(fenced_ai).unwrap();
        assert_eq!(out_ai.translations, vec!["music", "melody"]);
        assert_eq!(out_ai.ipa, "/ˈmjuːzɪk/");
        assert_eq!(out_ai.pos, "n.");

        let cfg = PluginSecretsAndConfig::default();
        let rendered = render_template_with_hint(
            "{\"content\":\"{{text_json}}{{reading_hint_json}}\"}",
            "乐",
            " (Mandarin pronunciation: [yuè]; sense: 音乐)",
            "zh-CN",
            "ja",
            &cfg,
        );
        assert!(rendered.contains("乐 (Mandarin pronunciation: [yuè]; sense: 音乐)"));
    }
}
