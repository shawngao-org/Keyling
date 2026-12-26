import ApplicationServices
import Carbon
import Cocoa
import CoreGraphics

// MARK: - Shared Clipboard Panel Navigation Actions

enum ClipboardNavigationAction {
    case moveUp
    case moveDown
    case pasteSelected
    case pasteAtIndex(Int)
    case togglePinSelected
    case deleteSelected
    case close
}

// MARK: - Cross-Process Accessibility Trust & Paste Helper

/// Manages macOS Accessibility / CGEvent post trust strictly inside the `Keyling.app` IMK daemon
/// (`com.keyling.inputmethod.Keyling`) and mirrors cached trust status to disk (`ax_status.json`)
/// + IPC notifications for `KeylingPreferences.app` (`com.keyling.preferences`).
///
/// CRITICAL TCC INVARIANT:
/// `Keyling.app` is the background process that posts synthetic `⌘V` via `CGEvent` when pasting in
/// `ABC` / non-Keyling input sources or pasting images. `AXIsProcessTrusted()` and
/// `AXIsProcessTrustedWithOptions([prompt: true])` are per-bundle-ID TCC checks and MUST NEVER be
/// evaluated inside `KeylingPreferences.app`.
enum AccessibilityPasteHelper {
    private struct CachedTrustPayload: Codable {
        let trusted: Bool
    }

    private static var lastWrittenTrust: Bool?

    /// `true` ONLY inside the `Keyling.app` IMK daemon (`com.keyling.inputmethod.Keyling`),
    /// `false` inside the standalone `KeylingPreferences.app` helper.
    static var isDaemonProcess: Bool {
        if Bundle.main.bundleIdentifier == "com.keyling.preferences" {
            return false
        }
        if CommandLine.arguments.contains("--preferences") || CommandLine.arguments.contains("--update-prompt") {
            return false
        }
        if let exeName = CommandLine.arguments.first.map({ ($0 as NSString).lastPathComponent }),
           exeName == "KeylingPreferences" {
            return false
        }
        return true
    }

    private static var statusFileURL: URL? {
        guard let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first else {
            return nil
        }
        let dir = base.appendingPathComponent("Keyling", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir.appendingPathComponent("ax_status.json")
    }

    /// Evaluates live Accessibility / CGEvent-posting permission inside `Keyling.app` daemon
    /// and updates `~/Library/Application Support/Keyling/ax_status.json`.
    static func canSimulatePasteInDaemon() -> Bool {
        guard isDaemonProcess else {
            return readCachedTrustStatus()
        }
        let trusted = AXIsProcessTrusted() || CGPreflightPostEventAccess()
        writeCachedTrustStatus(trusted, force: false)
        return trusted
    }

    /// Safe to call from both `Keyling.app` and `KeylingPreferences.app`.
    static func isDaemonTrustedForUI() -> Bool {
        if isDaemonProcess {
            return canSimulatePasteInDaemon()
        }
        return readCachedTrustStatus()
    }

    /// Forces `Keyling.app` daemon to evaluate live trust status, persist `ax_status.json`,
    /// refresh any open Clipboard panel banner, and broadcast `LlimeIPC.axStatusDidUpdateName`.
    static func syncDaemonTrustStatusAndNotify() {
        guard isDaemonProcess else { return }
        let trusted = AXIsProcessTrusted() || CGPreflightPostEventAccess()
        writeCachedTrustStatus(trusted, force: true)
        ClipboardPanelManager.shared.refreshAccessibilityBannerIfVisible()
        LlimeIPC.notifyAxStatusDidUpdate()
    }

    static func openAccessibilitySettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
            NSWorkspace.shared.open(url)
        }
    }

    /// Prompts macOS TCC to register `Keyling.app` (`com.keyling.inputmethod.Keyling`) in
    /// Privacy & Security -> Accessibility, opens System Settings, and schedules follow-up sync checks.
    static func promptAndOpenSettingsInDaemon() {
        guard isDaemonProcess else {
            requestPromptFromAnyProcess()
            return
        }
        let promptKey = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        let opts = [promptKey: true] as CFDictionary
        _ = AXIsProcessTrustedWithOptions(opts)
        openAccessibilitySettings()
        syncDaemonTrustStatusAndNotify()

        for delay in [1.5, 4.0, 8.0] {
            DispatchQueue.main.asyncAfter(deadline: .now() + delay) {
                syncDaemonTrustStatusAndNotify()
            }
        }
    }

    /// Requests the `Keyling.app` daemon to trigger the TCC Accessibility prompt + open System Settings.
    /// Also opens the System Settings Accessibility pane directly as a fallback if the daemon is not running.
    static func requestPromptFromAnyProcess() {
        if isDaemonProcess {
            promptAndOpenSettingsInDaemon()
        } else {
            LlimeIPC.notifyRequestAccessibilityPrompt()
            openAccessibilitySettings()
        }
    }

    /// Asks `Keyling.app` daemon over IPC to re-evaluate trust immediately and publish fresh `ax_status.json`.
    static func requestRefreshFromPreferences() {
        if isDaemonProcess {
            syncDaemonTrustStatusAndNotify()
        } else {
            LlimeIPC.notifyQueryAccessibilityStatus()
        }
    }

    private static func writeCachedTrustStatus(_ trusted: Bool, force: Bool) {
        guard isDaemonProcess, let url = statusFileURL else { return }
        let previous = lastWrittenTrust
        if !force && previous == trusted && FileManager.default.fileExists(atPath: url.path) {
            return
        }
        lastWrittenTrust = trusted
        if let data = try? JSONEncoder().encode(CachedTrustPayload(trusted: trusted)) {
            try? data.write(to: url, options: .atomic)
        }
        if !force, let prev = previous, prev != trusted {
            ClipboardPanelManager.shared.refreshAccessibilityBannerIfVisible()
            LlimeIPC.notifyAxStatusDidUpdate()
        }
    }

    private static func readCachedTrustStatus() -> Bool {
        guard let url = statusFileURL,
              let data = try? Data(contentsOf: url),
              let decoded = try? JSONDecoder().decode(CachedTrustPayload.self, from: data) else {
            return false
        }
        return decoded.trusted
    }
}

