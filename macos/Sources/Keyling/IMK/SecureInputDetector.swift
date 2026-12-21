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
    private var lastPtyResult: Bool = false

    /// Dedicated terminals and IDEs with integrated terminals where CLI tools (`sudo`, `ssh`, `git`, `gpg`, `passwd`)
    /// disable PTY `ECHO` (keeping `ICANON`) without calling macOS `EnableSecureEventInput()`.
    private static let terminalCapableBundleIds: Set<String> = [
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
        "com.microsoft.VSCode",
        "com.microsoft.VSCodeInsiders",
        "com.todesktop.230313mzl4w4u92", // Cursor
        "com.exafunction.windsurf",
        "com.google.antigravity",
        "com.apple.dt.Xcode",
    ]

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
    }

    /// Returns `true` if Keyling must completely pass through keystrokes to macOS system handling.
    func shouldBypassForPasswordInput(client: Any?) -> Bool {
        // Layer 1: macOS global Secure Event Input (universal across AppKit, WebKit, Chromium, Electron, auth dialogs)
        if IsSecureEventInputEnabled() {
            return true
        }

        // Layer 2: Terminal / IDE PTY password prompts (`sudo`, `ssh`, `git` passphrase, `passwd`, `gpg`, etc.)
        let bundleId = (client as? IMKTextInput)?.bundleIdentifier()
            ?? NSWorkspace.shared.frontmostApplication?.bundleIdentifier
        guard isTerminalCapableApp(bundleId: bundleId) else {
            return false
        }
        return isTerminalPasswordPromptActive()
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

    private func isTerminalPasswordPromptActive() -> Bool {
        let now = CFAbsoluteTimeGetCurrent()
        // Cache only negative results briefly (180ms) so fast typing has zero syscall overhead,
        // while positive results re-verify immediately so normal IME resumes on the first key after Enter.
        if !lastPtyResult && (now - lastPtyCheckTime) < 0.18 {
            return false
        }
        let detected = scanUserPtysForPasswordPrompt()
        lastPtyCheckTime = now
        lastPtyResult = detected
        return detected
    }

    /// Scans active user-owned Unix98 PTYs (`/dev/ttysNNN`) in-process using non-blocking `tcgetattr`.
    /// Normal interactive shells (`zsh`/`bash`/`fish`) and TUIs (`vim`/`tmux`) clear `ICANON`;
    /// normal cooked commands keep both `ICANON` and `ECHO`. Only CLI password prompts (`sudo`, `ssh`,
    /// `readpassphrase`, `passwd`, `gpg`, `getpass`) hold `ICANON == true && ECHO == false`.
    private func scanUserPtysForPasswordPrompt() -> Bool {
        guard let dir = opendir("/dev") else { return false }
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
            close(fd)

            if ok {
                let isCanon = (tio.c_lflag & tcflag_t(ICANON)) != 0
                let isEcho = (tio.c_lflag & tcflag_t(ECHO)) != 0
                if isCanon && !isEcho {
                    return true
                }
            }
        }
        return false
    }
}
