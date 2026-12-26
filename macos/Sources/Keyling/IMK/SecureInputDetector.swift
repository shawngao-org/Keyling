import Cocoa
import Carbon
import Darwin
import InputMethodKit

/// Detects active password / secure input contexts across macOS so Keyling never intercepts
/// or interferes with password entry in native password boxes, browsers, or terminals (`sudo` / `ssh`).
final class SecureInputDetector {
    static let shared = SecureInputDetector()

    private let myUid: uid_t = getuid()
    private var lastPtyCheckTime: CFTimeInterval = 0
    private var lastPtyCheckPid: pid_t = 0
    private var lastPtyResult: Bool = false

    /// Dedicated terminal emulators (where `tmux`/`screen` client sessions may attach to a `ppid=1` tmux server).
    private static let pureTerminalBundleIds: Set<String> = [
        "com.apple.Terminal",
        "com.googlecode.iterm2",
        "dev.warp.Warp-Stable",
        "com.mitchellh.ghostty",
        "net.kovidgoyal.kitty",
        "org.alacritty",
        "io.alacritty",
        "com.github.wez.wezterm",
        "co.zeit.hyper",
        "org.tabby",
        "com.termius-dmg.mac",
    ]

    /// Dedicated terminals and IDEs with integrated terminals where CLI tools (`sudo`, `ssh`, `git`, `gpg`, `passwd`)
    /// disable PTY `ECHO` (keeping `ICANON`) without calling macOS `EnableSecureEventInput()`.
    private static let terminalCapableBundleIds: Set<String> = pureTerminalBundleIds.union([
        "com.microsoft.VSCode",
        "com.microsoft.VSCodeInsiders",
        "com.todesktop.230313mzl4w4u92", // Cursor
        "com.exafunction.windsurf",
        "com.google.antigravity",
        "com.apple.dt.Xcode",
    ])

    private init() {}

    /// True whenever macOS global Secure Event Input is active (`NSSecureTextField`,
    /// Safari/Chrome/Firefox/Electron `<input type="password">`, system auth dialogs, Terminal Secure Keyboard Entry).
    func isSystemSecureEventInputEnabled() -> Bool {
        IsSecureEventInputEnabled()
    }

    /// Invalidates the short negative-result PTY cache (called on Return/Escape/focus changes so
    /// password prompts spawned immediately after pressing Enter are detected on the very first keystroke).
    func invalidateTerminalCache() {
        lastPtyCheckTime = 0
        lastPtyCheckPid = 0
    }

    /// Returns `true` if Keyling must completely pass through keystrokes to macOS system handling.
    func shouldBypassForPasswordInput(client: Any?) -> Bool {
        // Layer 1: macOS global Secure Event Input (universal across AppKit, WebKit, Chromium, Electron, auth dialogs)
        if IsSecureEventInputEnabled() {
            return true
        }

        // Layer 2: Terminal / IDE PTY password prompts (`sudo`, `ssh`, `git` passphrase, `passwd`, `gpg`, etc.),
        // strictly scoped to PTYs owned by the active frontmost application's process tree so an idle `sudo`/`ssh`
        // tab in another terminal or a background subprocess PTY NEVER blocks Chinese input in IDEs!
        let frontApp = NSWorkspace.shared.frontmostApplication
        let bundleId = (client as? IMKTextInput)?.bundleIdentifier() ?? frontApp?.bundleIdentifier
        guard isTerminalCapableApp(bundleId: bundleId) else {
            return false
        }

        var rootPids = Set<pid_t>()
        if let fpid = frontApp?.processIdentifier, fpid > 1 {
            rootPids.insert(fpid)
        }
        if let bid = bundleId, !bid.isEmpty {
            for app in NSRunningApplication.runningApplications(withBundleIdentifier: bid) where app.processIdentifier > 1 {
                rootPids.insert(app.processIdentifier)
            }
        }
        let allowMuxServer = bundleId.map { Self.pureTerminalBundleIds.contains($0) } ?? false
        return isTerminalPasswordPromptActive(rootPids: rootPids, allowMuxServer: allowMuxServer)
    }

    private func isTerminalCapableApp(bundleId: String?) -> Bool {
        guard let bid = bundleId, !bid.isEmpty else { return false }
        if Self.terminalCapableBundleIds.contains(bid) {
            return true
        }
        if bid.hasPrefix("com.jetbrains.") {
            return true
        }
        let lower = bid.lowercased()
        return lower.contains("terminal") || lower.contains("iterm") || lower.contains("antigravity")
    }

