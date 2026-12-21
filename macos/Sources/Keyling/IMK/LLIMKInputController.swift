import Cocoa
import Carbon
import InputMethodKit
import os.log

/// macOS InputMethodKit (IMK) Controller bridging native keystrokes to Rust `llime-core`.
@objc(LLIMKInputController)
final class LLIMKInputController: IMKInputController {
    private let bridge = LlimeBridge.shared
    private let panel = CandidateWindowManager.shared

    // State to detect clean single-tap Shift modifier switching (without interfering with Shift+A, Shift+Tab, etc.)
    private var shiftDownAlone = false
    private var lastModifierFlags: NSEvent.ModifierFlags = []
    /// Tracks whether we currently have active marked text in the host client so we never call
    /// redundant `setMarkedText("")` on unhandled keys or right after `insertText`.
    private var hadMarkedText = false
    /// Retain the last returned NSMenu across IMK XPC callbacks so items are never prematurely released.
    private var cachedMenu: NSMenu?
    /// Ordered list of theme IDs mapped to dedicated top-level selectors `selectThemeSlot0(_:)`..`selectThemeSlot9(_:)`
    /// (macOS TextInputMenuAgent does NOT forward NSMenu submenu actions over XPC to IMKServer, and strips
    /// `representedObject`, so flat top-level items with dedicated selectors are 100% reliable!).
    /// Tracks the last active IMK client so mouse clicks on the floating candidate panel
    /// always deliver text to the right client even across multi-window controller instances.
    private var lastClient: Any?
    private static var menuThemeIds: [String] = []
    /// Tracks the last macOS system input mode ID (`...Keyling.zh` vs `...Keyling.en`) so `setValue`
    /// only syncs `input_mode` when the user actually switches system input sources, and NEVER resets
    /// an in-session Shift toggle on routine window/app activation.
    private static var lastSystemInputModeId: String?
    private static let menuLog = OSLog(subsystem: "com.keyling.inputmethod", category: "Menu")

    override init!(server: IMKServer!, delegate: Any!, client inputClient: Any!) {
        super.init(server: server, delegate: delegate, client: inputClient)
        lastClient = inputClient
        bindPanelCallbacks()
    }

    private func bindPanelCallbacks() {
        bridge.onAsyncSnapshot = { [weak self] snap in
            guard let self = self, let theme = self.bridge.getActiveTheme() else { return }
            self.panel.updateAsync(snapshot: snap, theme: theme)
        }

        panel.onSelectCandidate = { [weak self] absIdx in
            guard let self = self, let resp = self.bridge.selectCandidate(index: absIdx) else { return }
            self.applyResponse(resp, client: self.client() ?? self.lastClient)
        }

        panel.onToggleExpand = { [weak self] in
            guard let self = self,
                  let snap = self.bridge.toggleExpand(),
                  let theme = self.bridge.getActiveTheme() else { return }
            self.panel.update(snapshot: snap, theme: theme, client: self.client() ?? self.lastClient)
        }
    }

    override func recognizedEvents(_ sender: Any!) -> Int {
        let mask: NSEvent.EventTypeMask = [.keyDown, .flagsChanged]
        return Int(mask.rawValue)
    }

