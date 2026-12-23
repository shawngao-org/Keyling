import Foundation
import CLlimeCore

// MARK: - Codable DTOs matching Rust llime-core / llime-theme / llime-plugin / llime-storage

struct KeyEventDTO: Codable {
    var key: String
    var text: String = ""
    var shift: Bool = false
    var ctrl: Bool = false
    var alt: Bool = false
    var cmd: Bool = false
    var is_modifier_tap: Bool = false
}

struct UiCandidateDTO: Codable, Identifiable {
    var id: String { "\(index)-\(text)-\(is_target_language)" }
    let index: Int
    let text: String
    let annotation: String
    let is_target_language: Bool
    let is_in_vocab: Bool
}

struct UiTranslationPreviewDTO: Codable {
    let source_word: String
    let primary_translation: String
    let all_translations: [String]
    let ipa: String
    let pos: String
    let meaning: String
    let example: String
    let polished: String?
    let grammar_note: String?
    let provider_id: String
    let is_offline_fallback: Bool
}

struct UiSnapshotDTO: Codable {
    let visible: Bool
    let preedit: String
    let display_preedit: String
    let preedit_cursor: Int
    let display_preedit_cursor: Int
    let input_mode: String
    let source_lang: String
    let translation_mode: String
    let learning_target_lang: String
    let target_language_focused: Bool
    let expanded: Bool
    let orientation: String
    let candidates: [UiCandidateDTO]
    let all_candidate_count: Int
    let selected_index: Int
    let page: Int
    let page_size: Int
    let grid_columns: Int
    let total_pages: Int
    let translation_preview: UiTranslationPreviewDTO?
    let translation_status: String
    let pinyin_scheme: String
    let show_learning_card: Bool
    let is_current_in_vocab: Bool
    let network_enabled: Bool
    let active_theme_id: String
    let status_toast: String?
    let tab_shortcut_label: String
    let vocab_shortcut_label: String
    let selected_candidate_reading: String?
    let selected_translation_query: String?
    let selected_translation_query_lang: String?
}

struct DictStatsDTO: Codable {
    let lexicon_entries: Int
    let bilingual_entries: Int
    let last_sync_secs: UInt64
    let auto_sync_enabled: Bool
    let sync_interval_hours: UInt64
    let sync_status_message: String
}

struct KeyResponseDTO: Codable {
    let handled: Bool
    let commit_text: String?
    let move_cursor_left: UInt32
    let delete_forward: UInt32
    let snapshot: UiSnapshotDTO
}

struct FuzzyPinyinConfigDTO: Codable {
    var enabled: Bool
    var z_zh: Bool
    var c_ch: Bool
    var s_sh: Bool
    var l_n: Bool
    var f_h: Bool
    var r_l: Bool
    var an_ang: Bool
    var en_eng: Bool
    var in_ing: Bool
    var ian_iang: Bool
    var uan_uang: Bool
}

struct ShortcutConfigDTO: Codable {
    var switch_language: String
    var toggle_target_language: String
    var toggle_vocab_bookmark: String
    var toggle_translation_mode: String
    var toggle_expand_candidates: String
    var toggle_punctuation: String
    var open_clipboard: String

    init(
        switch_language: String,
        toggle_target_language: String,
        toggle_vocab_bookmark: String,
        toggle_translation_mode: String,
        toggle_expand_candidates: String,
        toggle_punctuation: String,
        open_clipboard: String = "Ctrl+Shift+V"
    ) {
        self.switch_language = switch_language
        self.toggle_target_language = toggle_target_language
        self.toggle_vocab_bookmark = toggle_vocab_bookmark
        self.toggle_translation_mode = toggle_translation_mode
        self.toggle_expand_candidates = toggle_expand_candidates
        self.toggle_punctuation = toggle_punctuation
        self.open_clipboard = open_clipboard
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch_language = try c.decode(String.self, forKey: .switch_language)
        toggle_target_language = try c.decode(String.self, forKey: .toggle_target_language)
        toggle_vocab_bookmark = try c.decode(String.self, forKey: .toggle_vocab_bookmark)
        toggle_translation_mode = try c.decode(String.self, forKey: .toggle_translation_mode)
        toggle_expand_candidates = try c.decode(String.self, forKey: .toggle_expand_candidates)
        toggle_punctuation = try c.decode(String.self, forKey: .toggle_punctuation)
        open_clipboard = try c.decodeIfPresent(String.self, forKey: .open_clipboard) ?? "Ctrl+Shift+V"
    }
}