// MARK: - System-Wide Carbon Global Clipboard Hotkey & Transient Navigation Manager

/// Registers the user's configured `open_clipboard` shortcut globally via Carbon `RegisterEventHotKey`
/// inside `Keyling.app` (requiring zero Accessibility / Input Monitoring permission to trigger even in `ABC` mode),
/// and transiently binds navigation hotkeys (`↑`/`↓`/`Enter`/`Space`/`Esc`/`Delete`/`1`–`9`/`P`) ONLY while
/// `ClipboardPanelManager.shared.isVisible` is `true`.
final class GlobalClipboardHotkeyManager {
    static let shared = GlobalClipboardHotkeyManager()

    private static let hotKeySignature: OSType = 0x4B4C_4342 // "KLCB"
    private static let toggleHotKeyID: UInt32 = 1

    private struct KeySpec: Equatable {
        let keyCode: UInt32
        let carbonModifiers: UInt32
    }

    private var isStarted = false
    private var eventHandlerRef: EventHandlerRef?
    private var toggleHotKeyRef: EventHotKeyRef?
    private var registeredToggleSpec: KeySpec?
    private var navigationHotKeyRefs: [EventHotKeyRef] = []
    private var navigationActionByID: [UInt32: ClipboardNavigationAction] = [:]

    private var workspaceObservers: [NSObjectProtocol] = []
    private var lockObserver: NSObjectProtocol?
    private var tisObserver: NSObjectProtocol?
    private var localConfigObserver: NSObjectProtocol?

    private(set) var lastGlobalToggleUptime: TimeInterval = -10

    /// True within 150ms of a Carbon global toggle firing so `LLIMKInputController.handle(_:client:)`
    /// never double-toggles on the same physical keypress while remaining active as a fallback.
    var didRecentlyTriggerGlobalToggle: Bool {
        (ProcessInfo.processInfo.systemUptime - lastGlobalToggleUptime) < 0.15
    }

    private init() {}

    func start() {
        guard AccessibilityPasteHelper.isDaemonProcess, !isStarted else { return }
        isStarted = true
        installEventHandlerIfNeeded()
        installSafetyObservers()
        refreshRegistration()
    }

