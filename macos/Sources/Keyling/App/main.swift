import Cocoa
import InputMethodKit
import os.log

/// Cross-process live synchronization between the background IMK daemon (`Keyling.app`)
/// and the standalone Preferences helper app (`KeylingPreferences.app`).
enum LlimeIPC {
    static let stateDidChangeName = Notification.Name("com.keyling.ipc.stateDidChange")
    static let showUpdatePromptName = Notification.Name("com.keyling.ipc.showUpdatePrompt")
    static let showPreferencesName = Notification.Name("com.keyling.ipc.showPreferences")
    static let requestAccessibilityPromptName = Notification.Name("com.keyling.ipc.requestAccessibilityPrompt")
    static let queryAccessibilityStatusName = Notification.Name("com.keyling.ipc.queryAccessibilityStatus")
    static let axStatusDidUpdateName = Notification.Name("com.keyling.ipc.axStatusDidUpdate")
    private static let processToken = "\(ProcessInfo.processInfo.processIdentifier)-\(UUID().uuidString)"
    private static let ipcLog = OSLog(subsystem: "com.keyling.inputmethod", category: "IPC")

    static func notifyExternalStateDidChange() {
        DistributedNotificationCenter.default().postNotificationName(
            stateDidChangeName,
            object: processToken,
            userInfo: nil,
            deliverImmediately: true
        )
    }

    static func notifyShowUpdatePrompt() {
        DistributedNotificationCenter.default().postNotificationName(
            showUpdatePromptName,
            object: processToken,
            userInfo: nil,
            deliverImmediately: true
        )
    }

    static func notifyShowPreferences() {
        DistributedNotificationCenter.default().postNotificationName(
            showPreferencesName,
            object: processToken,
            userInfo: nil,
            deliverImmediately: true
        )
    }

    @discardableResult
    static func observeExternalStateDidChange(_ handler: @escaping () -> Void) -> NSObjectProtocol {
        DistributedNotificationCenter.default().addObserver(
            forName: stateDidChangeName,
            object: nil,
            queue: .main
        ) { note in
            if let sender = note.object as? String, sender == processToken {
                return
            }
            os_log("Received external stateDidChange IPC notification", log: ipcLog, type: .default)
            handler()
        }
    }

    @discardableResult
    static func observeShowUpdatePrompt(_ handler: @escaping () -> Void) -> NSObjectProtocol {
        DistributedNotificationCenter.default().addObserver(
            forName: showUpdatePromptName,
            object: nil,
            queue: .main
        ) { _ in
            handler()
        }
    }

    @discardableResult
    static func observeShowPreferences(_ handler: @escaping () -> Void) -> NSObjectProtocol {
        DistributedNotificationCenter.default().addObserver(
            forName: showPreferencesName,
            object: nil,
            queue: .main
        ) { _ in
            handler()
        }
    }

    static func notifyRequestAccessibilityPrompt() {
        DistributedNotificationCenter.default().postNotificationName(
            requestAccessibilityPromptName,
            object: processToken,
            userInfo: nil,
            deliverImmediately: true
        )
    }

    static func notifyQueryAccessibilityStatus() {
        DistributedNotificationCenter.default().postNotificationName(
            queryAccessibilityStatusName,
            object: processToken,
            userInfo: nil,
            deliverImmediately: true
        )
    }

    static func notifyAxStatusDidUpdate() {
        DistributedNotificationCenter.default().postNotificationName(
            axStatusDidUpdateName,
            object: processToken,
            userInfo: nil,
            deliverImmediately: true
        )
    }

    static func notifyAccessibilityStatusDidUpdate() {
        notifyAxStatusDidUpdate()
    }

    @discardableResult
    static func observeRequestAccessibilityPrompt(_ handler: @escaping () -> Void) -> NSObjectProtocol {
        DistributedNotificationCenter.default().addObserver(
            forName: requestAccessibilityPromptName,
            object: nil,
            queue: .main
        ) { _ in
            handler()
        }
    }

    @discardableResult
    static func observeQueryAccessibilityStatus(_ handler: @escaping () -> Void) -> NSObjectProtocol {
        DistributedNotificationCenter.default().addObserver(
            forName: queryAccessibilityStatusName,
            object: nil,
            queue: .main
        ) { _ in
            handler()
        }
    }

    @discardableResult
    static func observeAxStatusDidUpdate(_ handler: @escaping () -> Void) -> NSObjectProtocol {
        DistributedNotificationCenter.default().addObserver(
            forName: axStatusDidUpdateName,
            object: nil,
            queue: .main
        ) { _ in
            handler()
        }
    }