    override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        lastClient = sender ?? self.client()
        shiftDownAlone = false
        SecureInputDetector.shared.invalidateTerminalCache()
        bindPanelCallbacks()
        if SecureInputDetector.shared.shouldBypassForPasswordInput(client: lastClient) {
            clearActiveCompositionForSecureInput(client: lastClient)
        }
    }

    override func setValue(_ value: Any!, forTag tag: Int, client sender: Any!) {
        super.setValue(value, forTag: tag, client: sender)
        guard tag == kTextServiceInputModePropertyTag,
              let modeId = value as? String else { return }
        // Ignore repeated callbacks for the same system input mode (fired on every app/window switch)
        guard modeId != Self.lastSystemInputModeId else { return }
        Self.lastSystemInputModeId = modeId
        guard var cfg = bridge.getConfig() else { return }
        if modeId.hasSuffix(".en") && cfg.input_mode != "english" {
            os_log("System input mode changed -> English (%{public}@)", log: Self.menuLog, type: .default, modeId)
            cfg.input_mode = "english"
            bridge.updateConfig(cfg)
            LlimeIPC.notifyExternalStateDidChange()
            NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
        } else if modeId.hasSuffix(".zh") && cfg.input_mode != "chinese" {
            os_log("System input mode changed -> Chinese (%{public}@)", log: Self.menuLog, type: .default, modeId)
            cfg.input_mode = "chinese"
            bridge.updateConfig(cfg)
            LlimeIPC.notifyExternalStateDidChange()
            NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
        }
    }

    override func deactivateServer(_ sender: Any!) {
        if hadMarkedText {
            if let textInput = sender as? IMKTextInput {
                textInput.setMarkedText(
                    "",
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                )
            }
            hadMarkedText = false
        }
        _ = bridge.resetComposition()
        panel.hide()
        ClipboardPanelManager.shared.hide()
        super.deactivateServer(sender)
    }

    override func commitComposition(_ sender: Any!) {
        if hadMarkedText, let snap = bridge.snapshot(), !snap.preedit.isEmpty {
            if let textInput = sender as? IMKTextInput {
                textInput.insertText(snap.preedit, replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
            }
        }
        hadMarkedText = false
        _ = bridge.resetComposition()
        panel.hide()
    }

    private static let matchingEmptyPairs: Set<String> = [
        "()", "[]", "{}", "\"\"", "''", "``",
        "（）", "【】", "《》", "“”", "‘’"
    ]

    private func clearActiveCompositionForSecureInput(client sender: Any?) {
        shiftDownAlone = false
        if hadMarkedText {
            if let textInput = sender as? IMKTextInput {
                textInput.setMarkedText(
                    "",
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                )
            }
            hadMarkedText = false
        }
        _ = bridge.resetComposition()
        panel.hide()
        ClipboardPanelManager.shared.hide()
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event = event else { return false }
        if let sender = sender {
            lastClient = sender
        }

        // Strict password / secure-input bypass: pass every key & modifier straight to macOS default handling
        // (covers NSSecureTextField, browser <input type="password">, system auth, and terminal sudo/ssh prompts).
        if SecureInputDetector.shared.shouldBypassForPasswordInput(client: sender) {
            if hadMarkedText || ClipboardPanelManager.shared.isVisible {
                clearActiveCompositionForSecureInput(client: sender)
            } else {
                shiftDownAlone = false
            }
            if event.type == .keyDown {
                let code = Int(event.keyCode)
                if code == kVK_Return || code == kVK_ANSI_KeypadEnter || code == kVK_Escape {
                    SecureInputDetector.shared.invalidateTerminalCache()
                }
            }
            return false
        }

        if event.type == .flagsChanged {
            return handleFlagsChanged(event, client: sender)
        }
        if event.type != .keyDown {
            return false
        }

        // Invalidate negative PTY cache on Enter/Ctrl-C so a `sudo`/`ssh` password prompt spawned
        // right after pressing Enter is detected immediately on the very first password character.
        let keyCode = Int(event.keyCode)
        if keyCode == kVK_Return || keyCode == kVK_ANSI_KeypadEnter || keyCode == kVK_Escape {
            SecureInputDetector.shared.invalidateTerminalCache()
        }

        // Any normal key press cancels a pending standalone Shift tap
        shiftDownAlone = false

        // Win+V-style Clipboard History Panel: intercept navigation when visible, or toggle via shortcut
        if ClipboardPanelManager.shared.isVisible {
            if ClipboardPanelManager.shared.handleKeyEvent(event, client: sender) {
                return true
            }
        } else if ClipboardPanelManager.shared.matchesConfiguredShortcut(event) {
            if hadMarkedText {
                if let textInput = sender as? IMKTextInput {
                    textInput.setMarkedText(
                        "",
                        selectionRange: NSRange(location: 0, length: 0),
                        replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                    )
                }
                hadMarkedText = false
                _ = bridge.resetComposition()
            }
            ClipboardPanelManager.shared.show(client: sender)
            return true
        }

        // IntelliJ IDEA-style smart auto-pair Backspace deletion:
        // When NOT composing and cursor is right between a matching empty pair (e.g. `(|)` or `（|）`),
        // atomically delete BOTH characters via IMKTextInput without needing Accessibility permissions!
        let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if !hadMarkedText
            && Int(event.keyCode) == kVK_Delete
            && mods.intersection([.command, .control, .option]).isEmpty,
           let textInput = sender as? IMKTextInput,
           bridge.getConfig()?.auto_pair_enabled == true {
            if tryDeleteEmptyPairAroundCaret(textInput: textInput) {
                bridge.clearPendingAutoPair()
                return true
            }
        }

        let dto = convertKeyEvent(event)
        guard let resp = bridge.handleKey(dto) else {
            return false
        }
        // Fast pass-through: do not touch IMKTextInput or candidate panel on unhandled keys when idle
        if !resp.handled && resp.commit_text == nil && resp.delete_forward == 0 && !hadMarkedText && !resp.snapshot.visible {
            return false
        }
        // Fallback paired-delete when Rust knows we just auto-paired (for clients that don't expose attributedSubstring)
        if !resp.handled && resp.delete_forward > 0, let textInput = sender as? IMKTextInput {
            let sel = textInput.selectedRange()
            if sel.location != NSNotFound && sel.length == 0 && sel.location >= 1 {
                textInput.insertText("", replacementRange: NSRange(location: sel.location - 1, length: 2))
                return true
            }
        }
        applyResponse(resp, client: sender)
        return resp.handled
    }

    private func tryDeleteEmptyPairAroundCaret(textInput: IMKTextInput) -> Bool {
        let sel = textInput.selectedRange()
        guard sel.location != NSNotFound && sel.length == 0 && sel.location >= 1 else {
            return false
        }
        let pairRange = NSRange(location: sel.location - 1, length: 2)
        guard let surrounding = textInput.attributedSubstring(from: pairRange)?.string,
              Self.matchingEmptyPairs.contains(surrounding) else {
            return false
        }
        textInput.insertText("", replacementRange: pairRange)
        return true
    }

    private func handleFlagsChanged(_ event: NSEvent, client sender: Any!) -> Bool {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        let prev = lastModifierFlags
        lastModifierFlags = flags

        let shiftNow = flags.contains(.shift)
        let shiftBefore = prev.contains(.shift)
        let otherMods = flags.subtracting([.shift, .capsLock])

        // Detect standalone Shift press -> release
        if shiftNow && !shiftBefore && otherMods.isEmpty {
            shiftDownAlone = true
            return false
        }
        if !shiftNow && shiftBefore && shiftDownAlone && otherMods.isEmpty {
            shiftDownAlone = false
            let dto = KeyEventDTO(key: "Shift", text: "", shift: false, ctrl: false, alt: false, cmd: false, is_modifier_tap: true)
            if let resp = bridge.handleKey(dto), resp.handled {
                applyResponse(resp, client: sender)
                return true
            }
            return false
        }
        if !otherMods.isEmpty {
            shiftDownAlone = false
        }

        // Detect CapsLock toggle if user configured CapsLock as switch key
        if flags.contains(.capsLock) != prev.contains(.capsLock) {
            let dto = KeyEventDTO(key: "CapsLock", text: "", shift: false, ctrl: false, alt: false, cmd: false, is_modifier_tap: true)
            if let resp = bridge.handleKey(dto), resp.handled {
                applyResponse(resp, client: sender)
                return true
            }
        }
        return false
    }

    private func convertKeyEvent(_ event: NSEvent) -> KeyEventDTO {
        let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        let shift = mods.contains(.shift)
        let ctrl = mods.contains(.control)
        let alt = mods.contains(.option)
        let cmd = mods.contains(.command)

        let rawChars = event.characters ?? ""
        let keyName: String
        switch Int(event.keyCode) {
        case kVK_Tab: keyName = "Tab"
        case kVK_Space: keyName = "Space"
        case kVK_Return, kVK_ANSI_KeypadEnter: keyName = "Return"
        case kVK_Delete: keyName = "Backspace"
        case kVK_Escape: keyName = "Escape"
        case kVK_LeftArrow: keyName = "Left"
        case kVK_RightArrow: keyName = "Right"
        case kVK_UpArrow: keyName = "Up"
        case kVK_DownArrow: keyName = "Down"
        case kVK_ANSI_Equal: keyName = "="
        case kVK_ANSI_Minus: keyName = "-"
        case kVK_ANSI_Period: keyName = "."
        case kVK_ANSI_Comma: keyName = ","
        case kVK_ANSI_LeftBracket: keyName = "["
        case kVK_ANSI_RightBracket: keyName = "]"
        case kVK_ANSI_Grave: keyName = "`"
        default:
            let unmod = event.charactersIgnoringModifiers ?? rawChars
            keyName = unmod.isEmpty ? rawChars : unmod
        }

        return KeyEventDTO(
            key: keyName,
            text: rawChars,
            shift: shift,
            ctrl: ctrl,
            alt: alt,
            cmd: cmd,
            is_modifier_tap: false
        )
    }

    private func applyResponse(_ resp: KeyResponseDTO, client sender: Any!) {
        guard let textInput = sender as? IMKTextInput else { return }

        let didCommit: Bool
        if let commit = resp.commit_text, !commit.isEmpty {
            textInput.insertText(commit, replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
            didCommit = true

            // Auto-pair cursor placement (e.g. insert "()" and place caret inside between '(' and ')')
            if resp.move_cursor_left > 0 {
                moveCaretLeft(count: Int(resp.move_cursor_left), textInput: textInput)
            }
        } else {
            didCommit = false
        }

        if resp.delete_forward > 0 {
            postSyntheticKey(keyCode: CGKeyCode(kVK_ForwardDelete), repeatCount: Int(resp.delete_forward))
        }

        // Update inline marked text cleanly with accurate Pinyin caret position
        let inlineText = resp.snapshot.display_preedit.isEmpty ? resp.snapshot.preedit : resp.snapshot.display_preedit
        if !inlineText.isEmpty {
            let attrs: [NSAttributedString.Key: Any] = [
                .underlineStyle: NSUnderlineStyle.single.rawValue
            ]
            let marked = NSAttributedString(string: inlineText, attributes: attrs)
            let clampedCaret = min(max(0, resp.snapshot.display_preedit_cursor), inlineText.utf16.count)
            textInput.setMarkedText(
                marked,
                selectionRange: NSRange(location: clampedCaret, length: 0),
                replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
            )
            hadMarkedText = true
        } else {
            // `insertText` already commits and clears marked text; only clear explicitly on cancel/backspace
            if hadMarkedText && !didCommit {
                textInput.setMarkedText(
                    "",
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                )
            }
            hadMarkedText = false
        }

        if let theme = bridge.getActiveTheme() {
            panel.update(snapshot: resp.snapshot, theme: theme, client: sender, anchorMoved: didCommit)
        }

        // Keep macOS top menu bar icon (MenuIconZh.pdf vs MenuIconEn.pdf) synchronized with in-session Shift/CapsLock toggles
        syncSystemInputMode(mode: resp.snapshot.input_mode, client: sender)

        // If exact local dictionary missed a word/sentence, check local on-device neural MT:
        // 1. Mozilla Bergamot WASM offline NMT (when enabled by user & model pair installed; works on macOS 13–26!)
        // 2. Apple On-Device Offline Neural MT (macOS 26+ when language pack installed)
        let st = resp.snapshot.translation_status
        if (st == "loading" || st == "offline_not_found" || st == "not_found"),
           !resp.snapshot.target_language_focused,
           resp.snapshot.selected_index < resp.snapshot.candidates.count {
            let selectedWord = resp.snapshot.candidates[resp.snapshot.selected_index].text
            let sourceLang = resp.snapshot.source_lang
            let targetLang = resp.snapshot.learning_target_lang
            let useBergamot = bridge.getConfig()?.enable_bergamot_offline == true
                && BergamotOfflineTranslator.shared.hasInstalledRoute(sourceLang: sourceLang, targetLang: targetLang)

            if useBergamot {
                BergamotOfflineTranslator.shared.translateOffline(
                    text: selectedWord,
                    sourceLang: sourceLang,
                    targetLang: targetLang
                ) { [weak self] translated in
                    guard let self = self, let translated = translated else { return }
                    if let updatedSnap = self.bridge.injectExternalTranslation(
                        sourceText: selectedWord,
                        sourceLang: sourceLang,
                        targetLang: targetLang,
                        translation: translated,
                        providerId: "bergamot-offline"
                    ), let theme = self.bridge.getActiveTheme() {
                        self.panel.updateAsync(snapshot: updatedSnap, theme: theme)
                    }
                }
            } else {
                AppleOfflineTranslator.shared.translateOfflineIfAvailable(
                    text: selectedWord,
                    sourceLang: sourceLang,
                    targetLang: targetLang
                ) { [weak self] translated in
                    guard let self = self, let translated = translated else { return }
                    if let updatedSnap = self.bridge.injectExternalTranslation(
                        sourceText: selectedWord,
                        sourceLang: sourceLang,
                        targetLang: targetLang,
                        translation: translated,
                        providerId: "apple-offline-neural"
                    ), let theme = self.bridge.getActiveTheme() {
                        self.panel.updateAsync(snapshot: updatedSnap, theme: theme)
                    }
                }
            }
        }
    }

    private func moveCaretLeft(count: Int, textInput: IMKTextInput) {
        // Synthetic Left-Arrow works consistently across native AppKit, Electron, Chrome, and terminal clients
        postSyntheticKey(keyCode: CGKeyCode(kVK_LeftArrow), repeatCount: count)
    }

    private func postSyntheticKey(keyCode: CGKeyCode, repeatCount: Int) {
        guard let src = CGEventSource(stateID: .hidSystemState) else { return }
        for _ in 0..<repeatCount {
            if let down = CGEvent(keyboardEventSource: src, virtualKey: keyCode, keyDown: true),
               let up = CGEvent(keyboardEventSource: src, virtualKey: keyCode, keyDown: false) {
                down.post(tap: .cghidEventTap)
                up.post(tap: .cghidEventTap)
            }
        }
    }

    // MARK: - macOS Input Method Menu Bar (Flat top-level items only — 100% IMK XPC reliable)

    override func menu() -> NSMenu! {
        let menu = NSMenu(title: "Keyling")
        let cfg = bridge.getConfig()
        let l10n = L10n.shared
        l10n.apply(setting: cfg?.ui_language)

        let modeTitle = (cfg?.input_mode == "english") ? l10n.t(.menuModeEn) : l10n.t(.menuModeZh)
        let modeItem = NSMenuItem(title: modeTitle, action: #selector(toggleInputModeMenu(_:)), keyEquivalent: "")
        modeItem.target = self
        menu.addItem(modeItem)

        let enCandEnabled = cfg?.enable_english_candidates ?? true
        let enCandTitle = enCandEnabled ? l10n.t(.menuEnCandOn) : l10n.t(.menuEnCandOff)
        let enCandItem = NSMenuItem(title: enCandTitle, action: #selector(toggleEnglishCandidatesMenu(_:)), keyEquivalent: "")
        enCandItem.target = self
        enCandItem.state = enCandEnabled ? .on : .off
        menu.addItem(enCandItem)

        let trTitle = (cfg?.translation_mode == "ai") ? l10n.t(.menuTransAi) : l10n.t(.menuTransTrad)
        let trItem = NSMenuItem(title: trTitle, action: #selector(toggleTranslationModeMenu(_:)), keyEquivalent: "")
        trItem.target = self
        menu.addItem(trItem)

        let netTitle = (cfg?.network_enabled ?? true) ? l10n.t(.menuNetOn) : l10n.t(.menuNetOff)
        let netItem = NSMenuItem(title: netTitle, action: #selector(toggleNetworkMenu(_:)), keyEquivalent: "")
        netItem.target = self
        menu.addItem(netItem)

        let orientTitle = (cfg?.candidate_orientation == "vertical") ? l10n.t(.menuLayoutVert) : l10n.t(.menuLayoutHoriz)
        let orientItem = NSMenuItem(title: orientTitle, action: #selector(toggleOrientationMenu(_:)), keyEquivalent: "")
        orientItem.target = self
        menu.addItem(orientItem)

        let curSchemeLabel = l10n.pinyinSchemeLabel(cfg?.pinyin_scheme ?? "full_pinyin")
        let schemeItem = NSMenuItem(title: l10n.menuPinyinScheme(curSchemeLabel), action: #selector(cyclePinyinSchemeMenu(_:)), keyEquivalent: "")
        schemeItem.target = self
        menu.addItem(schemeItem)

        menu.addItem(.separator())

        // Flat top-level theme switcher items (NO submenu — macOS TextInputMenuAgent drops submenu XPC callbacks!)
        let themeHeader = NSMenuItem(title: l10n.t(.menuSwitchThemeHeader), action: nil, keyEquivalent: "")
        themeHeader.isEnabled = false
        menu.addItem(themeHeader)

        let themes = bridge.listThemes()
        Self.menuThemeIds = themes.map { $0.id }
        let slotSelectors: [Selector] = [
            #selector(selectThemeSlot0(_:)),
            #selector(selectThemeSlot1(_:)),
            #selector(selectThemeSlot2(_:)),
            #selector(selectThemeSlot3(_:)),
            #selector(selectThemeSlot4(_:)),
            #selector(selectThemeSlot5(_:)),
            #selector(selectThemeSlot6(_:)),
            #selector(selectThemeSlot7(_:)),
            #selector(selectThemeSlot8(_:)),
            #selector(selectThemeSlot9(_:)),
        ]
        for (idx, t) in themes.prefix(slotSelectors.count).enumerated() {
            let isCurrent = (t.id == cfg?.active_theme_id)
            let item = NSMenuItem(title: t.name, action: slotSelectors[idx], keyEquivalent: "")
            item.target = self
            item.state = isCurrent ? .on : .off
            menu.addItem(item)
        }

        menu.addItem(.separator())

        let clipItem = NSMenuItem(title: l10n.t(.menuOpenClipboard), action: #selector(openClipboardMenu(_:)), keyEquivalent: "")
        clipItem.target = self
        menu.addItem(clipItem)

        if let available = UpdateChecker.shared.cachedAvailableUpdate() {
            let updateItem = NSMenuItem(
                title: l10n.menuUpdateAvailable(available.version),
                action: #selector(openUpdatePromptMenu(_:)),
                keyEquivalent: ""
            )
            updateItem.target = self
            menu.addItem(updateItem)
        }

        let prefsItem = NSMenuItem(title: l10n.t(.menuPreferences), action: #selector(openPreferencesMenu(_:)), keyEquivalent: "")
        prefsItem.target = self
        menu.addItem(prefsItem)

        self.cachedMenu = menu
        return menu
    }

    private static let orderedSchemes: [String] = [
        "full_pinyin",
        "xiaohe",
        "microsoft",
        "ziranma",
        "sogou",
        "zhineng_abc",
    ]

    private func syncSystemInputMode(mode: String, client sender: Any?) {
        let targetModeId = (mode == "english")
            ? "com.keyling.inputmethod.Keyling.en"
            : "com.keyling.inputmethod.Keyling.zh"
        guard Self.lastSystemInputModeId != targetModeId else { return }
        Self.lastSystemInputModeId = targetModeId
        if let textInput = (sender ?? self.client() ?? self.lastClient) as? IMKTextInput {
            textInput.selectMode(targetModeId)
        }
    }

    @objc func toggleInputModeMenu(_ sender: Any?) {
        os_log("Menu action: toggleInputModeMenu", log: Self.menuLog, type: .default)
        guard var cfg = bridge.getConfig() else { return }
        cfg.input_mode = (cfg.input_mode == "chinese") ? "english" : "chinese"
        bridge.updateConfig(cfg)
        syncSystemInputMode(mode: cfg.input_mode, client: self.client() ?? self.lastClient)
        LlimeIPC.notifyExternalStateDidChange()
        NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
    }

    @objc func toggleEnglishCandidatesMenu(_ sender: Any?) {
        guard var cfg = bridge.getConfig() else { return }
        cfg.enable_english_candidates.toggle()
        let ok = bridge.updateConfig(cfg)
        os_log(
            "Menu action: toggleEnglishCandidatesMenu -> %{public}@ (mode=%{public}@, saved=%{public}@)",
            log: Self.menuLog,
            type: .default,
            cfg.enable_english_candidates ? "ON" : "OFF",
            cfg.input_mode,
            ok ? "true" : "false"
        )
        if !cfg.enable_english_candidates && cfg.input_mode == "english" {
            hadMarkedText = false
            panel.hide()
        }
        LlimeIPC.notifyExternalStateDidChange()
        NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
    }

    @objc func toggleTranslationModeMenu(_ sender: Any?) {
        os_log("Menu action: toggleTranslationModeMenu", log: Self.menuLog, type: .default)
        guard var cfg = bridge.getConfig() else { return }
        cfg.translation_mode = (cfg.translation_mode == "traditional") ? "ai" : "traditional"
        bridge.updateConfig(cfg)
        LlimeIPC.notifyExternalStateDidChange()
        NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
    }

    @objc func toggleNetworkMenu(_ sender: Any?) {
        os_log("Menu action: toggleNetworkMenu", log: Self.menuLog, type: .default)
        guard var cfg = bridge.getConfig() else { return }
        cfg.network_enabled.toggle()
        bridge.updateConfig(cfg)
        LlimeIPC.notifyExternalStateDidChange()
        NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
    }

    @objc func toggleOrientationMenu(_ sender: Any?) {
        os_log("Menu action: toggleOrientationMenu", log: Self.menuLog, type: .default)
        guard var cfg = bridge.getConfig() else { return }
        cfg.candidate_orientation = (cfg.candidate_orientation == "horizontal") ? "vertical" : "horizontal"
        bridge.updateConfig(cfg)
        LlimeIPC.notifyExternalStateDidChange()
        NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
    }

    @objc func cyclePinyinSchemeMenu(_ sender: Any?) {
        os_log("Menu action: cyclePinyinSchemeMenu", log: Self.menuLog, type: .default)
        guard var cfg = bridge.getConfig() else { return }
        let curIdx = Self.orderedSchemes.firstIndex(of: cfg.pinyin_scheme) ?? 0
        let nextIdx = (curIdx + 1) % Self.orderedSchemes.count
        cfg.pinyin_scheme = Self.orderedSchemes[nextIdx]
        bridge.updateConfig(cfg)
        LlimeIPC.notifyExternalStateDidChange()
        NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
    }

    private func applyMenuTheme(slotIndex: Int) {
        guard slotIndex < Self.menuThemeIds.count else { return }
        let themeId = Self.menuThemeIds[slotIndex]
        os_log("Menu action: applyMenuTheme slot=%d id=%{public}@", log: Self.menuLog, type: .default, slotIndex, themeId)
        guard var cfg = bridge.getConfig() else { return }
        cfg.active_theme_id = themeId
        bridge.updateConfig(cfg)
        ThemeImageCache.shared.clear()
        LlimeIPC.notifyExternalStateDidChange()
        NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
    }

    @objc func selectThemeSlot0(_ sender: Any?) { applyMenuTheme(slotIndex: 0) }
    @objc func selectThemeSlot1(_ sender: Any?) { applyMenuTheme(slotIndex: 1) }
    @objc func selectThemeSlot2(_ sender: Any?) { applyMenuTheme(slotIndex: 2) }
    @objc func selectThemeSlot3(_ sender: Any?) { applyMenuTheme(slotIndex: 3) }
    @objc func selectThemeSlot4(_ sender: Any?) { applyMenuTheme(slotIndex: 4) }
    @objc func selectThemeSlot5(_ sender: Any?) { applyMenuTheme(slotIndex: 5) }
    @objc func selectThemeSlot6(_ sender: Any?) { applyMenuTheme(slotIndex: 6) }
    @objc func selectThemeSlot7(_ sender: Any?) { applyMenuTheme(slotIndex: 7) }
    @objc func selectThemeSlot8(_ sender: Any?) { applyMenuTheme(slotIndex: 8) }
    @objc func selectThemeSlot9(_ sender: Any?) { applyMenuTheme(slotIndex: 9) }

    @objc func openClipboardMenu(_ sender: Any?) {
        os_log("Menu action: openClipboardMenu", log: Self.menuLog, type: .default)
        ClipboardPanelManager.shared.toggle(client: self.client() ?? self.lastClient)
    }

    @objc func openPreferencesMenu(_ sender: Any?) {
        os_log("Menu action: openPreferencesMenu", log: Self.menuLog, type: .default)
        PreferencesWindowController.shared.openFromIMK()
    }

    @objc func openUpdatePromptMenu(_ sender: Any?) {
        os_log("Menu action: openUpdatePromptMenu", log: Self.menuLog, type: .default)
        UpdatePromptWindowController.shared.openPromptFromIMK()
    }
}

extension Notification.Name {
    static let llimeConfigDidChange = Notification.Name("LlimeConfigDidChange")
    static let llimeLocaleDidChange = Notification.Name("LlimeLocaleDidChange")
}
