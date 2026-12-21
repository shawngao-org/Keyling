use llime_core::{AppConfig, ImeRuntime, KeyEvent};
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::{Arc, Mutex};

/// Opaque handle owned by platform host (Swift / C++ / etc.).
pub struct LlimeHandle {
    runtime: Mutex<ImeRuntime>,
}

pub type LlimeAsyncCallback = extern "C" fn(ctx: *mut c_void, snapshot_json: *const c_char);

struct SendVoidPtr(*mut c_void);
unsafe impl Send for SendVoidPtr {}
unsafe impl Sync for SendVoidPtr {}

impl SendVoidPtr {
    #[inline]
    fn as_ptr(&self) -> *mut c_void {
        self.0
    }
}

fn to_c_string(s: String) -> *mut c_char {
    let sanitized = s.replace('\0', "");
    CString::new(sanitized)
        .unwrap_or_else(|_| CString::new("{}").unwrap())
        .into_raw()
}

unsafe fn from_c_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    CStr::from_ptr(ptr).to_str().ok()
}

#[no_mangle]
pub extern "C" fn llime_runtime_new() -> *mut LlimeHandle {
    let rt = ImeRuntime::new_default();
    Box::into_raw(Box::new(LlimeHandle {
        runtime: Mutex::new(rt),
    }))
}

#[no_mangle]
pub extern "C" fn llime_runtime_new_in_memory() -> *mut LlimeHandle {
    let rt = ImeRuntime::new_in_memory(AppConfig::default());
    Box::into_raw(Box::new(LlimeHandle {
        runtime: Mutex::new(rt),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn llime_runtime_free(handle: *mut LlimeHandle) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub unsafe extern "C" fn llime_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

#[no_mangle]
pub unsafe extern "C" fn llime_set_async_callback(
    handle: *mut LlimeHandle,
    ctx: *mut c_void,
    cb: Option<LlimeAsyncCallback>,
) {
    if handle.is_null() {
        return;
    }
    let Some(callback) = cb else {
        return;
    };
    let h = &*handle;
    let wrapped_ctx = SendVoidPtr(ctx);
    if let Ok(mut rt) = h.runtime.lock() {
        rt.set_async_callback(Arc::new(move |snapshot| {
            if let Ok(json) = serde_json::to_string(&snapshot) {
                if let Ok(cstr) = CString::new(json.replace('\0', "")) {
                    callback(wrapped_ctx.as_ptr(), cstr.as_ptr());
                }
            }
        }));
    }
}

#[no_mangle]
pub unsafe extern "C" fn llime_handle_key_json(
    handle: *mut LlimeHandle,
    key_event_json: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("{}".into());
    }
    let Some(input) = from_c_str(key_event_json) else {
        return to_c_string("{}".into());
    };
    let Ok(ev) = serde_json::from_str::<KeyEvent>(input) else {
        return to_c_string("{}".into());
    };
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("{}".into());
    };
    let resp = rt.handle_key(&ev);
    let json = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".into());
    to_c_string(json)
}

/// Zero-JSON-decode native C ABI fast-path for keystrokes.
/// `mods_mask` bits: 0 = shift, 1 = ctrl, 2 = alt, 3 = cmd.
#[no_mangle]
pub unsafe extern "C" fn llime_handle_key_fast(
    handle: *mut LlimeHandle,
    key: *const c_char,
    text: *const c_char,
    mods_mask: u8,
    is_modifier_tap: bool,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("{}".into());
    }
    let key_str = from_c_str(key).unwrap_or("");
    let text_str = from_c_str(text).unwrap_or("");
    let ev = KeyEvent {
        key: key_str.to_string(),
        text: text_str.to_string(),
        shift: (mods_mask & 1) != 0,
        ctrl: (mods_mask & 2) != 0,
        alt: (mods_mask & 4) != 0,
        cmd: (mods_mask & 8) != 0,
        is_modifier_tap,
    };
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("{}".into());
    };
    let resp = rt.handle_key(&ev);
    let json = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_get_snapshot_json(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("{}".into());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string("{}".into());
    };
    let json = serde_json::to_string(&rt.snapshot()).unwrap_or_else(|_| "{}".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_reset_composition(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("{}".into());
    }
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("{}".into());
    };
    rt.reset_composition();
    let json = serde_json::to_string(&rt.snapshot()).unwrap_or_else(|_| "{}".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_toggle_expand(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("{}".into());
    }
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("{}".into());
    };
    let snap = rt.toggle_expand_candidates();
    let json = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_select_candidate(
    handle: *mut LlimeHandle,
    abs_index: usize,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("{}".into());
    }
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("{}".into());
    };
    let resp = rt.select_candidate_by_index(abs_index);
    let json = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_get_config_json(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("{}".into());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string("{}".into());
    };
    let json = serde_json::to_string(&rt.config).unwrap_or_else(|_| "{}".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_update_config_json(
    handle: *mut LlimeHandle,
    config_json: *const c_char,
) -> bool {
    if handle.is_null() {
        return false;
    }
    let Some(s) = from_c_str(config_json) else {
        return false;
    };
    let Ok(cfg) = serde_json::from_str::<AppConfig>(s) else {
        return false;
    };
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return false;
    };
    rt.update_config(cfg);
    true
}