    @discardableResult
    static func observeAccessibilityStatusDidUpdate(_ handler: @escaping () -> Void) -> NSObjectProtocol {
        observeAxStatusDidUpdate(handler)
    }
}

/// Tracks the active `IMKServer` instance and automatically re-registers Keyling's XPC endpoint
/// (`com.apple.inputmethodkit.setxpcendpoint`) if macOS ever restarts `imklaunchagent` across sleep/wake,
/// ensuring App-Store sandboxed clients (such as WeChat, Notes, Pages) can always connect.
enum ImkServerHost {
    private static var activeServer: IMKServer?
    private static var recordedLaunchAgentPid: pid_t = 0
    private static var connectionName: String = "Keyling_Connection"
    private static var bundleIdentifier: String = "com.keyling.inputmethod.Keyling"

    static func start(connectionName: String, bundleIdentifier: String) {
        self.connectionName = connectionName
        self.bundleIdentifier = bundleIdentifier
        self.recordedLaunchAgentPid = currentImkLaunchAgentPid()
        self.activeServer = IMKServer(name: connectionName, bundleIdentifier: bundleIdentifier)
        ImkDiagLog.log("IMKServer started (imklaunchagent pid=\(recordedLaunchAgentPid))")
    }

    static func refreshEndpointIfLaunchAgentRestarted() {
        let livePid = currentImkLaunchAgentPid()
        guard livePid > 0, livePid != recordedLaunchAgentPid else { return }
        ImkDiagLog.log("Detected imklaunchagent restart (\(recordedLaunchAgentPid) -> \(livePid)); re-registering IMKServer endpoint")
        recordedLaunchAgentPid = livePid
        activeServer = IMKServer(name: connectionName, bundleIdentifier: bundleIdentifier)
    }

    private static func currentImkLaunchAgentPid() -> pid_t {
        for app in NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.inputmethodkit.imklaunchagent") {
            return app.processIdentifier
        }
        for app in NSWorkspace.shared.runningApplications {
            if app.executableURL?.lastPathComponent == "imklaunchagent" {
                return app.processIdentifier
            }
        }
        return 0
    }
}