    func refreshRegistration() {
        guard AccessibilityPasteHelper.isDaemonProcess else { return }
        installEventHandlerIfNeeded()

        let cfg = LlimeBridge.shared.getConfig()
        guard cfg?.clipboard_history_enabled == true,
              let rawBinding = cfg?.shortcuts.open_clipboard,
              let spec = Self.parseHotKeySpec(rawBinding) else {
            unregisterToggleHotKey()
            if !ClipboardPanelManager.shared.isVisible {
                unregisterNavigationHotKeys()
            }
            return
        }

        if toggleHotKeyRef != nil, registeredToggleSpec == spec {
            return
        }

        unregisterToggleHotKey()

        let hotKeyID = EventHotKeyID(signature: Self.hotKeySignature, id: Self.toggleHotKeyID)
        var ref: EventHotKeyRef?
        let status = RegisterEventHotKey(
            spec.keyCode,
            spec.carbonModifiers,
            hotKeyID,
            GetApplicationEventTarget(),
            0,
            &ref
        )
        if status == noErr, let validRef = ref {
            toggleHotKeyRef = validRef
            registeredToggleSpec = spec
            ImkDiagLog.log("GlobalClipboardHotkeyManager: registered '\(rawBinding)' (vk=\(spec.keyCode), mods=\(spec.carbonModifiers))")
        } else {
            toggleHotKeyRef = nil
            registeredToggleSpec = nil
            ImkDiagLog.log("GlobalClipboardHotkeyManager: RegisterEventHotKey failed for '\(rawBinding)' status=\(status)")
        }
    }

    /// Registers transient bare navigation hotkeys (`100`..`117`) strictly while the Clipboard Panel is visible.
    func registerNavigationHotKeys() {
        guard AccessibilityPasteHelper.isDaemonProcess else { return }
        unregisterNavigationHotKeys()
        guard ClipboardPanelManager.shared.isVisible else { return }
        installEventHandlerIfNeeded()

        let pKeyCode = Self.lookupKeyCodeInCurrentASCIILayout(for: "p") ?? UInt32(kVK_ANSI_P)
        let bindings: [(id: UInt32, keyCode: UInt32, action: ClipboardNavigationAction)] = [
            (100, UInt32(kVK_UpArrow), .moveUp),
            (101, UInt32(kVK_DownArrow), .moveDown),
            (102, UInt32(kVK_Return), .pasteSelected),
            (103, UInt32(kVK_ANSI_KeypadEnter), .pasteSelected),
            (104, UInt32(kVK_Space), .pasteSelected),
            (105, UInt32(kVK_Escape), .close),
            (106, UInt32(kVK_Delete), .deleteSelected),
            (107, UInt32(kVK_ForwardDelete), .deleteSelected),
            (108, UInt32(kVK_ANSI_1), .pasteAtIndex(0)),
            (109, UInt32(kVK_ANSI_2), .pasteAtIndex(1)),
            (110, UInt32(kVK_ANSI_3), .pasteAtIndex(2)),
            (111, UInt32(kVK_ANSI_4), .pasteAtIndex(3)),
            (112, UInt32(kVK_ANSI_5), .pasteAtIndex(4)),
            (113, UInt32(kVK_ANSI_6), .pasteAtIndex(5)),
            (114, UInt32(kVK_ANSI_7), .pasteAtIndex(6)),
            (115, UInt32(kVK_ANSI_8), .pasteAtIndex(7)),
            (116, UInt32(kVK_ANSI_9), .pasteAtIndex(8)),
            (117, pKeyCode, .togglePinSelected),
        ]

        for entry in bindings {
            let hkID = EventHotKeyID(signature: Self.hotKeySignature, id: entry.id)
            var ref: EventHotKeyRef?
            let status = RegisterEventHotKey(
                entry.keyCode,
                0,
                hkID,
                GetApplicationEventTarget(),
                0,
                &ref
            )
            if status == noErr, let validRef = ref {
                navigationHotKeyRefs.append(validRef)
                navigationActionByID[entry.id] = entry.action
            }
        }
    }

    /// Unconditionally releases all transient navigation hotkeys so bare keys are never intercepted when hidden.
    func unregisterNavigationHotKeys() {
        guard !navigationHotKeyRefs.isEmpty || !navigationActionByID.isEmpty else { return }
        for ref in navigationHotKeyRefs {
            UnregisterEventHotKey(ref)
        }
        navigationHotKeyRefs.removeAll()
        navigationActionByID.removeAll()
    }