struct ClipboardItemDTO: Codable, Identifiable, Equatable {
    let id: String
    let content_type: String
    let text_content: String
    let image_path: String
    let source_app: String
    let pinned: Bool
    let created_at_secs: UInt64
    let updated_at_secs: UInt64
}

struct AppConfigDTO: Codable {
    var ui_language: String
    var input_mode: String
    var enable_english_mode: Bool
    var learning_target_lang: String
    var english_target_lang: String
    var enable_english_candidates: Bool
    var enable_bilingual_input: Bool
    var enable_aux_learning_info: Bool
    var enable_vocab_book: Bool
    var enable_ai_polish_grammar: Bool
    var translation_mode: String
    var network_enabled: Bool
    var enable_bergamot_offline: Bool
    var auto_pair_enabled: Bool
    var chinese_full_width_punctuation: Bool
    var candidate_orientation: String
    var candidates_per_page: Int
    var expandable_candidates_enabled: Bool
    var active_theme_id: String
    var fuzzy_pinyin: FuzzyPinyinConfigDTO
    var pinyin_scheme: String
    var jianpin_enabled: Bool
    var shortcuts: ShortcutConfigDTO
    var dict_auto_sync_enabled: Bool
    var dict_sync_interval_hours: UInt64
    var dict_last_sync_secs: UInt64
    var dict_google_source_url: String
    var dict_cedict_source_url: String
    var clipboard_history_enabled: Bool
    var clipboard_max_items: Int
    var auto_check_updates: Bool
    var update_suppress_popups: Bool

