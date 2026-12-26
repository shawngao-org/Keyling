import Cocoa
import Carbon
import InputMethodKit
import os.log

/// macOS InputMethodKit (IMK) Controller bridging native keystrokes to Rust `llime-core`.
@objc(LLIMKInputController)
final class LLIMKInputController: IMKInputController {
    private let bridge = LlimeBridge.shared
    private let panel = CandidateWindowManager.shared

    /// Tracks whether we currently have active marked text in the host client so we never call
    /// redundant `setMarkedText("")` on unhandled keys or right after `insertText`, nor resend
    /// identical XPC `setMarkedText` payloads when navigating candidate rows (`↑`/`↓`/`←`/`→`/`Tab`).
    private var hadMarkedText = false
    private var lastMarkedText: String = ""
    private var lastMarkedCaret: Int = -1
    /// Retain the last returned NSMenu across IMK XPC callbacks so items are never prematurely released.
    private var cachedMenu: NSMenu?
    /// Ordered list of theme IDs mapped to dedicated top-level selectors `selectThemeSlot0(_:)`..`selectThemeSlot9(_:)`
    /// (macOS TextInputMenuAgent does NOT forward NSMenu submenu actions over XPC to IMKServer, and strips
    /// `representedObject`, so flat top-level items with dedicated selectors are 100% reliable!).
    /// Tracks the last active IMK client so mouse clicks on the floating candidate panel
    /// always deliver text to the right client even across multi-window controller instances.
    private var lastClient: Any?
    var currentEffectiveClient: Any? { self.client() ?? self.lastClient }
    /// Tracks the single currently focused `LLIMKInputController` across the process.
    /// macOS InputMethodKit delivers XPC `activateServer` and `deactivateServer` asynchronously per client
    /// connection, so `controllerB.activateServer` (and even `controllerB.handle`) frequently arrives BEFORE
    /// `controllerA.deactivateServer`; guarding `resetComposition()` / `panel.hide()` with ownership prevents
    /// delayed `deactivateServer` callbacks on old contexts from wiping active candidates mid-typing!
    private static weak var currentActiveController: LLIMKInputController?
    private static var menuThemeIds: [String] = []
    /// Tracks the last macOS system input mode ID (`...Keyling.zh` vs `...Keyling.en`) actually observed via
    /// `setValue(_:forTag:client:)` — kept strictly separate from programmatic `selectMode` requests so
    /// WeChat/Qt clients that drop or delay `selectMode` cannot desynchronize or bounce back ZH/EN switches.
    private static var lastObservedSystemModeId: String?
    /// Set when Keyling itself initiates `selectMode(...)` after an in-session Shift/menu toggle.
    /// Kept until the user explicitly changes input source from outside (menu bar / Ctrl+Space / CapsLock),
    /// preventing delayed or stale per-widget `setValue` callbacks (even seconds later!) from reverting our mode.
    private static var expectedProgrammaticModeId: String?
    private static var lastActivateTime: TimeInterval = 0
    private static var hasCompletedColdStartSync = false
    private static var isRebindingAfterWake = false
    private static var globalTISObserver: NSObjectProtocol?
    private static let menuLog = OSLog(subsystem: "com.keyling.inputmethod", category: "Menu")

    private static var monotonicNow: TimeInterval {
        ProcessInfo.processInfo.systemUptime
    }

