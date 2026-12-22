import Cocoa
import Carbon
import CoreGraphics
import InputMethodKit

/// Privacy-safe asynchronous lifecycle logger (`~/Library/Logs/Keyling/imk.log`).
/// Performs zero disk I/O on the main thread and never logs user keystrokes or typed text.
enum ImkDiagLog {
    private static let queue = DispatchQueue(label: "com.keyling.imk.diaglog", qos: .utility)
    private static let logURL: URL = {
        let dir = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Logs/Keyling", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir.appendingPathComponent("imk.log")
    }()

    static func log(_ message: String) {
        let ts = ISO8601DateFormatter().string(from: Date())
        let line = "[\(ts)] \(message)\n"
        queue.async {
            guard let data = line.data(using: .utf8) else { return }
            if let attrs = try? FileManager.default.attributesOfItem(atPath: logURL.path),
               let size = attrs[.size] as? UInt64, size > 200_000 {
                try? data.write(to: logURL, options: .atomic)
                return
            }
            if FileManager.default.fileExists(atPath: logURL.path),
               let fh = try? FileHandle(forWritingTo: logURL) {
                defer { try? fh.close() }
                _ = try? fh.seekToEnd()
                try? fh.write(contentsOf: data)
            } else {
                try? data.write(to: logURL, options: .atomic)
            }
        }
    }
}

/// Unified modifier-tap detector (Shift / CapsLock) shared across IMK controllers.
///
/// Why this exists:
/// 1. Qt 6 applications on macOS (notably WeChat 4.x `xwechat_mac`) override `QNSView.flagsChanged:`
///    without forwarding `.flagsChanged` events to `NSTextInputContext.handleEvent:`, so
///    `IMKInputController.handle(_:client:)` never receives standalone Shift taps in WeChat.
/// 2. Qt 6 / multi-widget apps also invoke `deactivateServer` aggressively or lazily delay
///    `activateServer` until a non-modifier key is pressed. Therefore, this coordinator stays
///    armed whenever macOS's selected input source is `com.keyling.inputmethod.Keyling*`
///    (observed via `kTISNotifySelectedKeyboardInputSourceChanged` + `NSWorkspace`), and shuts
///    down completely (0% CPU) whenever the user switches to any other input method.
final class ModifierTapCoordinator {
    static let shared = ModifierTapCoordinator()

    private static let trackedMask: NSEvent.ModifierFlags = [.shift, .command, .control, .option, .capsLock]

    private weak var activeController: LLIMKInputController?
    private weak var lastKnownController: LLIMKInputController?
    private var clientForwardsFlagsChanged = false
    private var globalMonitor: Any?
    private var pollTimer: Timer?
    private var tisObserver: NSObjectProtocol?
    private var appActivateObserver: NSObjectProtocol?

    private var shiftDownAlone = false
    private var shiftDownTimestamp: TimeInterval = 0
    private var lastFlags: NSEvent.ModifierFlags = []
    private var lastTriggerTimestamp: TimeInterval = 0
    private var lastKeyDownTimestamp: TimeInterval = 0
    private var lastProcessedEventTimestamp: TimeInterval = -1

    private init() {
        setupLifecycleObservers()
    }

    private static var monotonicNow: TimeInterval {
        ProcessInfo.processInfo.systemUptime
    }

    static func liveHardwareModifiers() -> NSEvent.ModifierFlags {
        let cg = CGEventSource.flagsState(.combinedSessionState)
        var out: NSEvent.ModifierFlags = []
        if cg.contains(.maskShift) { out.insert(.shift) }
        if cg.contains(.maskCommand) { out.insert(.command) }
        if cg.contains(.maskControl) { out.insert(.control) }
        if cg.contains(.maskAlternate) { out.insert(.option) }
        if cg.contains(.maskAlphaShift) { out.insert(.capsLock) }
        return out
    }

    static func isKeylingCurrentlySelectedInTIS() -> Bool {
        guard let id = LLIMKInputController.currentSystemInputSourceId() else { return false }
        return id.hasPrefix("com.keyling.inputmethod.Keyling")
    }

    private static func isFrontmostNonForwardingApp() -> Bool {
        guard let bid = NSWorkspace.shared.frontmostApplication?.bundleIdentifier else {
            return true
        }
        // WeChat 4.x (Qt 6) and its mini-program/renderer helpers do not reliably forward `.flagsChanged` to IMK
        if bid == "com.tencent.xinWeChat" || bid.hasPrefix("com.tencent.flue") {
            return true
        }
        return false
    }