    init(
        ui_language: String = "system",
        input_mode: String,
        enable_english_mode: Bool = true,
        learning_target_lang: String,
        english_target_lang: String,
        enable_english_candidates: Bool,
        enable_bilingual_input: Bool,
        enable_aux_learning_info: Bool,
        enable_vocab_book: Bool,
        enable_ai_polish_grammar: Bool,
        translation_mode: String,
        network_enabled: Bool,
        enable_bergamot_offline: Bool = false,
        auto_pair_enabled: Bool,
        chinese_full_width_punctuation: Bool,
        candidate_orientation: String,
        candidates_per_page: Int = 6,
        expandable_candidates_enabled: Bool,
        active_theme_id: String,
        fuzzy_pinyin: FuzzyPinyinConfigDTO,
        pinyin_scheme: String,
        jianpin_enabled: Bool,
        shortcuts: ShortcutConfigDTO,
        dict_auto_sync_enabled: Bool,
        dict_sync_interval_hours: UInt64,
        dict_last_sync_secs: UInt64,
        dict_google_source_url: String,
        dict_cedict_source_url: String,
        clipboard_history_enabled: Bool = true,
        clipboard_max_items: Int = 50,
        auto_check_updates: Bool = true,
        update_suppress_popups: Bool = false
    ) {
        self.ui_language = ui_language
        self.input_mode = input_mode
        self.enable_english_mode = enable_english_mode
        self.learning_target_lang = learning_target_lang
        self.english_target_lang = english_target_lang
        self.enable_english_candidates = enable_english_candidates
        self.enable_bilingual_input = enable_bilingual_input
        self.enable_aux_learning_info = enable_aux_learning_info
        self.enable_vocab_book = enable_vocab_book
        self.enable_ai_polish_grammar = enable_ai_polish_grammar
        self.translation_mode = translation_mode
        self.network_enabled = network_enabled
        self.enable_bergamot_offline = enable_bergamot_offline
        self.auto_pair_enabled = auto_pair_enabled
        self.chinese_full_width_punctuation = chinese_full_width_punctuation
        self.candidate_orientation = candidate_orientation
        self.candidates_per_page = candidates_per_page
        self.expandable_candidates_enabled = expandable_candidates_enabled
        self.active_theme_id = active_theme_id
        self.fuzzy_pinyin = fuzzy_pinyin
        self.pinyin_scheme = pinyin_scheme
        self.jianpin_enabled = jianpin_enabled
        self.shortcuts = shortcuts
        self.dict_auto_sync_enabled = dict_auto_sync_enabled
        self.dict_sync_interval_hours = dict_sync_interval_hours
        self.dict_last_sync_secs = dict_last_sync_secs
        self.dict_google_source_url = dict_google_source_url
        self.dict_cedict_source_url = dict_cedict_source_url
        self.clipboard_history_enabled = clipboard_history_enabled
        self.clipboard_max_items = clipboard_max_items
        self.auto_check_updates = auto_check_updates
        self.update_suppress_popups = update_suppress_popups
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        ui_language = try c.decodeIfPresent(String.self, forKey: .ui_language) ?? "system"
        input_mode = try c.decode(String.self, forKey: .input_mode)
        enable_english_mode = try c.decodeIfPresent(Bool.self, forKey: .enable_english_mode) ?? true
        learning_target_lang = try c.decode(String.self, forKey: .learning_target_lang)
        english_target_lang = try c.decodeIfPresent(String.self, forKey: .english_target_lang) ?? "zh-CN"
        enable_english_candidates = try c.decodeIfPresent(Bool.self, forKey: .enable_english_candidates) ?? true
        enable_bilingual_input = try c.decode(Bool.self, forKey: .enable_bilingual_input)
        enable_aux_learning_info = try c.decode(Bool.self, forKey: .enable_aux_learning_info)
        enable_vocab_book = try c.decode(Bool.self, forKey: .enable_vocab_book)
        enable_ai_polish_grammar = try c.decode(Bool.self, forKey: .enable_ai_polish_grammar)
        translation_mode = try c.decode(String.self, forKey: .translation_mode)
        network_enabled = try c.decode(Bool.self, forKey: .network_enabled)
        enable_bergamot_offline = try c.decodeIfPresent(Bool.self, forKey: .enable_bergamot_offline) ?? false
        auto_pair_enabled = try c.decode(Bool.self, forKey: .auto_pair_enabled)
        chinese_full_width_punctuation = try c.decode(Bool.self, forKey: .chinese_full_width_punctuation)
        candidate_orientation = try c.decode(String.self, forKey: .candidate_orientation)
        candidates_per_page = min(9, max(3, try c.decodeIfPresent(Int.self, forKey: .candidates_per_page) ?? 6))
        expandable_candidates_enabled = try c.decode(Bool.self, forKey: .expandable_candidates_enabled)
        active_theme_id = try c.decode(String.self, forKey: .active_theme_id)
        fuzzy_pinyin = try c.decode(FuzzyPinyinConfigDTO.self, forKey: .fuzzy_pinyin)
        pinyin_scheme = try c.decodeIfPresent(String.self, forKey: .pinyin_scheme) ?? "full_pinyin"
        jianpin_enabled = try c.decodeIfPresent(Bool.self, forKey: .jianpin_enabled) ?? true
        shortcuts = try c.decode(ShortcutConfigDTO.self, forKey: .shortcuts)
        dict_auto_sync_enabled = try c.decodeIfPresent(Bool.self, forKey: .dict_auto_sync_enabled) ?? true
        dict_sync_interval_hours = try c.decodeIfPresent(UInt64.self, forKey: .dict_sync_interval_hours) ?? 168
        dict_last_sync_secs = try c.decodeIfPresent(UInt64.self, forKey: .dict_last_sync_secs) ?? 0
        dict_google_source_url = try c.decodeIfPresent(String.self, forKey: .dict_google_source_url) ?? ""
        dict_cedict_source_url = try c.decodeIfPresent(String.self, forKey: .dict_cedict_source_url) ?? ""
        clipboard_history_enabled = try c.decodeIfPresent(Bool.self, forKey: .clipboard_history_enabled) ?? true
        clipboard_max_items = try c.decodeIfPresent(Int.self, forKey: .clipboard_max_items) ?? 50
        auto_check_updates = try c.decodeIfPresent(Bool.self, forKey: .auto_check_updates) ?? true
        update_suppress_popups = try c.decodeIfPresent(Bool.self, forKey: .update_suppress_popups) ?? false
    }
}