    /// Observes real macOS TIS input-source changes (top menu bar click, Ctrl+Space, or system CapsLock)
    /// so we distinguish genuine user system switches from stale per-widget `setValue` callbacks in WeChat/Qt.
    static func installGlobalTISObserverIfNeeded() {
        guard globalTISObserver == nil else { return }
        globalTISObserver = DistributedNotificationCenter.default().addObserver(
            forName: Notification.Name(kTISNotifySelectedKeyboardInputSourceChanged as String),
            object: nil,
            queue: .main
        ) { _ in
            guard let liveId = currentSystemInputSourceId() else { return }
            guard liveId.hasPrefix("com.keyling.inputmethod.Keyling.") else { return }
            lastObservedSystemModeId = liveId

            // If this matches our own `selectMode` request, confirm & keep our mode untouched
            if let expected = expectedProgrammaticModeId, liveId == expected {
                ImkDiagLog.log("TIS confirmed programmatic mode: \(liveId)")
                return
            }

            // Otherwise, the user explicitly picked Keyling.zh or Keyling.en from macOS system UI / CapsLock!
            expectedProgrammaticModeId = nil
            guard var cfg = LlimeBridge.shared.getConfig() else { return }
            if !cfg.enable_english_mode {
                if cfg.input_mode != "chinese" {
                    cfg.input_mode = "chinese"
                    LlimeBridge.shared.updateConfig(cfg)
                }
                return
            }
            let targetMode = liveId.hasSuffix(".en") ? "english" : "chinese"
            if cfg.input_mode != targetMode {
                ImkDiagLog.log("TIS external user switch -> \(targetMode) (\(liveId))")
                cfg.input_mode = targetMode
                LlimeBridge.shared.updateConfig(cfg)
                LlimeIPC.notifyExternalStateDidChange()
                NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
            }
        }
    }

    /// Fallback invoked if a Shift tap occurs in WeChat/Qt while no controller instance is currently active.
    @discardableResult
    static func triggerStandaloneModifierSwitchFallback(key: String) -> Bool {
        let dto = KeyEventDTO(key: key, text: "", shift: false, ctrl: false, alt: false, cmd: false, is_modifier_tap: true)
        guard let resp = LlimeBridge.shared.handleKey(dto), resp.handled else {
            return false
        }
        ImkDiagLog.log("Standalone modifier switch (\(key)) -> \(resp.snapshot.input_mode)")
        if let theme = LlimeBridge.shared.getActiveTheme() {
            CandidateWindowManager.shared.update(snapshot: resp.snapshot, theme: theme, client: nil, anchorMoved: false)
        }
        return true
    }

    static func clearProgrammaticModeState() {
        expectedProgrammaticModeId = nil
    }

    static func isKeylingCurrentlyActiveInputSource() -> Bool {
        currentSystemInputSourceId()?.hasPrefix("com.keyling.inputmethod.Keyling") == true
    }

    /// Returns the live IMK client ONLY when Keyling is currently the active macOS TIS input source.
    static var activeClientForGlobalClipboard: Any? {
        guard isKeylingCurrentlyActiveInputSource() else { return nil }
        return currentActiveController?.currentEffectiveClient
    }

    /// Clears any active inline marked text & resets Rust composition before presenting the global Clipboard Panel.
    static func prepareForGlobalClipboardPanel() {
        guard isKeylingCurrentlyActiveInputSource() else { return }
        if let controller = currentActiveController {
            controller.clearCompositionForClipboardPanel(client: controller.currentEffectiveClient)
        } else {
            _ = LlimeBridge.shared.resetComposition()
            CandidateWindowManager.shared.hide()
        }
    }

    /// Called by `LLIMKAppDelegate` right before macOS sleeps or locks the screen.
    static func handleWillSleepOrLock() {
        ImkDiagLog.log("handleWillSleepOrLock")
        ModifierTapCoordinator.shared.clearPendingTap()
        _ = LlimeBridge.shared.resetComposition()
        CandidateWindowManager.shared.hide()
        ClipboardPanelManager.shared.hide()
    }

    /// Called by `LLIMKAppDelegate` after macOS wakes from sleep or unlocks the screen.
    static func handleDidWakeOrUnlock(triggerRebind: Bool) {
        ImkDiagLog.log("handleDidWakeOrUnlock(triggerRebind=\(triggerRebind))")
        SecureInputDetector.shared.invalidateTerminalCache()
        ModifierTapCoordinator.shared.resetAfterSleepOrWake()
        CandidateWindowManager.shared.resetAfterWakeOrUnlock()

        // If Keyling.en (smRoman) was active when entering WeChat after wake, ensure CJK-capable Keyling.zh is selected
        if let liveSysId = currentSystemInputSourceId(),
           liveSysId.hasPrefix("com.keyling.inputmethod.Keyling."),
           expectedProgrammaticModeId == nil {
            lastObservedSystemModeId = liveSysId
            if var cfg = LlimeBridge.shared.getConfig() {
                let targetMode = (cfg.enable_english_mode && liveSysId.hasSuffix(".en")) ? "english" : "chinese"
                if cfg.input_mode != targetMode {
                    cfg.input_mode = targetMode
                    LlimeBridge.shared.updateConfig(cfg)
                    LlimeIPC.notifyExternalStateDidChange()
                    NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
                }
            }
        }

        guard triggerRebind, !isRebindingAfterWake else { return }
        schedulePostWakeSessionRebind()
    }

