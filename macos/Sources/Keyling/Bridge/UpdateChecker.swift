import Cocoa
import Foundation
import os.log

/// Cached metadata describing the latest published GitHub Release for Keyling.
struct ReleaseUpdateInfo: Codable, Equatable {
    let tagName: String
    let version: String
    let title: String
    let notes: String
    let htmlURL: String
    let downloadURL: String?
    let assetName: String?
    let publishedAt: String
    let checkedAtSecs: UInt64
}

/// Cross-process persisted update check cache stored beside `config.json`
/// (`~/Library/Application Support/Keyling/update_cache.json`) so both
/// `Keyling.app` (IMK daemon) and `KeylingPreferences.app` share the exact state.
struct UpdateCacheState: Codable {
    var latestRelease: ReleaseUpdateInfo?
    var lastCheckedAtSecs: UInt64 = 0
    var lastPromptedVersion: String = ""
    var lastPromptedAtSecs: UInt64 = 0
}

enum UpdateCheckResult {
    case updateAvailable(ReleaseUpdateInfo)
    case upToDate(current: String, latest: ReleaseUpdateInfo?)
    case offline
    case failure(String)
}

/// Lightweight, non-blocking GitHub Releases update checker for `shawngao-org/Keyling`.
///
/// Key design invariants:
/// - Never performs disk or network I/O on the main thread.
/// - Strictly honors `config.network_enabled` (zero network requests when offline).
/// - Uses the separate foreground `KeylingPreferences.app` helper (`--update-prompt`) to
///   present update popups so the background IMK daemon never calls `NSApp.activate`.
/// - Persists the latest discovered release in `update_cache.json` so Preferences can
///   always display available updates even after the user selects "Don't Ask Again".
final class UpdateChecker {
    static let shared = UpdateChecker()

    static let repoSlug = "shawngao-org/Keyling"
    static let latestReleaseAPI = URL(string: "https://api.github.com/repos/shawngao-org/Keyling/releases/latest")!
    static let releasesPageURL = URL(string: "https://github.com/shawngao-org/Keyling/releases")!

    /// Minimum interval between automatic background checks (6 hours).
    private static let autoCheckMinIntervalSecs: UInt64 = 6 * 3600
    /// Minimum interval before re-prompting for the exact same version if user chose "Remind Me Later" (24 hours).
    private static let promptCooldownSecs: UInt64 = 24 * 3600
    /// Repeating background timer cadence while the IMK daemon remains alive (12 hours).
    private static let backgroundTimerInterval: TimeInterval = 12 * 3600

    private let log = OSLog(subsystem: "com.keyling.inputmethod", category: "UpdateChecker")
    private let workQueue = DispatchQueue(label: "com.keyling.updatechecker", qos: .utility)
    private let session: URLSession
    private var backgroundTimer: Timer?
    private var isChecking = false

    private init() {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 10
        cfg.timeoutIntervalForResource = 15
        cfg.waitsForConnectivity = false
        self.session = URLSession(configuration: cfg)
    }

    // MARK: - Version Helpers