struct ThemeMetaDTO: Codable, Identifiable {
    var id: String
    var name: String
    var author: String
    var version: String
    var description: String
    var is_builtin: Bool
    var source_path: String?

    init(
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        is_builtin: Bool = false,
        source_path: String? = nil
    ) {
        self.id = id
        self.name = name
        self.author = author
        self.version = version
        self.description = description
        self.is_builtin = is_builtin
        self.source_path = source_path
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        author = try c.decode(String.self, forKey: .author)
        version = try c.decode(String.self, forKey: .version)
        description = try c.decodeIfPresent(String.self, forKey: .description) ?? ""
        is_builtin = try c.decodeIfPresent(Bool.self, forKey: .is_builtin) ?? false
        source_path = try c.decodeIfPresent(String.self, forKey: .source_path)
    }
}

struct ThemeDecorationDTO: Codable, Identifiable {
    var id: String
    var image: String
    var anchor: String
    var width: Double
    var height: Double
    var offset_x: Double
    var offset_y: Double
    var opacity: Double
}

struct EdgeInsetsDTO: Codable {
    var top: Double
    var right: Double
    var bottom: Double
    var left: Double
}

struct LayoutSlotDTO: Codable, Identifiable {
    var id: String
    var kind: String
    var visible: String
    var alignment: String
    var show_mode_badge: Bool
    var show_index: Bool
    var show_expand_button: Bool
    var show_vocab_star: Bool
    var show_shortcut_hint: Bool
    var show_ipa: Bool
    var show_pos: Bool
    var show_meaning: Bool
    var show_example: Bool
}

struct ThemeLayoutDTO: Codable {
    var default_orientation: String
    var corner_radius: Double
    var border_width: Double
    var padding: EdgeInsetsDTO
    var slot_spacing: Double
    var candidate_spacing: Double
    var max_candidates_per_page: Int
    var expanded_grid_columns: Int
    var expanded_grid_max_rows: Int
    var slots: [LayoutSlotDTO]
}

struct ThemeTypographyDTO: Codable {
    var font_family: String
    var preedit_size: Double
    var candidate_size: Double
    var index_size: Double
    var translation_size: Double
    var ipa_font_family: String
    var ipa_size: Double
    var detail_size: Double
}

struct ColorPaletteDTO: Codable {
    var background: String
    var vibrancy: String
    var border: String
    var shadow_color: String
    var shadow_radius: Double
    var text_primary: String
    var text_secondary: String
    var text_muted: String
    var accent: String
    var highlight_bg: String
    var highlight_text: String
    var target_badge_bg: String
    var target_badge_text: String
    var ai_badge_bg: String
    var ai_badge_text: String
    var vocab_star_active: String
    var divider: String
    var background_gradient: [String]?
    var gradient_angle: Double
    var background_image: String?
    var background_image_opacity: Double

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        background = try c.decode(String.self, forKey: .background)
        vibrancy = try c.decode(String.self, forKey: .vibrancy)
        border = try c.decode(String.self, forKey: .border)
        shadow_color = try c.decode(String.self, forKey: .shadow_color)
        shadow_radius = try c.decode(Double.self, forKey: .shadow_radius)
        text_primary = try c.decode(String.self, forKey: .text_primary)
        text_secondary = try c.decode(String.self, forKey: .text_secondary)
        text_muted = try c.decode(String.self, forKey: .text_muted)
        accent = try c.decode(String.self, forKey: .accent)
        highlight_bg = try c.decode(String.self, forKey: .highlight_bg)
        highlight_text = try c.decode(String.self, forKey: .highlight_text)
        target_badge_bg = try c.decode(String.self, forKey: .target_badge_bg)
        target_badge_text = try c.decode(String.self, forKey: .target_badge_text)
        ai_badge_bg = try c.decode(String.self, forKey: .ai_badge_bg)
        ai_badge_text = try c.decode(String.self, forKey: .ai_badge_text)
        vocab_star_active = try c.decode(String.self, forKey: .vocab_star_active)
        divider = try c.decode(String.self, forKey: .divider)
        background_gradient = try c.decodeIfPresent([String].self, forKey: .background_gradient)
        gradient_angle = try c.decodeIfPresent(Double.self, forKey: .gradient_angle) ?? 135.0
        background_image = try c.decodeIfPresent(String.self, forKey: .background_image)
        background_image_opacity = try c.decodeIfPresent(Double.self, forKey: .background_image_opacity) ?? 0.25
    }
}