    private func isTerminalPasswordPromptActive(rootPids: Set<pid_t>, allowMuxServer: Bool) -> Bool {
        let now = CFAbsoluteTimeGetCurrent()
        let primaryPid = rootPids.first ?? 0
        // Cache only negative results briefly (180ms) per active app so fast typing has zero syscall overhead,
        // while positive results re-verify immediately so normal IME resumes on the first key after Enter.
        if !lastPtyResult && primaryPid == lastPtyCheckPid && (now - lastPtyCheckTime) < 0.18 {
            return false
        }
        let detected = scanUserPtysForPasswordPrompt(rootPids: rootPids, allowMuxServer: allowMuxServer)
        lastPtyCheckTime = now
        lastPtyCheckPid = primaryPid
        lastPtyResult = detected
        return detected
    }

    /// Scans active user-owned Unix98 PTYs (`/dev/ttysNNN`) in-process using non-blocking `tcgetattr` + `tcgetpgrp`,
    /// matching ONLY PTYs that have an active foreground process group (`ICANON == true && ECHO == false`) belonging
    /// to the active client application's process tree.
    private func scanUserPtysForPasswordPrompt(rootPids: Set<pid_t>, allowMuxServer: Bool) -> Bool {
        guard !rootPids.isEmpty, let dir = opendir("/dev") else { return false }
        defer { closedir(dir) }

        while let entry = readdir(dir) {
            let nameLen = Int(entry.pointee.d_namlen)
            // Match Unix98 macOS PTY slave names: `ttys000` .. `ttys999`
            guard nameLen == 7 else { continue }

            let isUnix98Pty: Bool = withUnsafePointer(to: entry.pointee.d_name) { ptr in
                ptr.withMemoryRebound(to: UInt8.self, capacity: 8) { b in
                    b[0] == 116 /* t */
                        && b[1] == 116 /* t */
                        && b[2] == 121 /* y */
                        && b[3] == 115 /* s */
                        && b[4] >= 48 && b[4] <= 57
                        && b[5] >= 48 && b[5] <= 57
                        && b[6] >= 48 && b[6] <= 57
                }
            }
            guard isUnix98Pty else { continue }

            let name: String = withUnsafePointer(to: entry.pointee.d_name) { ptr in
                ptr.withMemoryRebound(to: CChar.self, capacity: 8) { cstr in
                    String(cString: cstr)
                }
            }
            let path = "/dev/" + name

            var st = stat()
            guard stat(path, &st) == 0,
                  st.st_uid == myUid,
                  (st.st_mode & S_IFMT) == S_IFCHR else {
                continue
            }

            let fd = open(path, O_RDONLY | O_NONBLOCK | O_NOCTTY)
            guard fd >= 0 else { continue }
            var tio = termios()
            let ok = tcgetattr(fd, &tio) == 0
            let fgPgrp = ok ? tcgetpgrp(fd) : -1
            close(fd)

            if ok && fgPgrp > 1 {
                let isCanon = (tio.c_lflag & tcflag_t(ICANON)) != 0
                let isEcho = (tio.c_lflag & tcflag_t(ECHO)) != 0
                if isCanon && !isEcho && Self.isForegroundProcessInActiveApp(fgPid: fgPgrp, rootPids: rootPids, allowMuxServer: allowMuxServer) {
                    return true
                }
            }
        }
        return false
    }

    private static func procParentAndName(of pid: pid_t) -> (ppid: pid_t, name: String)? {
        var info = kinfo_proc()
        var size = MemoryLayout<kinfo_proc>.stride
        var mib: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, pid]
        guard sysctl(&mib, 4, &info, &size, nil, 0) == 0, size > 0 else {
            return nil
        }
        let comm: String = withUnsafePointer(to: info.kp_proc.p_comm) { ptr in
            ptr.withMemoryRebound(to: CChar.self, capacity: Int(MAXCOMLEN) + 1) { cstr in
                String(cString: cstr)
            }
        }
        return (info.kp_eproc.e_ppid, comm)
    }

    private static func isForegroundProcessInActiveApp(fgPid: pid_t, rootPids: Set<pid_t>, allowMuxServer: Bool) -> Bool {
        var cur = fgPid
        for _ in 0..<16 {
            if cur <= 1 { return false }
            if rootPids.contains(cur) { return true }
            guard let (ppid, comm) = procParentAndName(of: cur) else {
                return false
            }
            if allowMuxServer && ppid == 1 && (comm == "tmux" || comm == "screen") {
                return true
            }
            if ppid <= 1 || ppid == cur {
                return rootPids.contains(ppid)
            }
            cur = ppid
        }
        return false
    }
}