    static var currentAppVersion: String {
        if let v = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String,
           !v.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return normalizeVersion(v)
        }
        return "0.3.0"
    }

    static var currentArchTag: String {
        #if arch(arm64)
        return "arm64"
        #else
        return "x86_64"
        #endif
    }

    static func normalizeVersion(_ raw: String) -> String {
        var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.hasPrefix("v") || s.hasPrefix("V") {
            s.removeFirst()
        }
        if let plusIdx = s.firstIndex(of: "+") {
            s = String(s[..<plusIdx])
        }
        return s
    }

    /// SemVer comparison: returns `true` iff `remote` is strictly newer than `local`.
    /// Examples: `"v0.4.0" > "0.3.0"`, `"0.3.1" > "0.3.1-beta.1"`, `"0.10.0" > "0.9.9"`.
    static func isVersion(_ remote: String, newerThan local: String) -> Bool {
        let r = parseSemVer(remote)
        let l = parseSemVer(local)
        let maxLen = max(r.core.count, l.core.count)
        for i in 0..<maxLen {
            let rv = i < r.core.count ? r.core[i] : 0
            let lv = i < l.core.count ? l.core[i] : 0
            if rv != lv {
                return rv > lv
            }
        }
        // Equal numeric core: stable release (no prerelease tag) beats prerelease
        if r.prerelease.isEmpty && !l.prerelease.isEmpty {
            return true
        }
        if !r.prerelease.isEmpty && l.prerelease.isEmpty {
            return false
        }
        return r.prerelease.compare(l.prerelease, options: .numeric) == .orderedDescending
    }

    private static func parseSemVer(_ raw: String) -> (core: [Int], prerelease: String) {
        let cleaned = normalizeVersion(raw)
        let parts = cleaned.split(separator: "-", maxSplits: 1, omittingEmptySubsequences: false)
        let coreStr = parts.first.map(String.init) ?? ""
        let pre = parts.count > 1 ? String(parts[1]) : ""
        let nums = coreStr.split(separator: ".").map { seg -> Int in
            let digits = seg.prefix { $0.isNumber }
            return Int(digits) ?? 0
        }
        return (nums.isEmpty ? [0] : nums, pre)
    }

    // MARK: - Cross-Process Cache

    private static var cacheFileURL: URL {
        let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Library/Application Support")
        return appSupport
            .appendingPathComponent("Keyling", isDirectory: true)
            .appendingPathComponent("update_cache.json")
    }

    func loadCache() -> UpdateCacheState {
        let url = Self.cacheFileURL
        guard let data = try? Data(contentsOf: url),
              let state = try? JSONDecoder().decode(UpdateCacheState.self, from: data) else {
            return UpdateCacheState()
        }
        return state
    }

    private func saveCache(_ state: UpdateCacheState) {
        let url = Self.cacheFileURL
        let dir = url.deletingLastPathComponent()
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        if let data = try? JSONEncoder().encode(state) {
            try? data.write(to: url, options: .atomic)
        }
    }

    /// Returns the cached GitHub Release if and only if it is strictly newer than the installed app version.
    func cachedAvailableUpdate() -> ReleaseUpdateInfo? {
        guard let latest = loadCache().latestRelease else { return nil }
        return Self.isVersion(latest.version, newerThan: Self.currentAppVersion) ? latest : nil
    }

    // MARK: - Background Scheduler (IMK Daemon)

    /// Starts automatic periodic update checking in the IMK background daemon.
    /// Delays the first check by 12s so IMK launch stays instantaneous.
    func startBackgroundAutoCheck() {
        DispatchQueue.main.asyncAfter(deadline: .now() + 12.0) { [weak self] in
            self?.runScheduledBackgroundCheck()
        }
        backgroundTimer?.invalidate()
        let timer = Timer.scheduledTimer(withTimeInterval: Self.backgroundTimerInterval, repeats: true) { [weak self] _ in
            self?.runScheduledBackgroundCheck()
        }
        timer.tolerance = 600
        backgroundTimer = timer
    }

    private func runScheduledBackgroundCheck() {
        guard let cfg = LlimeBridge.shared.getConfig() else { return }
        guard cfg.network_enabled, cfg.auto_check_updates else { return }

        workQueue.async { [weak self] in
            guard let self = self else { return }
            let now = UInt64(Date().timeIntervalSince1970)
            let cache = self.loadCache()

            // If we already have a fresh check (< 6h), still evaluate whether we should prompt from cache
            if now >= cache.lastCheckedAtSecs && (now - cache.lastCheckedAtSecs) < Self.autoCheckMinIntervalSecs {
                if let latest = cache.latestRelease,
                   Self.isVersion(latest.version, newerThan: Self.currentAppVersion) {
                    self.maybeTriggerUpdatePopup(for: latest, config: cfg, cache: cache, now: now)
                }
                return
            }

            self.fetchLatestReleaseFromGitHub { result in
                if case .updateAvailable(let info) = result {
                    let latestCfg = LlimeBridge.shared.getConfig() ?? cfg
                    let latestCache = self.loadCache()
                    let ts = UInt64(Date().timeIntervalSince1970)
                    self.maybeTriggerUpdatePopup(for: info, config: latestCfg, cache: latestCache, now: ts)
                }
            }
        }
    }

    private func maybeTriggerUpdatePopup(
        for release: ReleaseUpdateInfo,
        config: AppConfigDTO,
        cache: UpdateCacheState,
        now: UInt64
    ) {
        // Respect "不再提示" (Preferences will still always display the available update!)
        guard !config.update_suppress_popups else { return }

        // Avoid pestering the user repeatedly for the same version within 24 hours
        if cache.lastPromptedVersion == release.version &&
            now >= cache.lastPromptedAtSecs &&
            (now - cache.lastPromptedAtSecs) < Self.promptCooldownSecs {
            return
        }

        var updated = cache
        updated.lastPromptedVersion = release.version
        updated.lastPromptedAtSecs = now
        saveCache(updated)

        DispatchQueue.main.async {
            UpdatePromptWindowController.shared.openPromptFromIMK()
        }
    }

    // MARK: - Explicit / Foreground Check (Preferences or Manual)

    /// Checks GitHub Releases asynchronously and delivers the result on the main thread.
    /// - Parameter forceNetwork: If `false`, returns cached result when checked within `minIntervalSecs`.
    func checkForUpdates(
        forceNetwork: Bool,
        minIntervalSecs: UInt64 = 1800,
        completion: @escaping (UpdateCheckResult) -> Void
    ) {
        guard let cfg = LlimeBridge.shared.getConfig() else {
            DispatchQueue.main.async { completion(.failure("Config unavailable")) }
            return
        }
        guard cfg.network_enabled else {
            // Even when offline, if cache already knows a newer version, Preferences can still display it via cachedAvailableUpdate().
            DispatchQueue.main.async { completion(.offline) }
            return
        }

        workQueue.async { [weak self] in
            guard let self = self else { return }
            let now = UInt64(Date().timeIntervalSince1970)
            let cache = self.loadCache()

            if !forceNetwork &&
                cache.lastCheckedAtSecs > 0 &&
                now >= cache.lastCheckedAtSecs &&
                (now - cache.lastCheckedAtSecs) < minIntervalSecs {
                let res: UpdateCheckResult
                if let latest = cache.latestRelease,
                   Self.isVersion(latest.version, newerThan: Self.currentAppVersion) {
                    res = .updateAvailable(latest)
                } else {
                    res = .upToDate(current: Self.currentAppVersion, latest: cache.latestRelease)
                }
                DispatchQueue.main.async { completion(res) }
                return
            }

            self.fetchLatestReleaseFromGitHub { result in
                DispatchQueue.main.async { completion(result) }
            }
        }
    }

    private func fetchLatestReleaseFromGitHub(completion: @escaping (UpdateCheckResult) -> Void) {
        if isChecking { return }
        isChecking = true

        var req = URLRequest(url: Self.latestReleaseAPI)
        req.httpMethod = "GET"
        req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        req.setValue("Keyling/\(Self.currentAppVersion)", forHTTPHeaderField: "User-Agent")
        req.setValue("2022-11-28", forHTTPHeaderField: "X-GitHub-Api-Version")

        let task = session.dataTask(with: req) { [weak self] data, response, error in
            guard let self = self else { return }
            self.workQueue.async {
                defer { self.isChecking = false }

                if let error = error {
                    os_log("GitHub release check failed: %{public}@", log: self.log, type: .info, error.localizedDescription)
                    completion(.failure(error.localizedDescription))
                    return
                }

                let statusCode = (response as? HTTPURLResponse)?.statusCode ?? 0
                if statusCode == 404 {
                    // Repository has no published release yet -> treat as up to date
                    var cache = self.loadCache()
                    cache.lastCheckedAtSecs = UInt64(Date().timeIntervalSince1970)
                    self.saveCache(cache)
                    completion(.upToDate(current: Self.currentAppVersion, latest: nil))
                    return
                }
                guard statusCode == 200, let data = data else {
                    let msg = "HTTP \(statusCode)"
                    os_log("GitHub release check non-200: %{public}@", log: self.log, type: .info, msg)
                    completion(.failure(msg))
                    return
                }

                guard let parsed = Self.parseGitHubReleaseJSON(data) else {
                    completion(.failure("Invalid GitHub Release payload"))
                    return
                }

                var cache = self.loadCache()
                cache.latestRelease = parsed
                cache.lastCheckedAtSecs = parsed.checkedAtSecs
                self.saveCache(cache)

                if Self.isVersion(parsed.version, newerThan: Self.currentAppVersion) {
                    os_log(
                        "Found newer Keyling release: v%{public}@ (current v%{public}@)",
                        log: self.log,
                        type: .default,
                        parsed.version,
                        Self.currentAppVersion
                    )
                    completion(.updateAvailable(parsed))
                } else {
                    completion(.upToDate(current: Self.currentAppVersion, latest: parsed))
                }
            }
        }
        task.resume()
    }

    // MARK: - GitHub API JSON Parsing

    private struct GitHubReleaseAssetDTO: Decodable {
        let name: String
        let browser_download_url: String
    }

    private struct GitHubReleaseDTO: Decodable {
        let tag_name: String
        let name: String?
        let body: String?
        let html_url: String
        let published_at: String?
        let draft: Bool?
        let prerelease: Bool?
        let assets: [GitHubReleaseAssetDTO]?
    }

    static func parseGitHubReleaseJSON(_ data: Data) -> ReleaseUpdateInfo? {
        guard let dto = try? JSONDecoder().decode(GitHubReleaseDTO.self, from: data) else {
            return nil
        }
        if dto.draft == true || dto.prerelease == true {
            return nil
        }
        let version = normalizeVersion(dto.tag_name)
        guard !version.isEmpty else { return nil }

        let assets = dto.assets ?? []
        let pkgAssets = assets.filter { $0.name.lowercased().hasSuffix(".pkg") }
        let preferredArch = currentArchTag
        let matchedAsset =
            pkgAssets.first(where: { $0.name.lowercased().contains(preferredArch) })
            ?? pkgAssets.first(where: { !$0.name.lowercased().contains("arm64") && !$0.name.lowercased().contains("x86_64") })
            ?? pkgAssets.first

        return ReleaseUpdateInfo(
            tagName: dto.tag_name,
            version: version,
            title: (dto.name?.isEmpty == false ? dto.name! : "Keyling \(dto.tag_name)"),
            notes: (dto.body ?? "").trimmingCharacters(in: .whitespacesAndNewlines),
            htmlURL: dto.html_url,
            downloadURL: matchedAsset?.browser_download_url,
            assetName: matchedAsset?.name,
            publishedAt: formatPublishedDate(dto.published_at ?? ""),
            checkedAtSecs: UInt64(Date().timeIntervalSince1970)
        )
    }

    private static func formatPublishedDate(_ iso: String) -> String {
        guard iso.count >= 10 else { return iso }
        return String(iso.prefix(10))
    }

    // MARK: - Open Download / Release Page

    static func openDownload(for release: ReleaseUpdateInfo) {
        if let dl = release.downloadURL, let url = URL(string: dl) {
            NSWorkspace.shared.open(url)
        } else if let url = URL(string: release.htmlURL) {
            NSWorkspace.shared.open(url)
        }
    }

    static func openReleasePage(for release: ReleaseUpdateInfo?) {
        if let html = release?.htmlURL, let url = URL(string: html) {
            NSWorkspace.shared.open(url)
        } else {
            NSWorkspace.shared.open(releasesPageURL)
        }
    }
}