struct ThemeTokensDTO: Codable {
    var light: ColorPaletteDTO
    var dark: ColorPaletteDTO
}

struct ThemeDefinitionDTO: Codable, Identifiable {
    var id: String { meta.id }
    var meta: ThemeMetaDTO
    var layout: ThemeLayoutDTO
    var typography: ThemeTypographyDTO
    var tokens: ThemeTokensDTO
    var decorations: [ThemeDecorationDTO]
    var base_dir: String?

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        meta = try c.decode(ThemeMetaDTO.self, forKey: .meta)
        layout = try c.decode(ThemeLayoutDTO.self, forKey: .layout)
        typography = try c.decode(ThemeTypographyDTO.self, forKey: .typography)
        tokens = try c.decode(ThemeTokensDTO.self, forKey: .tokens)
        decorations = try c.decodeIfPresent([ThemeDecorationDTO].self, forKey: .decorations) ?? []
        base_dir = try c.decodeIfPresent(String.self, forKey: .base_dir)
    }
}

struct ThemeMutationResultDTO: Codable {
    let ok: Bool
    let meta: ThemeMetaDTO?
    let error: String?
}

struct PluginManifestDTO: Codable, Identifiable {
    let id: String
    let name: String
    let version: String
    let kind: String
    var enabled: Bool
    let priority: Int
    let requires_network: Bool
    let is_local_loopback: Bool
}

struct VocabEntryDTO: Codable, Identifiable {
    var id: String { "\(source_word)-\(target_lang)" }
    let source_word: String
    let target_word: String
    let source_lang: String
    let target_lang: String
    let ipa: String
    let pos: String
    let meaning: String
    let example: String
    let added_at_secs: UInt64
    let review_count: UInt32
}

// MARK: - Swift FFI Bridge Singleton

final class LlimeBridge {
    static let shared = LlimeBridge()

    private let handle: OpaquePointer
    private let encoder = JSONEncoder()
    private let decoder = JSONDecoder()
    private let cacheLock = NSLock()
    private var cachedConfig: AppConfigDTO?
    private var cachedActiveTheme: ThemeDefinitionDTO?
    var onAsyncSnapshot: ((UiSnapshotDTO) -> Void)?

    private init() {
        self.handle = llime_runtime_new()
        let selfPtr = Unmanaged.passUnretained(self).toOpaque()
        llime_set_async_callback(self.handle, selfPtr) { ctx, jsonPtr in
            guard let ctx = ctx, let jsonPtr = jsonPtr else { return }
            let bridge = Unmanaged<LlimeBridge>.fromOpaque(ctx).takeUnretainedValue()
            let json = String(cString: jsonPtr)
            let localDecoder = JSONDecoder()
            if let data = json.data(using: .utf8),
               let snap = try? localDecoder.decode(UiSnapshotDTO.self, from: data) {
                DispatchQueue.main.async {
                    bridge.onAsyncSnapshot?(snap)
                }
            }
        }
    }

    deinit {
        llime_runtime_free(handle)
    }

    private func consumeString(_ ptr: UnsafeMutablePointer<CChar>?) -> String {
        guard let ptr = ptr else { return "" }
        defer { llime_string_free(ptr) }
        return String(cString: ptr)
    }

    private func invalidateCaches() {
        cacheLock.lock()
        cachedConfig = nil
        cachedActiveTheme = nil
        cacheLock.unlock()
    }