    /// Safely bounces macOS TIS (Keyling.zh -> ASCII -> Keyling.zh) once after wake/unlock so apps that cache
    /// dead `IMKInputSession` handles across sleep (notably WeChat 4.x Qt 6) transparently reconnect.
    /// NOTE: Always rebinds to `com.keyling.inputmethod.Keyling.zh` (`smSimpChinese`) if frontmost app is WeChat,
    /// because Qt 6 `QNSView` disables CJK composition if bound to a `smRoman` (`Keyling.en`) source!
    private static func schedulePostWakeSessionRebind() {
        isRebindingAfterWake = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.9) {
            defer { isRebindingAfterWake = false }

            guard !IsSecureEventInputEnabled() else { return }
            guard !isScreenCurrentlyLocked() else { return }
            guard let originalId = currentSystemInputSourceId(),
                  originalId.hasPrefix("com.keyling.inputmethod.Keyling") else {
                return
            }
            let sinceKeyDown = CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: .keyDown)
            if sinceKeyDown < 0.5 { return }
            if let snap = LlimeBridge.shared.snapshot(), !snap.preedit.isEmpty { return }

            guard let asciiSrc = TISCopyCurrentASCIICapableKeyboardInputSource()?.takeRetainedValue(),
                  let asciiPtr = TISGetInputSourceProperty(asciiSrc, kTISPropertyInputSourceID) else {
                return
            }
            let asciiId = Unmanaged<CFString>.fromOpaque(asciiPtr).takeUnretainedValue() as String
            guard asciiId != originalId else { return }

            let frontBid = NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? ""
            let restoreId = isQtNonSubmodeSwitchingClient(bundleId: frontBid)
                ? "com.keyling.inputmethod.Keyling.zh"
                : originalId

            ImkDiagLog.log("Post-wake IMK rebind: \(originalId) -> \(asciiId) -> \(restoreId)")
            TISSelectInputSource(asciiSrc)