/// Pure background IMK server delegate.
/// IMPORTANT: Must NEVER call `NSApp.setActivationPolicy` or `NSApp.activate`, otherwise macOS
/// InputMethodKit immediately deactivates this server and switches the active input source to ABC.
@objc(LLIMKAppDelegate)
final class LLIMKAppDelegate: NSObject, NSApplicationDelegate {
    private var ipcObserver: NSObjectProtocol?
    private var axPromptObserver: NSObjectProtocol?
    private var axQueryObserver: NSObjectProtocol?
    private var workspaceObservers: [NSObjectProtocol] = []
    private var lockObservers: [NSObjectProtocol] = []
    private var activityToken: NSObjectProtocol?
    private var pendingRebindAfterUnlock = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        ProcessInfo.processInfo.disableAutomaticTermination("Keyling IMK Server Active")
        ProcessInfo.processInfo.disableSuddenTermination()
        // Prevent macOS App Nap from throttling our IMK daemon while still allowing normal Mac sleep
        activityToken = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiatedAllowingIdleSystemSleep],
            reason: "Keyling IMK Input Server"
        )

        // Warm up Rust engine & storage overlay on launch, then start Win+V clipboard monitor, global hotkey & update checker
        _ = LlimeBridge.shared
        LLIMKInputController.installGlobalTISObserverIfNeeded()
        _ = ModifierTapCoordinator.shared
        ImkDiagLog.log("Keyling IMK daemon launched")
        ClipboardHistoryMonitor.shared.start()
        GlobalClipboardHotkeyManager.shared.start()
        AccessibilityPasteHelper.syncDaemonTrustStatusAndNotify()
        UpdateChecker.shared.startBackgroundAutoCheck()

        // Observe macOS sleep / wake / screen lock / unlock so Keyling cleans up transient state and
        // heals stale IMK sessions (e.g. WeChat 4.x Qt 6 QNSView) automatically after wake!
        let wsNC = NSWorkspace.shared.notificationCenter
        workspaceObservers.append(
            wsNC.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { [weak self] _ in
                self?.pendingRebindAfterUnlock = true
                LLIMKInputController.handleWillSleepOrLock()
            }
        )
        workspaceObservers.append(
            wsNC.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { [weak self] _ in
                ImkServerHost.refreshEndpointIfLaunchAgentRestarted()
                if LLIMKInputController.isScreenCurrentlyLocked() {
                    self?.pendingRebindAfterUnlock = true
                    LLIMKInputController.handleDidWakeOrUnlock(triggerRebind: false)
                } else {
                    self?.pendingRebindAfterUnlock = false
                    LLIMKInputController.handleDidWakeOrUnlock(triggerRebind: true)
                }
            }
        )
        workspaceObservers.append(
            wsNC.addObserver(forName: NSWorkspace.sessionDidBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
                ImkServerHost.refreshEndpointIfLaunchAgentRestarted()
                self?.pendingRebindAfterUnlock = false
                LLIMKInputController.handleDidWakeOrUnlock(triggerRebind: true)
            }
        )
        workspaceObservers.append(
            wsNC.addObserver(forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main) { _ in
                ImkServerHost.refreshEndpointIfLaunchAgentRestarted()
                AccessibilityPasteHelper.syncDaemonTrustStatusAndNotify()
            }
        )

        let distNC = DistributedNotificationCenter.default()
        lockObservers.append(
            distNC.addObserver(forName: Notification.Name("com.apple.screenIsLocked"), object: nil, queue: .main) { [weak self] _ in
                self?.pendingRebindAfterUnlock = true
                LLIMKInputController.handleWillSleepOrLock()
            }
        )
        lockObservers.append(
            distNC.addObserver(forName: Notification.Name("com.apple.screenIsUnlocked"), object: nil, queue: .main) { [weak self] _ in
                let shouldRebind = self?.pendingRebindAfterUnlock ?? true
                self?.pendingRebindAfterUnlock = false
                LLIMKInputController.handleDidWakeOrUnlock(triggerRebind: shouldRebind)
            }
        )

        axPromptObserver = LlimeIPC.observeRequestAccessibilityPrompt {
            AccessibilityPasteHelper.promptAndOpenSettingsInDaemon()
        }
        axQueryObserver = LlimeIPC.observeQueryAccessibilityStatus {
            AccessibilityPasteHelper.syncDaemonTrustStatusAndNotify()
        }

        // Live-reload config, themes, plugins, and user DB whenever the standalone Preferences app saves
        ipcObserver = LlimeIPC.observeExternalStateDidChange {
            LlimeBridge.shared.reloadFromDisk()
            ThemeImageCache.shared.clear()
            ModifierTapCoordinator.shared.refreshForConfigChange()
            GlobalClipboardHotkeyManager.shared.refreshRegistration()
            if let cfg = LlimeBridge.shared.getConfig() {
                if !cfg.clipboard_history_enabled {
                    ClipboardPanelManager.shared.hide()
                }
                if !cfg.enable_english_mode {
                    LLIMKInputController.clearProgrammaticModeState()
                }
                if !cfg.enable_bergamot_offline || !BergamotOfflineTranslator.shared.inspectStatus().hasAnyModel {
                    BergamotOfflineTranslator.shared.unloadEngine()
                }
                if !cfg.enable_english_mode || (cfg.input_mode == "english" && !cfg.enable_english_candidates) {
                    CandidateWindowManager.shared.hide()
                }
            }
        }
    }
}

/// Standalone foreground macOS Settings application delegate (`KeylingPreferences.app`).
/// Runs in its own process with a distinct bundle identifier (`com.keyling.preferences`)
/// so Preferences stays rock-solid in the foreground and NEVER causes macOS to deactivate or switch
/// away from `Keyling`.
final class PreferencesAppDelegate: NSObject, NSApplicationDelegate {
    private var ipcObserver: NSObjectProtocol?
    private var updatePromptObserver: NSObjectProtocol?
    private var showPrefsObserver: NSObjectProtocol?
    private var localeObserver: NSObjectProtocol?