    func handleKey(_ event: KeyEventDTO) -> KeyResponseDTO? {
        var modsMask: UInt8 = 0
        if event.shift { modsMask |= 1 }
        if event.ctrl { modsMask |= 2 }
        if event.alt { modsMask |= 4 }
        if event.cmd { modsMask |= 8 }
        let respJson = event.key.withCString { keyPtr in
            event.text.withCString { textPtr in
                consumeString(
                    llime_handle_key_fast(handle, keyPtr, textPtr, modsMask, event.is_modifier_tap)
                )
            }
        }
        guard let respData = respJson.data(using: .utf8),
              let resp = try? decoder.decode(KeyResponseDTO.self, from: respData) else { return nil }

        // Keep cached config synchronized when an in-session shortcut toggles mode/punctuation
        if resp.snapshot.status_toast != nil {
            cacheLock.lock()
            cachedConfig = nil
            cacheLock.unlock()
        } else {
            cacheLock.lock()
            if var cfg = cachedConfig {
                if cfg.input_mode != resp.snapshot.input_mode
                    || cfg.translation_mode != resp.snapshot.translation_mode
                    || cfg.active_theme_id != resp.snapshot.active_theme_id {
                    cfg.input_mode = resp.snapshot.input_mode
                    cfg.translation_mode = resp.snapshot.translation_mode
                    if cfg.active_theme_id != resp.snapshot.active_theme_id {
                        cfg.active_theme_id = resp.snapshot.active_theme_id
                        cachedActiveTheme = nil
                    }
                    cachedConfig = cfg
                }
            }
            cacheLock.unlock()
        }
        return resp
    }

    func snapshot() -> UiSnapshotDTO? {
        let json = consumeString(llime_get_snapshot_json(handle))
        guard let data = json.data(using: .utf8) else { return nil }
        return try? decoder.decode(UiSnapshotDTO.self, from: data)
    }

    func resetComposition() -> UiSnapshotDTO? {
        let json = consumeString(llime_reset_composition(handle))
        guard let data = json.data(using: .utf8) else { return nil }
        return try? decoder.decode(UiSnapshotDTO.self, from: data)
    }

    func toggleExpand() -> UiSnapshotDTO? {
        let json = consumeString(llime_toggle_expand(handle))
        guard let data = json.data(using: .utf8) else { return nil }
        return try? decoder.decode(UiSnapshotDTO.self, from: data)
    }

    func selectCandidate(index: Int) -> KeyResponseDTO? {
        let json = consumeString(llime_select_candidate(handle, index))
        guard let data = json.data(using: .utf8) else { return nil }
        return try? decoder.decode(KeyResponseDTO.self, from: data)
    }

    func getConfig() -> AppConfigDTO? {
        cacheLock.lock()
        if let cached = cachedConfig {
            cacheLock.unlock()
            return cached
        }
        cacheLock.unlock()

        let json = consumeString(llime_get_config_json(handle))
        guard let data = json.data(using: .utf8),
              let cfg = try? decoder.decode(AppConfigDTO.self, from: data) else { return nil }
        cacheLock.lock()
        cachedConfig = cfg
        cacheLock.unlock()
        return cfg
    }

    @discardableResult
    func updateConfig(_ config: AppConfigDTO) -> Bool {
        guard let data = try? encoder.encode(config),
              let json = String(data: data, encoding: .utf8) else { return false }
        let ok = json.withCString { cstr in
            llime_update_config_json(handle, cstr)
        }
        if ok {
            cacheLock.lock()
            let themeChanged = cachedConfig?.active_theme_id != config.active_theme_id
            cachedConfig = config
            if themeChanged {
                cachedActiveTheme = nil
            }
            cacheLock.unlock()
        }
        return ok
    }

    @discardableResult
    func reloadFromDisk() -> Bool {
        let ok = llime_reload_from_disk(handle)
        invalidateCaches()
        return ok
    }