            DispatchQueue.main.asyncAfter(deadline: .now() + 0.08) {
                guard currentSystemInputSourceId() == asciiId else { return }
                let filter = [kTISPropertyInputSourceID as String: restoreId] as CFDictionary
                if let list = TISCreateInputSourceList(filter, false)?.takeRetainedValue() as? [TISInputSource],
                   let target = list.first {
                    TISSelectInputSource(target)
                }
            }
        }
    }

    static func isScreenCurrentlyLocked() -> Bool {
        guard let dict = CGSessionCopyCurrentDictionary() as? [String: Any] else {
            return false
        }
        return (dict["CGSSessionScreenIsLocked"] as? Bool) == true
    }

    /// Qt 6 applications (notably WeChat 4.x `xwechat_mac`) tear down CJK `NSTextInputClient` marked-text
    /// composition and drop `IMKInputSession` whenever the active TIS sub-mode switches to `smRoman` (`Keyling.en`).
    /// Keeping WeChat pinned to `Keyling.zh` (`smSimpChinese`) while toggling ZH/EN internally inside Rust
    /// prevents WeChat from ever losing Chinese composition or disconnecting!
    private static func isQtNonSubmodeSwitchingClient(bundleId: String?) -> Bool {
        guard let bid = bundleId, !bid.isEmpty else { return false }
        return bid == "com.tencent.xinWeChat" || bid.hasPrefix("com.tencent.flue")
    }

    override init!(server: IMKServer!, delegate: Any!, client inputClient: Any!) {
        super.init(server: server, delegate: delegate, client: inputClient)
        lastClient = inputClient
        ModifierTapCoordinator.shared.registerController(self)
        Self.installGlobalTISObserverIfNeeded()
        // Never overwrite panel/async callbacks if another controller is currently active and composing!
        if Self.currentActiveController == nil {
            bindPanelCallbacks()
        }
    }

    private func bindPanelCallbacks() {
        bridge.onAsyncSnapshot = { [weak self] snap in
            guard let self = self, let theme = self.bridge.getActiveTheme() else { return }
            self.panel.updateAsync(snapshot: snap, theme: theme)
            if snap.translation_status == "not_found" {
                self.triggerLocalOfflineNeuralFallbackIfNeeded(snapshot: snap)
            }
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
        // When built-in English mode is disabled, do NOT register for `.flagsChanged` at all so
        // macOS / Electron / Termius handle Caps Lock (`中/英`) & Shift completely natively with zero IMK interception!
        if bridge.getConfig()?.enable_english_mode ?? true {
            let mask: NSEvent.EventTypeMask = [.keyDown, .flagsChanged]
            return Int(mask.rawValue)
        }
        return Int(NSEvent.EventTypeMask.keyDown.rawValue)
    }

    override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        Self.installGlobalTISObserverIfNeeded()
        Self.lastActivateTime = Self.monotonicNow
        let previousActive = Self.currentActiveController
        Self.currentActiveController = self
        lastClient = sender ?? self.client()
        let clientBid = (lastClient as? IMKTextInput)?.bundleIdentifier()
            ?? NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "unknown"
        ImkDiagLog.log("activateServer client=\(clientBid) sysMode=\(Self.currentSystemInputSourceId() ?? "nil")")

        // If switching from a different controller whose `deactivateServer` hasn't arrived over XPC yet,
        // clear any leftover uncommitted preedit before typing begins in the new context.
        if let prev = previousActive, prev !== self {
            if let snap = bridge.snapshot(), !snap.preedit.isEmpty {
                _ = bridge.resetComposition()
                panel.hide()
            }
        }

        SecureInputDetector.shared.invalidateTerminalCache()
        bindPanelCallbacks()
        ModifierTapCoordinator.shared.activate(controller: self)

        if !Self.hasCompletedColdStartSync {
            Self.hasCompletedColdStartSync = true
            if let liveSysId = Self.currentSystemInputSourceId(),
               liveSysId.hasPrefix("com.keyling.inputmethod.Keyling.") {
                Self.lastObservedSystemModeId = liveSysId
                if var cfg = bridge.getConfig() {
                    let targetMode = (cfg.enable_english_mode && liveSysId.hasSuffix(".en")) ? "english" : "chinese"
                    if cfg.input_mode != targetMode {
                        cfg.input_mode = targetMode
                        bridge.updateConfig(cfg)
                        LlimeIPC.notifyExternalStateDidChange()
                        NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
                    }
                }
            }
        }

        // If entering WeChat while TIS was left on `Keyling.en` (`smRoman`) by another app, switch TIS back
        // to `Keyling.zh` (`smSimpChinese`) so Qt 6 `QNSView` enables full CJK IMK composition!
        if Self.isQtNonSubmodeSwitchingClient(bundleId: clientBid),
           Self.currentSystemInputSourceId() == "com.keyling.inputmethod.Keyling.en" {
            Self.expectedProgrammaticModeId = "com.keyling.inputmethod.Keyling.zh"
            DispatchQueue.main.async { [weak self] in
                let rawClient: Any? = self?.lastClient ?? self?.client()
                if let ti = rawClient as? IMKTextInput {
                    ti.selectMode("com.keyling.inputmethod.Keyling.zh")
                }
            }
        }

        if SecureInputDetector.shared.shouldBypassForPasswordInput(client: lastClient) {
            clearActiveCompositionForSecureInput(client: lastClient)
        } else if !Self.isQtNonSubmodeSwitchingClient(bundleId: clientBid),
                  let cfg = bridge.getConfig(),
                  cfg.enable_english_mode {
            let expectedModeId = (cfg.input_mode == "english")
                ? "com.keyling.inputmethod.Keyling.en"
                : "com.keyling.inputmethod.Keyling.zh"
            if let liveSysId = Self.currentSystemInputSourceId(),
               liveSysId.hasPrefix("com.keyling.inputmethod.Keyling."),
               liveSysId != expectedModeId {
                syncSystemInputMode(mode: cfg.input_mode, client: lastClient)
            }
        }
    }

    override func setValue(_ value: Any!, forTag tag: Int, client sender: Any!) {
        super.setValue(value, forTag: tag, client: sender)
        guard tag == kTextServiceInputModePropertyTag,
              let modeId = value as? String else { return }

        let clientBid = ((sender ?? lastClient) as? IMKTextInput)?.bundleIdentifier()
            ?? NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "unknown"
        let prevObserved = Self.lastObservedSystemModeId
        Self.lastObservedSystemModeId = modeId

        // 1. Inside WeChat/Qt, TIS stays pinned to `Keyling.zh` (`smSimpChinese`) while ZH/EN toggles in-memory,
        //    so per-widget `setValue` callbacks from WeChat must never overwrite our live `input_mode`!
        if Self.isQtNonSubmodeSwitchingClient(bundleId: clientBid) && Self.expectedProgrammaticModeId != nil {
            ImkDiagLog.log("setValue ignored in Qt client=\(clientBid) modeId=\(modeId) expected=\(Self.expectedProgrammaticModeId ?? "nil")")
            return
        }

        // 2. If Keyling itself initiated an in-session Shift/menu mode switch (`expectedProgrammaticModeId`),
        //    never let a delayed or stale per-document `setValue` callback revert our mode!
        //    (Real external user switches via menu bar / CapsLock are handled deterministically in `globalTISObserver`.)
        if let expected = Self.expectedProgrammaticModeId {
            if modeId == expected {
                ImkDiagLog.log("setValue matched expected programmatic mode=\(modeId) client=\(clientBid)")
            } else {
                ImkDiagLog.log("setValue ignored stale mode=\(modeId) while expected=\(expected) client=\(clientBid)")
            }
            return
        }

        // 3. Ignore repeated callbacks for the exact same system input mode
        guard modeId != prevObserved else { return }

        guard var cfg = bridge.getConfig() else { return }
        if !cfg.enable_english_mode {
            if cfg.input_mode != "chinese" {
                cfg.input_mode = "chinese"
                bridge.updateConfig(cfg)
            }
            if modeId.hasSuffix(".en") {
                syncSystemInputMode(mode: "chinese", client: sender ?? lastClient)
            }
            return
        }
        if modeId.hasSuffix(".en") && cfg.input_mode != "english" {
            ImkDiagLog.log("setValue external switch -> english (\(modeId)) client=\(clientBid)")
            cfg.input_mode = "english"
            bridge.updateConfig(cfg)
            LlimeIPC.notifyExternalStateDidChange()
            NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
        } else if modeId.hasSuffix(".zh") && cfg.input_mode != "chinese" {
            ImkDiagLog.log("setValue external switch -> chinese (\(modeId)) client=\(clientBid)")
            cfg.input_mode = "chinese"
            bridge.updateConfig(cfg)
            LlimeIPC.notifyExternalStateDidChange()
            NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
        }
    }

    override func deactivateServer(_ sender: Any!) {
        let clientBid = ((sender ?? lastClient) as? IMKTextInput)?.bundleIdentifier() ?? "unknown"
        ModifierTapCoordinator.shared.deactivate(controller: self)
        if hadMarkedText {
            if let textInput = (sender ?? lastClient) as? IMKTextInput {
                textInput.setMarkedText(
                    "",
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                )
            }
            hadMarkedText = false
        }
        lastMarkedText = ""
        lastMarkedCaret = -1
        // Only reset shared Rust composition & hide the floating candidate panel if this controller
        // is still the active owner! When macOS XPC delivers `controllerB.activateServer` (and initial keystrokes)
        // BEFORE `controllerA.deactivateServer`, resetting unconditionally would hide `controllerB`'s live candidates!
        if Self.currentActiveController == nil || Self.currentActiveController === self {
            ImkDiagLog.log("deactivateServer client=\(clientBid)")
            Self.currentActiveController = nil
            _ = bridge.resetComposition()
            panel.hide()
            ClipboardPanelManager.shared.hide()
        } else {
            ImkDiagLog.log("deactivateServer skipped reset/hide (superseded by active controller) client=\(clientBid)")
        }
        super.deactivateServer(sender)
    }

    override func commitComposition(_ sender: Any!) {
        let isOwner = (Self.currentActiveController == nil || Self.currentActiveController === self)
        if hadMarkedText {
            if isOwner, let snap = bridge.snapshot(), !snap.preedit.isEmpty {
                if let textInput = (sender ?? lastClient) as? IMKTextInput {
                    textInput.insertText(snap.preedit, replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
                }
            } else if let textInput = (sender ?? lastClient) as? IMKTextInput {
                textInput.setMarkedText(
                    "",
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                )
            }
            hadMarkedText = false
        }
        lastMarkedText = ""
        lastMarkedCaret = -1
        if isOwner {
            _ = bridge.resetComposition()
            panel.hide()
        }
    }

    private static let matchingEmptyPairs: Set<String> = [
        "()", "[]", "{}", "\"\"", "''", "``",
        "（）", "【】", "《》", "“”", "‘’"
    ]

    private func clearActiveCompositionForSecureInput(client sender: Any?) {
        clearCompositionForClipboardPanel(client: sender)
        ClipboardPanelManager.shared.hide()
    }

    private func clearCompositionForClipboardPanel(client sender: Any?) {
        ModifierTapCoordinator.shared.clearPendingTap()
        if hadMarkedText {
            if let textInput = (sender ?? currentEffectiveClient) as? IMKTextInput {
                textInput.setMarkedText(
                    "",
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                )
            }
            hadMarkedText = false
        }
        lastMarkedText = ""
        lastMarkedCaret = -1
        _ = bridge.resetComposition()
        panel.hide()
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
                ModifierTapCoordinator.shared.clearPendingTap()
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
            if bridge.getConfig()?.enable_english_mode ?? true {
                ModifierTapCoordinator.shared.handleIMKFlagsChanged(event, controller: self, client: sender)
            }
            // Always return `false` for `.flagsChanged` so host apps (especially WeChat/Qt/Electron)
            // always receive the matching Shift-up event and never get stuck with Shift held down.
            return false
        }
        if event.type != .keyDown {
            return false
        }

        // Re-claim active controller ownership immediately on `.keyDown` in case Chrome / Electron / Qt / JetBrains
        // fired a transient `deactivateServer` without re-sending `activateServer` before the next key press!
        if Self.currentActiveController !== self {
            Self.currentActiveController = self
            bindPanelCallbacks()
        }

        // Invalidate negative PTY cache on Enter/Ctrl-C so a `sudo`/`ssh` password prompt spawned
        // right after pressing Enter is detected immediately on the very first password character.
        let keyCode = Int(event.keyCode)
        if keyCode == kVK_Return || keyCode == kVK_ANSI_KeypadEnter || keyCode == kVK_Escape {
            SecureInputDetector.shared.invalidateTerminalCache()
        }

        // Any normal key press cancels a pending standalone Shift tap
        ModifierTapCoordinator.shared.noteKeyDown()

        // Win+V-style Clipboard History Panel: intercept navigation when visible, or fallback-toggle via shortcut
        if ClipboardPanelManager.shared.isVisible {
            if ClipboardPanelManager.shared.handleKeyEvent(event, client: sender) {
                return true
            }
        } else if !GlobalClipboardHotkeyManager.shared.didRecentlyTriggerGlobalToggle,
                  ClipboardPanelManager.shared.matchesConfiguredShortcut(event) {
            if bridge.getConfig()?.clipboard_history_enabled == true {
                clearCompositionForClipboardPanel(client: sender)
                ClipboardPanelManager.shared.show(client: sender)
                return true
            }
        } else if GlobalClipboardHotkeyManager.shared.didRecentlyTriggerGlobalToggle,
                  ClipboardPanelManager.shared.matchesConfiguredShortcut(event) {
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

    @discardableResult
    func triggerModifierSwitch(key: String, client sender: Any?) -> Bool {
        let dto = KeyEventDTO(key: key, text: "", shift: false, ctrl: false, alt: false, cmd: false, is_modifier_tap: true)
        if let resp = bridge.handleKey(dto), resp.handled {
            let effective = sender ?? self.currentEffectiveClient
            let bid = (effective as? IMKTextInput)?.bundleIdentifier()
                ?? NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "unknown"
            ImkDiagLog.log("triggerModifierSwitch(\(key)) -> \(resp.snapshot.input_mode) client=\(bid)")
            applyResponse(resp, client: effective)
            return true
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
        let effectiveClient = sender ?? self.client() ?? self.lastClient
        let textInput = effectiveClient as? IMKTextInput

        let didCommit: Bool
        if let textInput = textInput, let commit = resp.commit_text, !commit.isEmpty {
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

        // Update inline marked text cleanly with accurate Pinyin caret position.
        // Skip redundant XPC `setMarkedText` calls when navigating candidates/rows (`!didCommit` and text+caret unchanged)
        // so Electron, Chromium, Qt, and JetBrains clients never flush or perturb inline caret bounds during expanded browsing!
        let inlineText = resp.snapshot.display_preedit.isEmpty ? resp.snapshot.preedit : resp.snapshot.display_preedit
        if let textInput = textInput {
            if !inlineText.isEmpty {
                let clampedCaret = min(max(0, resp.snapshot.display_preedit_cursor), inlineText.utf16.count)
                if didCommit || !hadMarkedText || inlineText != lastMarkedText || clampedCaret != lastMarkedCaret {
                    let attrs: [NSAttributedString.Key: Any] = [
                        .underlineStyle: NSUnderlineStyle.single.rawValue
                    ]
                    let marked = NSAttributedString(string: inlineText, attributes: attrs)
                    textInput.setMarkedText(
                        marked,
                        selectionRange: NSRange(location: clampedCaret, length: 0),
                        replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                    )
                    lastMarkedText = inlineText
                    lastMarkedCaret = clampedCaret
                }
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
                lastMarkedText = ""
                lastMarkedCaret = -1
            }
        }

        if let theme = bridge.getActiveTheme() ?? bridge.reloadThemes().first {
            panel.update(snapshot: resp.snapshot, theme: theme, client: effectiveClient, anchorMoved: didCommit)
        }

        // Keep macOS top menu bar icon (MenuIconZh.pdf vs MenuIconEn.pdf) synchronized ONLY when built-in English mode is enabled
        if bridge.getConfig()?.enable_english_mode ?? true {
            syncSystemInputMode(mode: resp.snapshot.input_mode, client: effectiveClient)
        }

        // If local dictionary missed when offline (`offline_not_found`) or after online plugins failed (`not_found`),
        // rescue with on-device neural MT (Mozilla Bergamot WASM or Apple Translation.framework) using the
        // reading-disambiguated query (`selected_translation_query`)! Never fire while `st == "loading"` so
        // on-device NMT does not race and cancel Google Translate `dj=1` or OpenAI/Ollama AI translations.
        let st = resp.snapshot.translation_status
        if st == "offline_not_found" || st == "not_found" {
            triggerLocalOfflineNeuralFallbackIfNeeded(snapshot: resp.snapshot)
        }
    }

    private func triggerLocalOfflineNeuralFallbackIfNeeded(snapshot: UiSnapshotDTO) {
        guard !snapshot.target_language_focused,
              snapshot.selected_index < snapshot.candidates.count else {
            return
        }
        let selectedWord = snapshot.candidates[snapshot.selected_index].text
        let sourceLang = snapshot.source_lang
        let targetLang = snapshot.learning_target_lang
        let queryText: String = {
            if let q = snapshot.selected_translation_query, !q.isEmpty {
                return q
            }
            return selectedWord
        }()
        let querySourceLang: String = {
            if let ql = snapshot.selected_translation_query_lang, !ql.isEmpty {
                return ql
            }
            return sourceLang
        }()
        if querySourceLang.lowercased() == targetLang.lowercased() {
            return
        }

        let useBergamot = bridge.getConfig()?.enable_bergamot_offline == true
            && BergamotOfflineTranslator.shared.hasInstalledRoute(sourceLang: querySourceLang, targetLang: targetLang)

        if useBergamot {
            BergamotOfflineTranslator.shared.translateOffline(
                text: queryText,
                sourceLang: querySourceLang,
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
                text: queryText,
                sourceLang: querySourceLang,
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

        let englishModeEnabled = cfg?.enable_english_mode ?? true
        if englishModeEnabled {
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
        }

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

    static func currentSystemInputSourceId() -> String? {
        guard let src = TISCopyCurrentKeyboardInputSource()?.takeRetainedValue(),
              let rawPtr = TISGetInputSourceProperty(src, kTISPropertyInputSourceID) else {
            return nil
        }
        return Unmanaged<CFString>.fromOpaque(rawPtr).takeUnretainedValue() as String
    }

    private func syncSystemInputMode(mode: String, client sender: Any?) {
        // When built-in English mode is disabled, never call `selectMode` or hold programmatic mode expectations
        // (unless recovering from a stray `Keyling.en` sub-mode) so macOS native Caps Lock / ABC switching is untouched.
        if bridge.getConfig()?.enable_english_mode == false {
            Self.expectedProgrammaticModeId = nil
            if Self.currentSystemInputSourceId() == "com.keyling.inputmethod.Keyling.en" {
                let capturedClient = sender ?? self.client() ?? self.lastClient
                DispatchQueue.main.async { [weak self] in
                    let rawClient: Any? = capturedClient ?? self?.client() ?? self?.lastClient
                    if let textInput = rawClient as? IMKTextInput {
                        textInput.selectMode("com.keyling.inputmethod.Keyling.zh")
                    }
                }
            }
            return
        }

        let targetModeId = (mode == "english")
            ? "com.keyling.inputmethod.Keyling.en"
            : "com.keyling.inputmethod.Keyling.zh"
        Self.expectedProgrammaticModeId = targetModeId

        let capturedClient = sender ?? self.client() ?? self.lastClient
        let clientBid = (capturedClient as? IMKTextInput)?.bundleIdentifier()
            ?? NSWorkspace.shared.frontmostApplication?.bundleIdentifier

        // CRITICAL FOR WECHAT 4.x (Qt 6 `QNSView`):
        // Never switch WeChat's active TIS sub-mode into `Keyling.en` (`smRoman` / `Latn`-only), because Qt 6
        // disables CJK `NSTextInputClient` composition and tears down `IMKInputSession` (`deactivateServer`)
        // on `smRoman` sub-modes! Keeping WeChat on `Keyling.zh` (`smSimpChinese`) while toggling ZH/EN
        // internally in Rust keeps both Shift switching and Chinese composition 100% alive in WeChat.
        if Self.isQtNonSubmodeSwitchingClient(bundleId: clientBid) {
            if mode == "chinese" && Self.currentSystemInputSourceId() == "com.keyling.inputmethod.Keyling.en" {
                DispatchQueue.main.async { [weak self] in
                    if let textInput = (capturedClient ?? self?.client() ?? self?.lastClient) as? IMKTextInput {
                        textInput.selectMode("com.keyling.inputmethod.Keyling.zh")
                    }
                }
            }
            return
        }

        if Self.lastObservedSystemModeId == targetModeId {
            return
        }

        // Dispatch asynchronously on the next runloop turn so we never make a re-entrant XPC `selectMode:`
        // call while still inside `handle(_:client:)`.
        DispatchQueue.main.async { [weak self] in
            guard Self.expectedProgrammaticModeId == targetModeId else { return }
            if let textInput = (capturedClient ?? self?.client() ?? self?.lastClient) as? IMKTextInput {
                textInput.selectMode(targetModeId)
            }
        }
    }

    @objc func toggleInputModeMenu(_ sender: Any?) {
        os_log("Menu action: toggleInputModeMenu", log: Self.menuLog, type: .default)
        guard var cfg = bridge.getConfig(), cfg.enable_english_mode else { return }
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
        let activeClient = Self.activeClientForGlobalClipboard
            ?? (Self.isKeylingCurrentlyActiveInputSource() ? (self.client() ?? self.lastClient) : nil)
        if !ClipboardPanelManager.shared.isVisible {
            Self.prepareForGlobalClipboardPanel()
        }
        ClipboardPanelManager.shared.toggle(client: activeClient)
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
