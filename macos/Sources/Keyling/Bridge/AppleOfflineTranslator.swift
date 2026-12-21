import Foundation
#if canImport(Translation)
import Translation
#endif

/// Native macOS On-Device Offline Neural Translator powered by Apple's `Translation.framework`.
/// Supports any installed `(sourceLang -> targetLang)` pair 100% locally on Apple Neural Engine.
final class AppleOfflineTranslator: @unchecked Sendable {
    static let shared = AppleOfflineTranslator()

    enum AvailabilityStatus: String {
        case installed = "installed"
        case supported = "supported"
        case unsupported = "unsupported"
    }

    private(set) var status: AvailabilityStatus = .unsupported
    private var pairStatusCache: [String: AvailabilityStatus] = [:]
    private var cache: [String: String] = [:]
    private var currentTask: Task<Void, Never>?

    private init() {
        refreshAvailability(sourceLang: "zh-CN", targetLang: "en")
    }

    static func appleLocaleIdentifier(for code: String) -> String {
        switch code.lowercased() {
        case "zh-cn", "zh", "zh-hans": return "zh-Hans"
        case "zh-tw", "zh-hk", "zh-hant": return "zh-Hant"
        case "en", "en-us", "en-gb": return "en"
        case "ja", "jp": return "ja"
        case "ko", "kr": return "ko"
        case "fr": return "fr"
        case "de": return "de"
        case "es": return "es"
        case "ru": return "ru"
        default: return code
        }
    }

    func refreshAvailability(
        sourceLang: String = "zh-CN",
        targetLang: String = "en",
        completion: ((AvailabilityStatus) -> Void)? = nil
    ) {
        let pairKey = "\(sourceLang)->\(targetLang)"
        // Headless `TranslationSession(installedSource:target:)` requires macOS 26.0+ (Swift 6.2 SDK).
        // On macOS 13–15 report `.unsupported` accurately so Preferences falls back cleanly to local CC-CEDICT + plugins.
        #if canImport(Translation) && compiler(>=6.2)
        if #available(macOS 26.0, *) {
            let srcId = Self.appleLocaleIdentifier(for: sourceLang)
            let tgtId = Self.appleLocaleIdentifier(for: targetLang)
            Task {
                let avail = LanguageAvailability()
                let st = await avail.status(
                    from: Locale.Language(identifier: srcId),
                    to: Locale.Language(identifier: tgtId)
                )
                let mapped: AvailabilityStatus
                switch st {
                case .installed: mapped = .installed
                case .supported: mapped = .supported
                default: mapped = .unsupported
                }
                DispatchQueue.main.async {
                    self.pairStatusCache[pairKey] = mapped
                    if sourceLang == "zh-CN" && targetLang == "en" {
                        self.status = mapped
                    }
                    completion?(mapped)
                }
            }
            return
        }
        #endif
        DispatchQueue.main.async {
            self.pairStatusCache[pairKey] = .unsupported
            self.status = .unsupported
            completion?(.unsupported)
        }
    }

    /// Translate text 100% offline using Apple Neural Engine if the requested language pair is installed.
    func translateOfflineIfAvailable(
        text: String,
        sourceLang: String,
        targetLang: String,
        completion: @escaping (String?) -> Void
    ) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              !targetLang.isEmpty,
              targetLang.lowercased() != "none" else {
            return
        }
        let cacheKey = "\(sourceLang)|\(targetLang)|\(trimmed)"
        if let cached = cache[cacheKey] {
            completion(cached)
            return
        }

        currentTask?.cancel()
        // `TranslationSession(installedSource:target:)` requires the macOS 26 SDK (Swift 6.2+).
        // Guarding with `compiler(>=6.2)` keeps local builds compiling cleanly on macOS 15 / Xcode 16 too.
        #if canImport(Translation) && compiler(>=6.2)
        if #available(macOS 26.0, *) {
            let srcId = Self.appleLocaleIdentifier(for: sourceLang)
            let tgtId = Self.appleLocaleIdentifier(for: targetLang)
            let pairKey = "\(sourceLang)->\(targetLang)"
            let knownStatus = pairStatusCache[pairKey]
            currentTask = Task {
                // 110ms debounce prevents waking Apple Neural Engine on throwaway mid-word prefixes during fast typing
                try? await Task.sleep(nanoseconds: 110_000_000)
                if Task.isCancelled { return }

                let src = Locale.Language(identifier: srcId)
                let tgt = Locale.Language(identifier: tgtId)
                if knownStatus != .installed {
                    let avail = LanguageAvailability()
                    let st = await avail.status(from: src, to: tgt)
                    if st != .installed {
                        DispatchQueue.main.async {
                            self.pairStatusCache[pairKey] = (st == .supported) ? .supported : .unsupported
                        }
                        return
                    }
                    if Task.isCancelled { return }
                }

                let session = TranslationSession(installedSource: src, target: tgt)
                do {
                    let resp = try await session.translate(trimmed)
                    if Task.isCancelled { return }
                    let out = resp.targetText.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !out.isEmpty {
                        DispatchQueue.main.async {
                            if self.cache.count > 512 { self.cache.removeAll() }
                            self.cache[cacheKey] = out
                            self.pairStatusCache[pairKey] = .installed
                            completion(out)
                        }
                    }
                } catch {}
            }
        }
        #endif
    }
}