    private func unregisterToggleHotKey() {
        if let ref = toggleHotKeyRef {
            UnregisterEventHotKey(ref)
            toggleHotKeyRef = nil
        }
        registeredToggleSpec = nil
    }

    private func installEventHandlerIfNeeded() {
        guard eventHandlerRef == nil else { return }
        var eventType = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard),
            eventKind: UInt32(kEventHotKeyPressed)
        )
        let selfPtr = Unmanaged.passUnretained(self).toOpaque()
        let status = InstallEventHandler(
            GetApplicationEventTarget(),
            { _, eventRef, userData -> OSStatus in
                guard let eventRef = eventRef, let userData = userData else {
                    return OSStatus(eventNotHandledErr)
                }
                let manager = Unmanaged<GlobalClipboardHotkeyManager>.fromOpaque(userData).takeUnretainedValue()
                return manager.handleCarbonHotKeyEvent(eventRef)
            },
            1,
            &eventType,
            selfPtr,
            &eventHandlerRef
        )
        if status != noErr {
            ImkDiagLog.log("GlobalClipboardHotkeyManager: InstallEventHandler failed status=\(status)")
        }
    }

    private func installSafetyObservers() {
        let wsNC = NSWorkspace.shared.notificationCenter
        workspaceObservers.append(
            wsNC.addObserver(forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main) { [weak self] _ in
                if ClipboardPanelManager.shared.isVisible {
                    ClipboardPanelManager.shared.hide()
                }
                self?.unregisterNavigationHotKeys()
            }
        )
        workspaceObservers.append(
            wsNC.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { [weak self] _ in
                if ClipboardPanelManager.shared.isVisible {
                    ClipboardPanelManager.shared.hide()
                }
                self?.unregisterNavigationHotKeys()
            }
        )
        workspaceObservers.append(
            wsNC.addObserver(forName: NSWorkspace.sessionDidResignActiveNotification, object: nil, queue: .main) { [weak self] _ in
                if ClipboardPanelManager.shared.isVisible {
                    ClipboardPanelManager.shared.hide()
                }
                self?.unregisterNavigationHotKeys()
            }
        )

        lockObserver = DistributedNotificationCenter.default().addObserver(
            forName: Notification.Name("com.apple.screenIsLocked"),
            object: nil,
            queue: .main
        ) { [weak self] _ in
            if ClipboardPanelManager.shared.isVisible {
                ClipboardPanelManager.shared.hide()
            }
            self?.unregisterNavigationHotKeys()
        }

        // Re-evaluate layout-aware letter virtual keycode if user changes physical keyboard layout (e.g. QWERTY <-> Dvorak)
        tisObserver = DistributedNotificationCenter.default().addObserver(
            forName: Notification.Name(kTISNotifySelectedKeyboardInputSourceChanged as String),
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.refreshRegistration()
        }

        localConfigObserver = NotificationCenter.default.addObserver(
            forName: .llimeConfigDidChange,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.refreshRegistration()
        }
    }

    private func handleCarbonHotKeyEvent(_ eventRef: EventRef) -> OSStatus {
        var hotKeyID = EventHotKeyID()
        let status = GetEventParameter(
            eventRef,
            EventParamName(kEventParamDirectObject),
            EventParamType(typeEventHotKeyID),
            nil,
            MemoryLayout<EventHotKeyID>.size,
            nil,
            &hotKeyID
        )
        guard status == noErr, hotKeyID.signature == Self.hotKeySignature else {
            return OSStatus(eventNotHandledErr)
        }

        let id = hotKeyID.id
        if Thread.isMainThread {
            dispatchHotKey(id: id)
        } else {
            DispatchQueue.main.async { [weak self] in
                self?.dispatchHotKey(id: id)
            }
        }
        return noErr
    }

    private func dispatchHotKey(id: UInt32) {
        if id == Self.toggleHotKeyID {
            handleGlobalTogglePressed()
            return
        }

        // Transient navigation hotkeys (IDs 100..120)
        guard ClipboardPanelManager.shared.isVisible else {
            unregisterNavigationHotKeys()
            return
        }
        let activeClient = LLIMKInputController.activeClientForGlobalClipboard
        if SecureInputDetector.shared.shouldBypassForPasswordInput(client: activeClient) {
            ClipboardPanelManager.shared.hide()
            unregisterNavigationHotKeys()
            return
        }
        guard let action = navigationActionByID[id] else {
            return
        }
        ClipboardPanelManager.shared.performNavigationAction(action)
    }

    private func handleGlobalTogglePressed() {
        lastGlobalToggleUptime = ProcessInfo.processInfo.systemUptime

        guard LlimeBridge.shared.getConfig()?.clipboard_history_enabled == true else {
            ClipboardPanelManager.shared.hide()
            return
        }

        let activeClient = LLIMKInputController.activeClientForGlobalClipboard
        if SecureInputDetector.shared.shouldBypassForPasswordInput(client: activeClient) {
            ClipboardPanelManager.shared.hide()
            return
        }

        if ClipboardPanelManager.shared.isVisible {
            ClipboardPanelManager.shared.hide()
        } else {
            LLIMKInputController.prepareForGlobalClipboardPanel()
            ClipboardPanelManager.shared.show(client: activeClient)
        }
    }

    // MARK: - Comprehensive Shortcut String Parsing & NSEvent Matching

    static func parseHotKeyBinding(_ rawBinding: String) -> (keyCode: UInt32, carbonModifiers: UInt32)? {
        guard let spec = parseHotKeySpec(rawBinding) else { return nil }
        return (spec.keyCode, spec.carbonModifiers)
    }

    private static func parseHotKeySpec(_ rawBinding: String) -> KeySpec? {
        guard let components = splitShortcutTokens(rawBinding) else {
            return nil
        }
        var carbonMods: UInt32 = 0
        if components.ctrl { carbonMods |= UInt32(controlKey) }
        if components.shift { carbonMods |= UInt32(shiftKey) }
        if components.alt { carbonMods |= UInt32(optionKey) }
        if components.cmd { carbonMods |= UInt32(cmdKey) }

        let isFunctionKey = functionKeyMap[components.keyToken] != nil
        // Require at least one modifier OR an F1–F20 function key so an accidental bare letter never hijacks typing
        guard carbonMods != 0 || isFunctionKey else {
            return nil
        }
        guard let keyCode = resolveVirtualKeyCode(for: components.keyToken) else {
            return nil
        }
        return KeySpec(keyCode: keyCode, carbonModifiers: carbonMods)
    }

    static func matches(event: NSEvent, binding rawBinding: String) -> Bool {
        guard let components = splitShortcutTokens(rawBinding) else {
            return false
        }
        let isFunctionKey = functionKeyMap[components.keyToken] != nil
        let hasAnyModifier = components.ctrl || components.shift || components.alt || components.cmd
        guard hasAnyModifier || isFunctionKey else {
            return false
        }

        let mods = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if mods.contains(.control) != components.ctrl
            || mods.contains(.shift) != components.shift
            || mods.contains(.option) != components.alt
            || mods.contains(.command) != components.cmd {
            return false
        }

        if let expectedVK = resolveVirtualKeyCode(for: components.keyToken),
           UInt32(event.keyCode) == expectedVK {
            return true
        }

        let actualChars = (event.charactersIgnoringModifiers ?? "").lowercased()
        if !actualChars.isEmpty && actualChars == components.keyToken {
            return true
        }
        return false
    }

    private struct SplitTokens {
        let ctrl: Bool
        let shift: Bool
        let alt: Bool
        let cmd: Bool
        let keyToken: String
    }

    private static func splitShortcutTokens(_ rawBinding: String) -> SplitTokens? {
        let trimmed = rawBinding.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }

        var reqCtrl = false
        var reqShift = false
        var reqAlt = false
        var reqCmd = false
        var keyTokens: [String] = []

        for raw in trimmed.split(separator: "+") {
            let tok = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            guard !tok.isEmpty else { continue }
            switch tok {
            case "ctrl", "control", "⌃":
                reqCtrl = true
            case "shift", "⇧":
                reqShift = true
            case "alt", "option", "opt", "⌥":
                reqAlt = true
            case "cmd", "command", "meta", "super", "⌘":
                reqCmd = true
            default:
                keyTokens.append(tok)
            }
        }

        guard keyTokens.count == 1, let keyToken = keyTokens.first, !keyToken.isEmpty else {
            return nil
        }
        return SplitTokens(ctrl: reqCtrl, shift: reqShift, alt: reqAlt, cmd: reqCmd, keyToken: keyToken)
    }

    private static func resolveVirtualKeyCode(for keyToken: String) -> UInt32? {
        if let fnVK = functionKeyMap[keyToken] {
            return fnVK
        }
        if keyToken.count == 1, let ch = keyToken.first, ch >= "a" && ch <= "z" {
            if let layoutVK = lookupKeyCodeInCurrentASCIILayout(for: ch) {
                return layoutVK
            }
            return ansiLetterMap[keyToken]
        }
        if let digitVK = ansiDigitMap[keyToken] {
            return digitVK
        }
        if let specialVK = specialAndPunctuationKeyMap[keyToken] {
            return specialVK
        }
        return nil
    }

    /// Uses Carbon `UCKeyTranslate` against `TISCopyCurrentASCIICapableKeyboardLayoutInputSource()` so
    /// non-QWERTY layouts (Dvorak, Colemak, Workman, AZERTY) bind the physical key producing `targetLowerChar`.
    private static func lookupKeyCodeInCurrentASCIILayout(for targetLowerChar: Character) -> UInt32? {
        guard let layoutSrc = TISCopyCurrentASCIICapableKeyboardLayoutInputSource()?.takeRetainedValue(),
              let rawDataPtr = TISGetInputSourceProperty(layoutSrc, kTISPropertyUnicodeKeyLayoutData) else {
            return nil
        }
        let layoutData = Unmanaged<CFData>.fromOpaque(rawDataPtr).takeUnretainedValue()
        guard let bytePtr = CFDataGetBytePtr(layoutData) else {
            return nil
        }
        let keyboardLayoutPtr = UnsafeRawPointer(bytePtr).assumingMemoryBound(to: UCKeyboardLayout.self)
        let kbdType = UInt32(LMGetKbdType())
        let target = String(targetLowerChar).lowercased()

        for vk in UInt16(0)..<UInt16(128) {
            var deadKeyState: UInt32 = 0
            var chars = [UniChar](repeating: 0, count: 4)
            var actualLen: Int = 0
            let err = UCKeyTranslate(
                keyboardLayoutPtr,
                vk,
                UInt16(kUCKeyActionDisplay),
                0,
                kbdType,
                OptionBits(kUCKeyTranslateNoDeadKeysMask),
                &deadKeyState,
                chars.count,
                &actualLen,
                &chars
            )
            if err == noErr && actualLen == 1,
               let scalar = UnicodeScalar(chars[0]),
               String(scalar).lowercased() == target {
                return UInt32(vk)
            }
        }
        return nil
    }

    private static let ansiLetterMap: [String: UInt32] = [
        "a": UInt32(kVK_ANSI_A),
        "b": UInt32(kVK_ANSI_B),
        "c": UInt32(kVK_ANSI_C),
        "d": UInt32(kVK_ANSI_D),
        "e": UInt32(kVK_ANSI_E),
        "f": UInt32(kVK_ANSI_F),
        "g": UInt32(kVK_ANSI_G),
        "h": UInt32(kVK_ANSI_H),
        "i": UInt32(kVK_ANSI_I),
        "j": UInt32(kVK_ANSI_J),
        "k": UInt32(kVK_ANSI_K),
        "l": UInt32(kVK_ANSI_L),
        "m": UInt32(kVK_ANSI_M),
        "n": UInt32(kVK_ANSI_N),
        "o": UInt32(kVK_ANSI_O),
        "p": UInt32(kVK_ANSI_P),
        "q": UInt32(kVK_ANSI_Q),
        "r": UInt32(kVK_ANSI_R),
        "s": UInt32(kVK_ANSI_S),
        "t": UInt32(kVK_ANSI_T),
        "u": UInt32(kVK_ANSI_U),
        "v": UInt32(kVK_ANSI_V),
        "w": UInt32(kVK_ANSI_W),
        "x": UInt32(kVK_ANSI_X),
        "y": UInt32(kVK_ANSI_Y),
        "z": UInt32(kVK_ANSI_Z),
    ]

    private static let ansiDigitMap: [String: UInt32] = [
        "0": UInt32(kVK_ANSI_0),
        "1": UInt32(kVK_ANSI_1),
        "2": UInt32(kVK_ANSI_2),
        "3": UInt32(kVK_ANSI_3),
        "4": UInt32(kVK_ANSI_4),
        "5": UInt32(kVK_ANSI_5),
        "6": UInt32(kVK_ANSI_6),
        "7": UInt32(kVK_ANSI_7),
        "8": UInt32(kVK_ANSI_8),
        "9": UInt32(kVK_ANSI_9),
    ]

    private static let functionKeyMap: [String: UInt32] = [
        "f1": UInt32(kVK_F1),
        "f2": UInt32(kVK_F2),
        "f3": UInt32(kVK_F3),
        "f4": UInt32(kVK_F4),
        "f5": UInt32(kVK_F5),
        "f6": UInt32(kVK_F6),
        "f7": UInt32(kVK_F7),
        "f8": UInt32(kVK_F8),
        "f9": UInt32(kVK_F9),
        "f10": UInt32(kVK_F10),
        "f11": UInt32(kVK_F11),
        "f12": UInt32(kVK_F12),
        "f13": UInt32(kVK_F13),
        "f14": UInt32(kVK_F14),
        "f15": UInt32(kVK_F15),
        "f16": UInt32(kVK_F16),
        "f17": UInt32(kVK_F17),
        "f18": UInt32(kVK_F18),
        "f19": UInt32(kVK_F19),
        "f20": UInt32(kVK_F20),
    ]

    private static let specialAndPunctuationKeyMap: [String: UInt32] = [
        "`": UInt32(kVK_ANSI_Grave),
        "grave": UInt32(kVK_ANSI_Grave),
        "backquote": UInt32(kVK_ANSI_Grave),
        "backtick": UInt32(kVK_ANSI_Grave),
        "-": UInt32(kVK_ANSI_Minus),
        "minus": UInt32(kVK_ANSI_Minus),
        "=": UInt32(kVK_ANSI_Equal),
        "equal": UInt32(kVK_ANSI_Equal),
        "equals": UInt32(kVK_ANSI_Equal),
        "[": UInt32(kVK_ANSI_LeftBracket),
        "leftbracket": UInt32(kVK_ANSI_LeftBracket),
        "]": UInt32(kVK_ANSI_RightBracket),
        "rightbracket": UInt32(kVK_ANSI_RightBracket),
        "\\": UInt32(kVK_ANSI_Backslash),
        "backslash": UInt32(kVK_ANSI_Backslash),
        ";": UInt32(kVK_ANSI_Semicolon),
        "semicolon": UInt32(kVK_ANSI_Semicolon),
        "'": UInt32(kVK_ANSI_Quote),
        "quote": UInt32(kVK_ANSI_Quote),
        "apostrophe": UInt32(kVK_ANSI_Quote),
        ",": UInt32(kVK_ANSI_Comma),
        "comma": UInt32(kVK_ANSI_Comma),
        ".": UInt32(kVK_ANSI_Period),
        "period": UInt32(kVK_ANSI_Period),
        "/": UInt32(kVK_ANSI_Slash),
        "slash": UInt32(kVK_ANSI_Slash),
        "space": UInt32(kVK_Space),
        "tab": UInt32(kVK_Tab),
        "return": UInt32(kVK_Return),
        "enter": UInt32(kVK_Return),
        "backspace": UInt32(kVK_Delete),
        "delete": UInt32(kVK_Delete),
        "forwarddelete": UInt32(kVK_ForwardDelete),
        "escape": UInt32(kVK_Escape),
        "esc": UInt32(kVK_Escape),
        "up": UInt32(kVK_UpArrow),
        "uparrow": UInt32(kVK_UpArrow),
        "down": UInt32(kVK_DownArrow),
        "downarrow": UInt32(kVK_DownArrow),
        "left": UInt32(kVK_LeftArrow),
        "leftarrow": UInt32(kVK_LeftArrow),
        "right": UInt32(kVK_RightArrow),
        "rightarrow": UInt32(kVK_RightArrow),
        "home": UInt32(kVK_Home),
        "end": UInt32(kVK_End),
        "pageup": UInt32(kVK_PageUp),
        "pagedown": UInt32(kVK_PageDown),
    ]
}
