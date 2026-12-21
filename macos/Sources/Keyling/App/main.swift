import Cocoa
import InputMethodKit
import os.log

/// Cross-process live synchronization between the background IMK daemon (`Keyling.app`)
/// and the standalone Preferences helper app (`KeylingPreferences.app`).
enum LlimeIPC {
    static let stateDidChangeName = Notification.Name("com.keyling.ipc.stateDidChange")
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
}

/// Pure background IMK server delegate.
/// IMPORTANT: Must NEVER call `NSApp.setActivationPolicy` or `NSApp.activate`, otherwise macOS
/// InputMethodKit immediately deactivates this server and switches the active input source to ABC.
@objc(LLIMKAppDelegate)
final class LLIMKAppDelegate: NSObject, NSApplicationDelegate {
    private var ipcObserver: NSObjectProtocol?

    func applicationDidFinishLaunching(_ notification: Notification) {
        ProcessInfo.processInfo.disableAutomaticTermination("Keyling IMK Server Active")
        ProcessInfo.processInfo.disableSuddenTermination()

        // Warm up Rust engine & storage overlay on launch, then start Win+V clipboard monitor
        _ = LlimeBridge.shared
        ClipboardHistoryMonitor.shared.start()

        // Live-reload config, themes, plugins, and user DB whenever the standalone Preferences app saves
        ipcObserver = LlimeIPC.observeExternalStateDidChange {
            LlimeBridge.shared.reloadFromDisk()
            ThemeImageCache.shared.clear()
            if let cfg = LlimeBridge.shared.getConfig(),
               cfg.input_mode == "english",
               !cfg.enable_english_candidates {
                CandidateWindowManager.shared.hide()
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
    private var localeObserver: NSObjectProtocol?

    func applicationDidFinishLaunching(_ notification: Notification) {
        ProcessInfo.processInfo.disableAutomaticTermination("Keyling Preferences Active")
        ProcessInfo.processInfo.disableSuddenTermination()

        NSApp.setActivationPolicy(.regular)

        // Warm up Rust runtime and apply saved UI language (default: follow system)
        let cfg = LlimeBridge.shared.getConfig()
        L10n.shared.apply(setting: cfg?.ui_language)
        setupStandardMenus()

        PreferencesWindowController.shared.showStandaloneWindow()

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
    if CommandLine.arguments.contains("--preferences") {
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

    let server = IMKServer(name: connectionName, bundleIdentifier: bundleIdentifier)
    let appDelegate = LLIMKAppDelegate()
    NSApplication.shared.delegate = appDelegate
    NSApplication.shared.run()
    _ = server
}
