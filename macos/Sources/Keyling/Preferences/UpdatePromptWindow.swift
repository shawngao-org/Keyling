import Cocoa
import SwiftUI

/// Presents the standalone macOS update prompt window from inside `KeylingPreferences.app`
/// (`com.keyling.preferences`), ensuring the background IMK daemon never activates itself.
final class UpdatePromptWindowController {
    static let shared = UpdatePromptWindowController()
    private var window: NSWindow?

    /// Called by the background IMK daemon when a newer GitHub Release is detected and popups are enabled.
    func openPromptFromIMK() {
        let running = NSRunningApplication.runningApplications(withBundleIdentifier: "com.keyling.preferences")
        if !running.isEmpty {
            LlimeIPC.notifyShowUpdatePrompt()
            return
        }

        let helperURL = Bundle.main.bundleURL
            .appendingPathComponent("Contents/Helpers/KeylingPreferences.app")
        if FileManager.default.fileExists(atPath: helperURL.path) {
            let config = NSWorkspace.OpenConfiguration()
            config.activates = true
            config.createsNewApplicationInstance = false
            config.arguments = ["--update-prompt"]
            NSWorkspace.shared.openApplication(at: helperURL, configuration: config) { _, _ in }
            return
        }

        if let exeURL = Bundle.main.executableURL {
            let proc = Process()
            proc.executableURL = exeURL
            proc.arguments = ["--preferences", "--update-prompt"]
            try? proc.run()
        }
    }

    /// Invoked inside the foreground `KeylingPreferences.app` process.
    func showUpdatePrompt(release: ReleaseUpdateInfo? = nil) {
        guard let target = release ?? UpdateChecker.shared.cachedAvailableUpdate() else {
            return
        }

        let rootView = UpdatePromptView(
            release: target,
            currentVersion: UpdateChecker.currentAppVersion,
            onDownload: { [weak self] in
                UpdateChecker.openDownload(for: target)
                self?.closeWindow()
            },
            onOpenReleasePage: {
                UpdateChecker.openReleasePage(for: target)
            },
            onRemindLater: { [weak self] in
                self?.closeWindow()
            },
            onDontShowAgain: { [weak self] in
                if var cfg = LlimeBridge.shared.getConfig() {
                    cfg.update_suppress_popups = true
                    LlimeBridge.shared.updateConfig(cfg)
                    LlimeIPC.notifyExternalStateDidChange()
                    NotificationCenter.default.post(name: .llimeConfigDidChange, object: nil)
                }
                self?.closeWindow()
            }
        )

        if let existing = window {
            existing.title = L10n.shared.t(.updatePromptWindowTitle)
            existing.contentViewController = NSHostingController(rootView: rootView)
            NSApp.activate(ignoringOtherApps: true)
            existing.makeKeyAndOrderFront(nil)
            return
        }

        let hosting = NSHostingController(rootView: rootView)
        let created = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 540, height: 430),
            styleMask: [.titled, .closable, .resizable],
            backing: .buffered,
            defer: false
        )
        created.title = L10n.shared.t(.updatePromptWindowTitle)
        created.contentMinSize = NSSize(width: 480, height: 360)
        created.contentViewController = hosting
        created.setContentSize(NSSize(width: 540, height: 430))
        created.center()
        created.isReleasedWhenClosed = false
        created.level = .floating
        created.hidesOnDeactivate = false
        self.window = created

        NSApp.activate(ignoringOtherApps: true)
        created.makeKeyAndOrderFront(nil)
    }

    func closeWindow() {
        window?.close()
    }
}

/// Clean native SwiftUI renderer for GitHub Release Markdown notes
/// (headings, bullet lists, inline bold/code/links, and GFM pipe tables).
struct ReleaseNotesMarkdownView: View {
    let markdown: String
    var skipLeadingTitle: String? = nil

    private enum Block: Identifiable {
        case heading(id: Int, level: Int, text: String)
        case bullet(id: Int, text: String)
        case table(id: Int, headers: [String], rows: [[String]])
        case divider(id: Int)
        case paragraph(id: Int, text: String)

        var id: Int {
            switch self {
            case .heading(let id, _, _),
                 .bullet(let id, _),
                 .table(let id, _, _),
                 .divider(let id),
                 .paragraph(let id, _):
                return id
            }
        }
    }