    func getActiveTheme() -> ThemeDefinitionDTO? {
        cacheLock.lock()
        if let cached = cachedActiveTheme {
            cacheLock.unlock()
            return cached
        }
        cacheLock.unlock()

        let json = consumeString(llime_get_active_theme_json(handle))
        guard let data = json.data(using: .utf8),
              let theme = try? decoder.decode(ThemeDefinitionDTO.self, from: data) else { return nil }
        cacheLock.lock()
        cachedActiveTheme = theme
        cacheLock.unlock()
        return theme
    }

    func listThemes() -> [ThemeMetaDTO] {
        let json = consumeString(llime_list_themes_json(handle))
        guard let data = json.data(using: .utf8),
              let list = try? decoder.decode([ThemeMetaDTO].self, from: data) else { return [] }
        return list
    }

    func listThemesFull() -> [ThemeDefinitionDTO] {
        let json = consumeString(llime_list_themes_full_json(handle))
        guard let data = json.data(using: .utf8),
              let list = try? decoder.decode([ThemeDefinitionDTO].self, from: data) else { return [] }
        return list
    }

    func getThemesDir() -> String {
        consumeString(llime_get_themes_dir(handle))
    }

    func reloadThemes() -> [ThemeDefinitionDTO] {
        let json = consumeString(llime_reload_themes_json(handle))
        invalidateCaches()
        guard let data = json.data(using: .utf8),
              let list = try? decoder.decode([ThemeDefinitionDTO].self, from: data) else { return [] }
        return list
    }

    func importTheme(path: String) -> ThemeMutationResultDTO {
        let json = path.withCString { cstr in
            consumeString(llime_import_theme_path(handle, cstr))
        }
        invalidateCaches()
        guard let data = json.data(using: .utf8),
              let res = try? decoder.decode(ThemeMutationResultDTO.self, from: data) else {
            return ThemeMutationResultDTO(ok: false, meta: nil, error: "导入响应解析失败")
        }
        return res
    }

    func saveCustomTheme(_ theme: ThemeDefinitionDTO) -> ThemeMutationResultDTO {
        guard let data = try? encoder.encode(theme),
              let jsonStr = String(data: data, encoding: .utf8) else {
            return ThemeMutationResultDTO(ok: false, meta: nil, error: "主题 JSON 序列化失败")
        }
        let respJson = jsonStr.withCString { cstr in
            consumeString(llime_save_theme_json(handle, cstr))
        }
        invalidateCaches()
        guard let respData = respJson.data(using: .utf8),
              let res = try? decoder.decode(ThemeMutationResultDTO.self, from: respData) else {
            return ThemeMutationResultDTO(ok: false, meta: nil, error: "保存响应解析失败")
        }
        return res
    }

    func deleteTheme(id: String) -> ThemeMutationResultDTO {
        let json = id.withCString { cstr in
            consumeString(llime_delete_theme(handle, cstr))
        }
        invalidateCaches()
        guard let data = json.data(using: .utf8),
              let res = try? decoder.decode(ThemeMutationResultDTO.self, from: data) else {
            return ThemeMutationResultDTO(ok: false, meta: nil, error: "删除响应解析失败")
        }
        return res
    }

    func exportThemeArchive(id: String, destPath: String) -> ThemeMutationResultDTO {
        let json = id.withCString { idPtr in
            destPath.withCString { destPtr in
                consumeString(llime_export_theme_archive(handle, idPtr, destPtr))
            }
        }
        guard let data = json.data(using: .utf8),
              let res = try? decoder.decode(ThemeMutationResultDTO.self, from: data) else {
            return ThemeMutationResultDTO(ok: false, meta: nil, error: "导出响应解析失败")
        }
        return res
    }

    func listPlugins() -> [PluginManifestDTO] {
        let json = consumeString(llime_list_plugins_json(handle))
        guard let data = json.data(using: .utf8),
              let list = try? decoder.decode([PluginManifestDTO].self, from: data) else { return [] }
        return list
    }

    @discardableResult
    func setPluginEnabled(id: String, enabled: Bool) -> Bool {
        id.withCString { cstr in
            llime_set_plugin_enabled(handle, cstr, enabled)
        }
    }