#[no_mangle]
pub unsafe extern "C" fn llime_get_active_theme_json(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("{}".into());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string("{}".into());
    };
    let json = serde_json::to_string(rt.active_theme()).unwrap_or_else(|_| "{}".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_list_themes_json(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("[]".into());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string("[]".into());
    };
    let json = serde_json::to_string(&rt.list_themes()).unwrap_or_else(|_| "[]".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_list_themes_full_json(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("[]".into());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string("[]".into());
    };
    let json = serde_json::to_string(&rt.list_themes_full()).unwrap_or_else(|_| "[]".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_get_themes_dir(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string(String::new());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string(String::new());
    };
    to_c_string(rt.themes_dir_path())
}

#[no_mangle]
pub unsafe extern "C" fn llime_reload_themes_json(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("[]".into());
    }
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("[]".into());
    };
    let json = serde_json::to_string(&rt.reload_themes()).unwrap_or_else(|_| "[]".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_import_theme_path(
    handle: *mut LlimeHandle,
    path: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string(r#"{"ok":false,"error":"null handle"}"#.into());
    }
    let Some(p) = from_c_str(path) else {
        return to_c_string(r#"{"ok":false,"error":"invalid path"}"#.into());
    };
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string(r#"{"ok":false,"error":"lock failed"}"#.into());
    };
    let resp = match rt.import_theme_from_path(p) {
        Ok(meta) => serde_json::json!({ "ok": true, "meta": meta }).to_string(),
        Err(err) => serde_json::json!({ "ok": false, "error": err }).to_string(),
    };
    to_c_string(resp)
}

#[no_mangle]
pub unsafe extern "C" fn llime_save_theme_json(
    handle: *mut LlimeHandle,
    theme_json: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string(r#"{"ok":false,"error":"null handle"}"#.into());
    }
    let Some(s) = from_c_str(theme_json) else {
        return to_c_string(r#"{"ok":false,"error":"invalid json"}"#.into());
    };
    let theme: llime_theme::ThemeDefinition = match serde_json::from_str(s) {
        Ok(t) => t,
        Err(e) => {
            return to_c_string(
                serde_json::json!({ "ok": false, "error": format!("主题 JSON 解析失败: {}", e) })
                    .to_string(),
            );
        }
    };
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string(r#"{"ok":false,"error":"lock failed"}"#.into());
    };
    let resp = match rt.save_custom_theme(theme) {
        Ok(meta) => serde_json::json!({ "ok": true, "meta": meta }).to_string(),
        Err(err) => serde_json::json!({ "ok": false, "error": err }).to_string(),
    };
    to_c_string(resp)
}

#[no_mangle]
pub unsafe extern "C" fn llime_delete_theme(
    handle: *mut LlimeHandle,
    theme_id: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string(r#"{"ok":false,"error":"null handle"}"#.into());
    }
    let Some(id) = from_c_str(theme_id) else {
        return to_c_string(r#"{"ok":false,"error":"invalid theme_id"}"#.into());
    };
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string(r#"{"ok":false,"error":"lock failed"}"#.into());
    };
    let resp = match rt.delete_theme(id) {
        Ok(()) => serde_json::json!({ "ok": true }).to_string(),
        Err(err) => serde_json::json!({ "ok": false, "error": err }).to_string(),
    };
    to_c_string(resp)
}

#[no_mangle]
pub unsafe extern "C" fn llime_export_theme_archive(
    handle: *mut LlimeHandle,
    theme_id: *const c_char,
    dest_path: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string(r#"{"ok":false,"error":"null handle"}"#.into());
    }
    let (Some(id), Some(dest)) = (from_c_str(theme_id), from_c_str(dest_path)) else {
        return to_c_string(r#"{"ok":false,"error":"invalid arguments"}"#.into());
    };
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string(r#"{"ok":false,"error":"lock failed"}"#.into());
    };
    let resp = match rt.export_theme_archive(id, dest) {
        Ok(()) => serde_json::json!({ "ok": true }).to_string(),
        Err(err) => serde_json::json!({ "ok": false, "error": err }).to_string(),
    };
    to_c_string(resp)
}

#[no_mangle]
pub unsafe extern "C" fn llime_reload_from_disk(handle: *mut LlimeHandle) -> bool {
    if handle.is_null() {
        return false;
    }
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return false;
    };
    rt.reload_from_disk();
    true
}

#[no_mangle]
pub unsafe extern "C" fn llime_list_plugins_json(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("[]".into());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string("[]".into());
    };
    let json = serde_json::to_string(&rt.list_plugins()).unwrap_or_else(|_| "[]".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_set_plugin_enabled(
    handle: *mut LlimeHandle,
    plugin_id: *const c_char,
    enabled: bool,
) -> bool {
    if handle.is_null() {
        return false;
    }
    let Some(id) = from_c_str(plugin_id) else {
        return false;
    };
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return false;
    };
    rt.set_plugin_enabled(id, enabled)
}

#[no_mangle]
pub unsafe extern "C" fn llime_set_plugin_secret(
    handle: *mut LlimeHandle,
    plugin_id: *const c_char,
    key: *const c_char,
    value: *const c_char,
) {
    if handle.is_null() {
        return;
    }
    let (Some(id), Some(k), Some(v)) = (from_c_str(plugin_id), from_c_str(key), from_c_str(value))
    else {
        return;
    };
    let h = &*handle;
    if let Ok(rt) = h.runtime.lock() {
        rt.set_plugin_secret(id, k, v);
    }
}

#[no_mangle]
pub unsafe extern "C" fn llime_list_vocab_json(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("[]".into());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string("[]".into());
    };
    let json = serde_json::to_string(&rt.list_vocab()).unwrap_or_else(|_| "[]".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_export_vocab_anki(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string(String::new());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string(String::new());
    };
    to_c_string(rt.export_vocab_anki())
}

#[no_mangle]
pub unsafe extern "C" fn llime_export_vocab_csv(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string(String::new());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string(String::new());
    };
    to_c_string(rt.export_vocab_csv())
}

#[no_mangle]
pub unsafe extern "C" fn llime_import_gboard_tsv(
    handle: *mut LlimeHandle,
    content: *const c_char,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let Some(s) = from_c_str(content) else {
        return 0;
    };
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return 0;
    };
    rt.import_gboard_tsv(s)
}

#[no_mangle]
pub unsafe extern "C" fn llime_export_gboard_tsv(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string(String::new());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string(String::new());
    };
    to_c_string(rt.export_gboard_tsv())
}

#[no_mangle]
pub unsafe extern "C" fn llime_clear_pending_auto_pair(handle: *mut LlimeHandle) {
    if handle.is_null() {
        return;
    }
    let h = &*handle;
    if let Ok(mut rt) = h.runtime.lock() {
        rt.clear_pending_auto_pair();
    }
}

#[no_mangle]
pub unsafe extern "C" fn llime_trigger_dict_sync(handle: *mut LlimeHandle) -> bool {
    if handle.is_null() {
        return false;
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return false;
    };
    rt.trigger_dict_sync_now()
}

#[no_mangle]
pub unsafe extern "C" fn llime_get_dict_stats_json(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("{}".into());
    }
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("{}".into());
    };
    let stats = rt.dict_stats();
    let json = serde_json::to_string(&stats).unwrap_or_else(|_| "{}".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_inject_external_translation(
    handle: *mut LlimeHandle,
    source_text: *const c_char,
    source_lang: *const c_char,
    target_lang: *const c_char,
    translation: *const c_char,
    provider_id: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("{}".into());
    }
    let (Some(src), Some(sl), Some(tl), Some(tr), Some(pid)) = (
        from_c_str(source_text),
        from_c_str(source_lang),
        from_c_str(target_lang),
        from_c_str(translation),
        from_c_str(provider_id),
    ) else {
        return to_c_string("{}".into());
    };
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("{}".into());
    };
    let snap = rt.inject_external_translation(src, sl, tl, tr, pid);
    let json = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_clipboard_list_json(handle: *mut LlimeHandle) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("[]".into());
    }
    let h = &*handle;
    let Ok(rt) = h.runtime.lock() else {
        return to_c_string("[]".into());
    };
    let json = serde_json::to_string(&rt.list_clipboard()).unwrap_or_else(|_| "[]".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_clipboard_record_json(
    handle: *mut LlimeHandle,
    content_type: *const c_char,
    text_content: *const c_char,
    image_path: *const c_char,
    source_app: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("[]".into());
    }
    let ct = from_c_str(content_type).unwrap_or("text");
    let txt = from_c_str(text_content).unwrap_or("");
    let img = from_c_str(image_path).unwrap_or("");
    let app = from_c_str(source_app).unwrap_or("");
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("[]".into());
    };
    let items = rt.record_clipboard(ct, txt, img, app);
    let json = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_clipboard_toggle_pin_json(
    handle: *mut LlimeHandle,
    id: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("[]".into());
    }
    let Some(item_id) = from_c_str(id) else {
        return to_c_string("[]".into());
    };
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("[]".into());
    };
    let items = rt.toggle_clipboard_pin(item_id);
    let json = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_clipboard_delete_json(
    handle: *mut LlimeHandle,
    id: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("[]".into());
    }
    let Some(item_id) = from_c_str(id) else {
        return to_c_string("[]".into());
    };
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("[]".into());
    };
    let items = rt.delete_clipboard_item(item_id);
    let json = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
    to_c_string(json)
}