    var body: some View {
        let blocks = Self.parseBlocks(markdown, skipLeadingTitle: skipLeadingTitle)
        VStack(alignment: .leading, spacing: 8) {
            ForEach(blocks) { block in
                switch block {
                case .heading(_, let level, let text):
                    Text(Self.inlineMarkdown(text))
                        .font(.system(size: level <= 2 ? 14 : 13, weight: .semibold))
                        .foregroundColor(.primary)
                        .padding(.top, 4)

                case .bullet(_, let text):
                    HStack(alignment: .top, spacing: 7) {
                        Text("•")
                            .font(.system(size: 12.5, weight: .bold))
                            .foregroundColor(.accentColor)
                            .padding(.top, 0.5)
                        Text(Self.inlineMarkdown(text))
                            .font(.system(size: 12.5))
                            .foregroundColor(.primary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(.leading, 4)

                case .table(_, let headers, let rows):
                    VStack(spacing: 0) {
                        HStack(spacing: 8) {
                            ForEach(Array(headers.enumerated()), id: \.offset) { _, cell in
                                Text(Self.inlineMarkdown(cell))
                                    .font(.system(size: 11.5, weight: .semibold))
                                    .foregroundColor(.secondary)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                            }
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .background(Color.primary.opacity(0.05))

                        ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                            Divider()
                            HStack(spacing: 8) {
                                ForEach(0..<max(headers.count, row.count), id: \.self) { col in
                                    let cell = col < row.count ? row[col] : ""
                                    Text(Self.inlineMarkdown(cell))
                                        .font(.system(size: 12))
                                        .foregroundColor(.primary)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                        .fixedSize(horizontal: false, vertical: true)
                                }
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                        }
                    }
                    .overlay(
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .stroke(Color.primary.opacity(0.10), lineWidth: 1)
                    )
                    .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                    .padding(.vertical, 2)

                case .divider:
                    Divider()
                        .padding(.vertical, 2)

                case .paragraph(_, let text):
                    Text(Self.inlineMarkdown(text))
                        .font(.system(size: 12.5))
                        .foregroundColor(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .textSelection(.enabled)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private static func parseBlocks(_ raw: String, skipLeadingTitle: String?) -> [Block] {
        let normalized = raw
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
        let lines = normalized.components(separatedBy: "\n")
        var blocks: [Block] = []
        var i = 0
        var nextId = 0

        while i < lines.count {
            let trimmed = lines[i].trimmingCharacters(in: .whitespaces)
            if trimmed.isEmpty {
                i += 1
                continue
            }

            // Horizontal rule
            if trimmed == "---" || trimmed == "***" || trimmed == "___" {
                blocks.append(.divider(id: nextId))
                nextId += 1
                i += 1
                continue
            }

            // Heading (# .. ####)
            if trimmed.hasPrefix("#") {
                let hashes = trimmed.prefix { $0 == "#" }
                let level = hashes.count
                let rest = trimmed.dropFirst(level).trimmingCharacters(in: .whitespaces)
                if !rest.isEmpty {
                    let isRedundantTopTitle = blocks.isEmpty
                        && level <= 2
                        && skipLeadingTitle.map { rest.lowercased().contains($0.lowercased()) } == true
                    if !isRedundantTopTitle {
                        blocks.append(.heading(id: nextId, level: level, text: rest))
                        nextId += 1
                    }
                    i += 1
                    continue
                }
            }

            // GFM Pipe Table
            if isPipeRow(trimmed), i + 1 < lines.count, isTableSeparatorRow(lines[i + 1].trimmingCharacters(in: .whitespaces)) {
                let headers = splitPipeRow(trimmed)
                i += 2
                var rows: [[String]] = []
                while i < lines.count {
                    let rowLine = lines[i].trimmingCharacters(in: .whitespaces)
                    if isPipeRow(rowLine) {
                        rows.append(splitPipeRow(rowLine))
                        i += 1
                    } else {
                        break
                    }
                }
                blocks.append(.table(id: nextId, headers: headers, rows: rows))
                nextId += 1
                continue
            }

            // Bullet list item
            if trimmed.hasPrefix("- ") || trimmed.hasPrefix("* ") || trimmed.hasPrefix("• ") {
                let itemText = String(trimmed.dropFirst(2)).trimmingCharacters(in: .whitespaces)
                blocks.append(.bullet(id: nextId, text: itemText))
                nextId += 1
                i += 1
                continue
            }

            // Plain paragraph
            blocks.append(.paragraph(id: nextId, text: trimmed))
            nextId += 1
            i += 1
        }

        return blocks
    }

    private static func isPipeRow(_ line: String) -> Bool {
        line.contains("|") && (line.hasPrefix("|") || line.split(separator: "|").count >= 2)
    }

    private static func isTableSeparatorRow(_ line: String) -> Bool {
        guard isPipeRow(line) else { return false }
        let cells = splitPipeRow(line)
        guard !cells.isEmpty else { return false }
        return cells.allSatisfy { cell in
            let stripped = cell.replacingOccurrences(of: ":", with: "").replacingOccurrences(of: "-", with: "").trimmingCharacters(in: .whitespaces)
            return stripped.isEmpty && cell.contains("-")
        }
    }

    private static func splitPipeRow(_ line: String) -> [String] {
        var s = line
        if s.hasPrefix("|") { s.removeFirst() }
        if s.hasSuffix("|") { s.removeLast() }
        return s.split(separator: "|", omittingEmptySubsequences: false)
            .map { $0.trimmingCharacters(in: .whitespaces) }
    }

    private static func inlineMarkdown(_ raw: String) -> AttributedString {
        // Auto-linkify bare https:// URLs so links like Full Changelog are clickable
        let linkified = linkifyBareURLs(raw)
        if let attr = try? AttributedString(
            markdown: linkified,
            options: AttributedString.MarkdownParsingOptions(
                interpretedSyntax: .inlineOnlyPreservingWhitespace
            )
        ) {
            return attr
        }
        return AttributedString(raw)
    }

    private static func linkifyBareURLs(_ text: String) -> String {
        guard text.contains("https://") || text.contains("http://") else { return text }
        guard let regex = try? NSRegularExpression(pattern: "(?<![\\(\\[<])https?://[^\\s\\)>]+") else {
            return text
        }
        let ns = text as NSString
        let matches = regex.matches(in: text, range: NSRange(location: 0, length: ns.length))
        guard !matches.isEmpty else { return text }

        var result = text
        for match in matches.reversed() {
            guard let range = Range(match.range, in: result) else { continue }
            let urlStr = String(result[range])
            let label: String
            if let compareIdx = urlStr.range(of: "/compare/") {
                label = String(urlStr[compareIdx.upperBound...])
            } else {
                label = urlStr
            }
            result.replaceSubrange(range, with: "[\(label)](\(urlStr))")
        }
        return result
    }
}

private struct UpdatePromptView: View {
    @ObservedObject private var l10n = L10n.shared
    let release: ReleaseUpdateInfo
    let currentVersion: String
    let onDownload: () -> Void
    let onOpenReleasePage: () -> Void
    let onRemindLater: () -> Void
    let onDontShowAgain: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 14) {
                Image(nsImage: NSApp.applicationIconImage)
                    .resizable()
                    .frame(width: 52, height: 52)
                    .cornerRadius(12)

                VStack(alignment: .leading, spacing: 4) {
                    Text(l10n.t(.updatePromptHeading))
                        .font(.headline)

                    HStack(spacing: 8) {
                        Text("v\(currentVersion) → v\(release.version)")
                            .font(.subheadline.monospacedDigit().weight(.semibold))
                            .foregroundColor(.accentColor)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 2)
                            .background(Color.accentColor.opacity(0.12))
                            .cornerRadius(5)

                        if !release.publishedAt.isEmpty {
                            Text(release.publishedAt)
                                .font(.caption)
                                .foregroundColor(.secondary)
                        }
                    }
                }
                Spacer()
            }

            // Scrollable Rendered Markdown Release Notes
            ScrollView {
                Group {
                    if release.notes.isEmpty {
                        Text(l10n.t(.updateNoNotes))
                            .font(.system(size: 12.5))
                            .foregroundColor(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    } else {
                        ReleaseNotesMarkdownView(
                            markdown: release.notes,
                            skipLeadingTitle: release.version
                        )
                    }
                }
                .padding(14)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color(NSColor.textBackgroundColor))
            .overlay(
                RoundedRectangle(cornerRadius: 8)
                    .stroke(Color.primary.opacity(0.1), lineWidth: 1)
            )
            .cornerRadius(8)

            Text(l10n.t(.hintUpdateAlwaysInSettings))
                .font(.caption)
                .foregroundColor(.secondary)

            HStack(spacing: 8) {
                Button(l10n.t(.btnDontShowAgain)) {
                    onDontShowAgain()
                }
                .buttonStyle(.bordered)

                Button(l10n.t(.btnViewReleaseNotes)) {
                    onOpenReleasePage()
                }
                .buttonStyle(.link)
                .font(.caption)

                Spacer()

                Button(l10n.t(.btnRemindLater)) {
                    onRemindLater()
                }
                .buttonStyle(.bordered)
                .keyboardShortcut(.cancelAction)

                Button(l10n.t(.btnDownloadUpdate)) {
                    onDownload()
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(18)
        .frame(minWidth: 480, minHeight: 360)
    }
}