    func setPluginSecret(pluginId: String, key: String, value: String) {
        pluginId.withCString { pid in
            key.withCString { k in
                value.withCString { v in
                    llime_set_plugin_secret(handle, pid, k, v)
                }
            }
        }
    }

    func listVocab() -> [VocabEntryDTO] {
        let json = consumeString(llime_list_vocab_json(handle))
        guard let data = json.data(using: .utf8),
              let list = try? decoder.decode([VocabEntryDTO].self, from: data) else { return [] }
        return list
    }

    func exportVocabAnki() -> String {
        consumeString(llime_export_vocab_anki(handle))
    }

    func exportVocabCsv() -> String {
        consumeString(llime_export_vocab_csv(handle))
    }

    func importGboardTsv(_ content: String) -> Int {
        content.withCString { cstr in
            Int(llime_import_gboard_tsv(handle, cstr))
        }
    }

    func exportGboardTsv() -> String {
        consumeString(llime_export_gboard_tsv(handle))
    }

    func clearPendingAutoPair() {
        llime_clear_pending_auto_pair(handle)
    }

    @discardableResult
    func triggerDictSync() -> Bool {
        llime_trigger_dict_sync(handle)
    }

    func getDictStats() -> DictStatsDTO? {
        let json = consumeString(llime_get_dict_stats_json(handle))
        guard let data = json.data(using: .utf8) else { return nil }
        return try? decoder.decode(DictStatsDTO.self, from: data)
    }

    func injectExternalTranslation(
        sourceText: String,
        sourceLang: String,
        targetLang: String,
        translation: String,
        providerId: String
    ) -> UiSnapshotDTO? {
        let json = sourceText.withCString { s in
            sourceLang.withCString { sl in
                targetLang.withCString { tl in
                    translation.withCString { tr in
                        providerId.withCString { pid in
                            consumeString(llime_inject_external_translation(handle, s, sl, tl, tr, pid))
                        }
                    }
                }
            }
        }
        guard let data = json.data(using: .utf8) else { return nil }
        return try? decoder.decode(UiSnapshotDTO.self, from: data)
    }

    // MARK: - Clipboard History Bridge

    func listClipboard() -> [ClipboardItemDTO] {
        let json = consumeString(llime_clipboard_list_json(handle))
        guard let data = json.data(using: .utf8),
              let list = try? decoder.decode([ClipboardItemDTO].self, from: data) else { return [] }
        return list
    }

    @discardableResult
    func recordClipboard(
        contentType: String,
        textContent: String,
        imagePath: String = "",
        sourceApp: String = ""
    ) -> [ClipboardItemDTO] {
        let json = contentType.withCString { ct in
            textContent.withCString { txt in
                imagePath.withCString { img in
                    sourceApp.withCString { app in
                        consumeString(llime_clipboard_record_json(handle, ct, txt, img, app))
                    }
                }
            }
        }
        guard let data = json.data(using: .utf8),
              let list = try? decoder.decode([ClipboardItemDTO].self, from: data) else { return [] }
        return list
    }

    @discardableResult
    func toggleClipboardPin(id: String) -> [ClipboardItemDTO] {
        let json = id.withCString { cstr in
            consumeString(llime_clipboard_toggle_pin_json(handle, cstr))
        }
        guard let data = json.data(using: .utf8),
              let list = try? decoder.decode([ClipboardItemDTO].self, from: data) else { return [] }
        return list
    }

    @discardableResult
    func deleteClipboardItem(id: String) -> [ClipboardItemDTO] {
        let json = id.withCString { cstr in
            consumeString(llime_clipboard_delete_json(handle, cstr))
        }
        guard let data = json.data(using: .utf8),
              let list = try? decoder.decode([ClipboardItemDTO].self, from: data) else { return [] }
        return list
    }

    @discardableResult
    func clearClipboard(includePinned: Bool) -> [ClipboardItemDTO] {
        let json = consumeString(llime_clipboard_clear_json(handle, includePinned))
        guard let data = json.data(using: .utf8),
              let list = try? decoder.decode([ClipboardItemDTO].self, from: data) else { return [] }
        return list
    }
}