    func applicationDidFinishLaunching(_ notification: Notification) {
        ProcessInfo.processInfo.disableAutomaticTermination("Keyling Preferences Active")
        ProcessInfo.processInfo.disableSuddenTermination()

        NSApp.setActivationPolicy(.regular)

        // Warm up Rust runtime and apply saved UI language (default: follow system)
        let cfg = LlimeBridge.shared.getConfig()
        L10n.shared.apply(setting: cfg?.ui_language)
        setupStandardMenus()

        if CommandLine.arguments.contains("--update-prompt") {
            if let cached = UpdateChecker.shared.cachedAvailableUpdate() {
                UpdatePromptWindowController.shared.showUpdatePrompt(release: cached)
            } else {
                PreferencesWindowController.shared.showStandaloneWindow()
            }
        } else {
            PreferencesWindowController.shared.showStandaloneWindow()
        }

        updatePromptObserver = LlimeIPC.observeShowUpdatePrompt {
            UpdatePromptWindowController.shared.showUpdatePrompt()
        }

        showPrefsObserver = LlimeIPC.observeShowPreferences {
            PreferencesWindowController.shared.showStandaloneWindow()
        }

        // Rebuild window title & menu bar whenever the user switches UI language inside Preferences
        localeObserver = NotificationCenter.default.addObserver(
            forName: .llimeLocaleDidChange,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.setupStandardMenus()
            PreferencesWindowController.shared.refreshWindowTitle()
        }

        // Refresh UI if the user toggles settings/themes from the top macOS input menu bar
        ipcObserver = LlimeIPC.observeExternalStateDidChange { [weak self] in
            LlimeBridge.shared.reloadFromDisk()
            ThemeImageCache.shared.clear()
            if let latest = LlimeBridge.shared.getConfig() {
                L10n.shared.apply(setting: latest.ui_language)
                self?.setupStandardMenus()
                PreferencesWindowController.shared.refreshWindowTitle()
            }
            NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
        }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        PreferencesWindowController.shared.showStandaloneWindow()
        return true
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    func setupStandardMenus() {
        let l10n = L10n.shared
        let mainMenu = NSMenu()

        // App Menu (Quit ⌘Q, Close ⌘W)
        let appMenuItem = NSMenuItem()
        mainMenu.addItem(appMenuItem)
        let appMenu = NSMenu(title: l10n.t(.prefsWindowTitle))
        appMenu.addItem(
            withTitle: l10n.t(.appMenuCloseWindow),
            action: #selector(NSWindow.performClose(_:)),
            keyEquivalent: "w"
        )
        appMenu.addItem(.separator())
        appMenu.addItem(
            withTitle: l10n.t(.appMenuQuit),
            action: #selector(NSApplication.terminate(_:)),
            keyEquivalent: "q"
        )
        appMenuItem.submenu = appMenu

        // Standard Edit Menu so ⌘C / ⌘V / ⌘X / ⌘A / ⌘Z work natively inside TextFields
        let editMenuItem = NSMenuItem()
        mainMenu.addItem(editMenuItem)
        let editMenu = NSMenu(title: l10n.t(.editMenuTitle))
        editMenu.addItem(withTitle: l10n.t(.editUndo), action: Selector(("undo:")), keyEquivalent: "z")
        editMenu.addItem(withTitle: l10n.t(.editRedo), action: Selector(("redo:")), keyEquivalent: "Z")
        editMenu.addItem(.separator())
        editMenu.addItem(withTitle: l10n.t(.editCut), action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        editMenu.addItem(withTitle: l10n.t(.editCopy), action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        editMenu.addItem(withTitle: l10n.t(.editPaste), action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        editMenu.addItem(withTitle: l10n.t(.editSelectAll), action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        editMenuItem.submenu = editMenu

        NSApp.mainMenu = mainMenu
    }
}

let isPreferencesMode: Bool = {
    if CommandLine.arguments.contains("--preferences") || CommandLine.arguments.contains("--update-prompt") {
        return true
    }
    if Bundle.main.bundleIdentifier == "com.keyling.preferences" {
        return true
    }
    if let exeName = CommandLine.arguments.first.map({ ($0 as NSString).lastPathComponent }),
       exeName == "KeylingPreferences" {
        return true
    }
    return false
}()

if isPreferencesMode {
    let app = NSApplication.shared
    let prefsDelegate = PreferencesAppDelegate()
    app.delegate = prefsDelegate
    app.run()
} else {
    let connectionName = Bundle.main.infoDictionary?["InputMethodConnectionName"] as? String
        ?? "Keyling_Connection"
    let bundleIdentifier = Bundle.main.bundleIdentifier
        ?? "com.keyling.inputmethod.Keyling"

    // Enforce single-instance IMK daemon even if both LaunchAgent and imklaunchagent spawn concurrently
    let myPid = ProcessInfo.processInfo.processIdentifier
    let alreadyRunning = NSRunningApplication
        .runningApplications(withBundleIdentifier: bundleIdentifier)
        .contains { app in
            app.processIdentifier != myPid && !app.isTerminated
        }
    if alreadyRunning {
        exit(0)
    }

    ImkServerHost.start(connectionName: connectionName, bundleIdentifier: bundleIdentifier)
    let appDelegate = LLIMKAppDelegate()
    NSApplication.shared.delegate = appDelegate
    NSApplication.shared.run()
}