#[no_mangle]
pub unsafe extern "C" fn llime_clipboard_clear_json(
    handle: *mut LlimeHandle,
    include_pinned: bool,
) -> *mut c_char {
    if handle.is_null() {
        return to_c_string("[]".into());
    }
    let h = &*handle;
    let Ok(mut rt) = h.runtime.lock() else {
        return to_c_string("[]".into());
    };
    let items = rt.clear_clipboard(include_pinned);
    let json = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
    to_c_string(json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_abi_roundtrip_handles_key_and_theme() {
        unsafe {
            let h = llime_runtime_new_in_memory();
            assert!(!h.is_null());

            let ev = CString::new(r#"{"key":"z","text":"z"}"#).unwrap();
            let resp_ptr = llime_handle_key_json(h, ev.as_ptr());
            let resp_str = CStr::from_ptr(resp_ptr).to_str().unwrap().to_string();
            llime_string_free(resp_ptr);
            assert!(resp_str.contains(r#""handled":true"#));

            let key_g = CString::new("g").unwrap();
            let fast_ptr = llime_handle_key_fast(h, key_g.as_ptr(), key_g.as_ptr(), 0, false);
            let fast_str = CStr::from_ptr(fast_ptr).to_str().unwrap().to_string();
            llime_string_free(fast_ptr);
            assert!(fast_str.contains(r#""handled":true"#));
            assert!(fast_str.contains(r#""preedit":"zg""#));

            let theme_ptr = llime_get_active_theme_json(h);
            let theme_str = CStr::from_ptr(theme_ptr).to_str().unwrap().to_string();
            llime_string_free(theme_ptr);
            assert!(theme_str.contains(r#""id":"default""#));

            llime_runtime_free(h);
        }
    }
}