    private func setupLifecycleObservers() {
        tisObserver = DistributedNotificationCenter.default().addObserver(
            forName: Notification.Name(kTISNotifySelectedKeyboardInputSourceChanged as String),
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.refreshMonitoringState(reason: "TISChanged")
        }

        appActivateObserver = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didActivateApplicationNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            guard let self = self else { return }
            // Reset per-client assumption when switching frontmost apps (e.g. Safari -> WeChat)
            self.clientForwardsFlagsChanged = false
            self.clearPendingTap()
            self.lastFlags = Self.liveHardwareModifiers()
            self.refreshMonitoringState(reason: "AppActivated")
        }
    }

    func registerController(_ controller: LLIMKInputController) {
        lastKnownController = controller
    }

    func activate(controller: LLIMKInputController) {
        activeController = controller
        lastKnownController = controller
        if Self.isFrontmostNonForwardingApp() {
            clientForwardsFlagsChanged = false
        }
        shiftDownAlone = false
        shiftDownTimestamp = 0
        lastProcessedEventTimestamp = -1
        lastFlags = Self.liveHardwareModifiers()
        refreshMonitoringState(reason: "activateServer")
    }

    func deactivate(controller: LLIMKInputController) {
        if activeController === controller {
            activeController = nil
        }
        shiftDownAlone = false
        shiftDownTimestamp = 0
        // Do NOT kill monitoring if Keyling is STILL the selected macOS input source!
        // Qt 6 / WeChat often fires `deactivateServer` transiently while focus stays inside WeChat.
        refreshMonitoringState(reason: "deactivateServer")
    }

    static func isEnglishModeEnabled() -> Bool {
        LlimeBridge.shared.getConfig()?.enable_english_mode ?? true
    }

    func refreshForConfigChange() {
        refreshMonitoringState(reason: "configChanged")
    }

    private func refreshMonitoringState(reason: String) {
        // When English input mode is disabled, stop listening for mode-switch modifier keys completely (0% CPU).
        guard Self.isEnglishModeEnabled(), Self.isKeylingCurrentlySelectedInTIS() else {
            stopFallbackPollTimer()
            removeGlobalMonitor()
            shiftDownAlone = false
            shiftDownTimestamp = 0
            lastFlags = []
            return
        }

        installGlobalMonitorIfNeeded()
        if !clientForwardsFlagsChanged || Self.isFrontmostNonForwardingApp() {
            if pollTimer == nil {
                lastFlags = Self.liveHardwareModifiers()
                startFallbackPollTimer()
            }
        } else {
            stopFallbackPollTimer()
        }
    }

    func noteKeyDown() {
        shiftDownAlone = false
        lastKeyDownTimestamp = Self.monotonicNow
    }

    func clearPendingTap() {
        shiftDownAlone = false
        shiftDownTimestamp = 0
    }

    func resetAfterSleepOrWake() {
        shiftDownAlone = false
        shiftDownTimestamp = 0
        lastTriggerTimestamp = 0
        lastKeyDownTimestamp = 0
        lastProcessedEventTimestamp = -1
        clientForwardsFlagsChanged = false
        lastFlags = Self.liveHardwareModifiers()
        refreshMonitoringState(reason: "wakeOrUnlock")
    }

    func handleIMKFlagsChanged(_ event: NSEvent, controller: LLIMKInputController, client sender: Any?) {
        guard Self.isEnglishModeEnabled() else { return }
        activeController = controller
        lastKnownController = controller
        if !Self.isFrontmostNonForwardingApp() && !clientForwardsFlagsChanged {
            clientForwardsFlagsChanged = true
            stopFallbackPollTimer()
        }
        let flags = event.modifierFlags.intersection(Self.trackedMask)
        processFlagsTransition(
            flags: flags,
            keyCode: Int(event.keyCode),
            eventTimestamp: event.timestamp,
            controller: controller,
            client: sender
        )
    }

    private func installGlobalMonitorIfNeeded() {
        guard globalMonitor == nil else { return }
        globalMonitor = NSEvent.addGlobalMonitorForEvents(matching: .flagsChanged) { [weak self] event in
            DispatchQueue.main.async {
                guard let self = self,
                      Self.isEnglishModeEnabled(),
                      Self.isKeylingCurrentlySelectedInTIS() else { return }
                let flags = event.modifierFlags.intersection(Self.trackedMask)
                self.processFlagsTransition(
                    flags: flags,
                    keyCode: Int(event.keyCode),
                    eventTimestamp: event.timestamp,
                    controller: self.activeController ?? self.lastKnownController,
                    client: nil
                )
            }
        }
    }

    private func removeGlobalMonitor() {
        if let mon = globalMonitor {
            NSEvent.removeMonitor(mon)
            globalMonitor = nil
        }
    }

    private func startFallbackPollTimer() {
        stopFallbackPollTimer()
        let timer = Timer(timeInterval: 0.025, repeats: true) { [weak self] _ in
            self?.pollHardwareFlags()
        }
        timer.tolerance = 0.005
        RunLoop.main.add(timer, forMode: .common)
        pollTimer = timer
    }

    private func stopFallbackPollTimer() {
        pollTimer?.invalidate()
        pollTimer = nil
    }

    private func pollHardwareFlags() {
        guard Self.isEnglishModeEnabled(), Self.isKeylingCurrentlySelectedInTIS() else {
            stopFallbackPollTimer()
            removeGlobalMonitor()
            return
        }
        if clientForwardsFlagsChanged && !Self.isFrontmostNonForwardingApp() {
            stopFallbackPollTimer()
            return
        }
        let live = Self.liveHardwareModifiers()
        guard live != lastFlags else { return }
        processFlagsTransition(
            flags: live,
            keyCode: nil,
            eventTimestamp: nil,
            controller: activeController ?? lastKnownController,
            client: nil
        )
    }

    /// Resolves the IMK client ONLY if it belongs to the currently frontmost application;
    /// prevents anchoring a standalone Shift toast at a stale background app's caret rect!
    private static func matchingFrontmostClient(sender: Any?, controller: LLIMKInputController?) -> Any? {
        let candidate = sender ?? controller?.currentEffectiveClient
        guard let ti = candidate as? IMKTextInput else { return nil }
        guard let clientBid = ti.bundleIdentifier(), !clientBid.isEmpty else {
            return candidate
        }
        guard let frontBid = NSWorkspace.shared.frontmostApplication?.bundleIdentifier else {
            return candidate
        }
        if clientBid == frontBid
            || (frontBid == "com.tencent.xinWeChat" && clientBid.hasPrefix("com.tencent.")) {
            return candidate
        }
        return nil
    }

    private func processFlagsTransition(
        flags: NSEvent.ModifierFlags,
        keyCode: Int?,
        eventTimestamp: TimeInterval?,
        controller: LLIMKInputController?,
        client sender: Any?
    ) {
        if let ts = eventTimestamp,
           lastProcessedEventTimestamp >= 0,
           abs(ts - lastProcessedEventTimestamp) < 0.002,
           flags == lastFlags {
            return
        }
        if let ts = eventTimestamp {
            lastProcessedEventTimestamp = ts
        }

        let prev = lastFlags
        lastFlags = flags

        let isShiftKey = (keyCode == kVK_Shift || keyCode == kVK_RightShift)
        let isCapsLockKey = (keyCode == kVK_CapsLock)
        let shiftNow = flags.contains(.shift)
        let shiftBefore = prev.contains(.shift)
        let otherMods = flags.intersection([.command, .control, .option])
        let now = Self.monotonicNow

        if !otherMods.isEmpty {
            shiftDownAlone = false
            return
        }

        // Shift press
        if shiftNow && (isShiftKey || !shiftBefore) {
            if (now - lastKeyDownTimestamp) > 0.04 {
                shiftDownAlone = true
                shiftDownTimestamp = now
            }
            return
        }

        // Shift release
        if !shiftNow && shiftDownAlone && (isShiftKey || shiftBefore) {
            shiftDownAlone = false
            let heldDuration = now - shiftDownTimestamp
            guard heldDuration < 1.5 else { return }
            guard (now - lastTriggerTimestamp) > 0.12 else { return }

            let sinceKeyDown = CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: .keyDown)
            let sinceMouseDown = CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: .leftMouseDown)
            let minCleanWindow = max(0.0, heldDuration - 0.005)
            guard sinceKeyDown >= minCleanWindow && sinceMouseDown >= minCleanWindow else {
                return
            }

            let matchedClient = Self.matchingFrontmostClient(sender: sender, controller: controller)
            guard !SecureInputDetector.shared.shouldBypassForPasswordInput(client: matchedClient) else {
                return
            }

            lastTriggerTimestamp = now
            if let controller = controller, matchedClient != nil {
                controller.triggerModifierSwitch(key: "Shift", client: matchedClient)
            } else {
                LLIMKInputController.triggerStandaloneModifierSwitchFallback(key: "Shift")
            }
            return
        }

        // CapsLock toggle (when user configured CapsLock as Keyling's switch shortcut)
        if isCapsLockKey || (flags.contains(.capsLock) != prev.contains(.capsLock)) {
            guard (now - lastTriggerTimestamp) > 0.12 else { return }
            let matchedClient = Self.matchingFrontmostClient(sender: sender, controller: controller)
            guard !SecureInputDetector.shared.shouldBypassForPasswordInput(client: matchedClient) else {
                return
            }
            if let controller = controller, matchedClient != nil {
                if controller.triggerModifierSwitch(key: "CapsLock", client: matchedClient) {
                    lastTriggerTimestamp = now
                }
            } else if LLIMKInputController.triggerStandaloneModifierSwitchFallback(key: "CapsLock") {
                lastTriggerTimestamp = now
            }
        }
    }
}
