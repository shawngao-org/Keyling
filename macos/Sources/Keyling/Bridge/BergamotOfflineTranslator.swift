import Foundation
import JavaScriptCore
import zlib

/// Local on-device neural machine translation powered by Mozilla's open-source Bergamot WASM engine
/// (`browsermt/bergamot-translator`, MPL-2.0) running inside macOS's native `JavaScriptCore` VM.
///
/// Works 100% offline on macOS 13, 14, 15, and 26 (both Apple Silicon `arm64` and Intel `x86_64`)
/// with zero API keys, zero main-thread disk IO, and automatic lazy loading/unloading.
final class BergamotOfflineTranslator: @unchecked Sendable {
    static let shared = BergamotOfflineTranslator()

    static let mozillaModelsRegistryURL = URL(
        string: "https://storage.googleapis.com/moz-fx-translations-data--303e-prod-translations-data/db/models.json"
    )!

    struct ModelStatus: Equatable {
        let engineBundled: Bool
        let installedPairs: [String]
        let diskSizeBytes: UInt64

        var hasZhEnBidirectional: Bool {
            installedPairs.contains("zh-en") && installedPairs.contains("en-zh")
        }

        var hasAnyModel: Bool {
            !installedPairs.isEmpty
        }

        var diskSizeMBString: String {
            String(format: "%.1f MB", Double(diskSizeBytes) / (1024.0 * 1024.0))
        }
    }

    private let engineQueue = DispatchQueue(label: "com.keyling.bergamot.engine", qos: .userInitiated)
    private let downloadQueue = DispatchQueue(label: "com.keyling.bergamot.download", qos: .utility)
    private let stateLock = NSLock()

    // Owned exclusively by `engineQueue`
    private var jsContext: JSContext?
    private var loadedPairs: Set<String> = []

    // Protected by `stateLock`
    private var resultCache: [String: String] = [:]
    private var requestGen: UInt64 = 0
    private var pendingWorkItem: DispatchWorkItem?
    private var isDownloadingFlag = false

    private init() {}

    // MARK: - Paths & Language Normalization

    static func modelsRootDir() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Library/Application Support", isDirectory: true)
        return base.appendingPathComponent("Keyling/bergamot/models", isDirectory: true)
    }

    static func pairDirectory(for pair: String) -> URL {
        modelsRootDir().appendingPathComponent(pair, isDirectory: true)
    }

    static func locateBundledEngineDir() -> URL? {
        let fm = FileManager.default
        var candidates: [URL] = []

        if let res = Bundle.main.resourceURL {
            candidates.append(res.appendingPathComponent("bergamot", isDirectory: true))
        }
        // When invoked from nested `Keyling.app/Contents/Helpers/KeylingPreferences.app`,
        // locate parent `Keyling.app/Contents/Resources/bergamot`.
        let bundleURL = Bundle.main.bundleURL
        let parentAppResources = bundleURL
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .appendingPathComponent("Resources/bergamot", isDirectory: true)
        candidates.append(parentAppResources)

        // Installed location fallback
        let userInstalled = URL(fileURLWithPath: NSHomeDirectory())
            .appendingPathComponent("Library/Input Methods/Keyling.app/Contents/Resources/bergamot", isDirectory: true)
        candidates.append(userInstalled)

        let systemInstalled = URL(fileURLWithPath: "/Library/Input Methods/Keyling.app/Contents/Resources/bergamot", isDirectory: true)
        candidates.append(systemInstalled)

        // Local repo dev fallback
        let cwd = URL(fileURLWithPath: fm.currentDirectoryPath)
        candidates.append(cwd.appendingPathComponent("data/bergamot", isDirectory: true))

        for dir in candidates {
            let jsPath = dir.appendingPathComponent("bergamot-translator-worker.js").path
            let wasmGzPath = dir.appendingPathComponent("bergamot-translator-worker.wasm.gz").path
            let wasmRawPath = dir.appendingPathComponent("bergamot-translator-worker.wasm").path
            if fm.fileExists(atPath: jsPath) && (fm.fileExists(atPath: wasmGzPath) || fm.fileExists(atPath: wasmRawPath)) {
                return dir
            }
        }
        return nil
    }

    static func bergamotLangCode(for code: String) -> String {
        switch code.lowercased() {
        case "zh-cn", "zh-hans", "zh": return "zh"
        case "zh-tw", "zh-hk", "zh-hant": return "zh"
        case "en", "en-us", "en-gb": return "en"
        case "ja", "jp": return "ja"
        case "ko", "kr": return "ko"
        case "fr": return "fr"
        case "de": return "de"
        case "es": return "es"
        case "ru": return "ru"
        default:
            return code.split(separator: "-").first.map { String($0).lowercased() } ?? code.lowercased()
        }
    }

    static func isPairInstalled(_ pair: String) -> Bool {
        let dir = pairDirectory(for: pair)
        let fm = FileManager.default
        let hasModel = fm.fileExists(atPath: dir.appendingPathComponent("model.bin").path)
        let hasLex = fm.fileExists(atPath: dir.appendingPathComponent("lexicalShortlist.bin").path)
        let hasSingleVocab = fm.fileExists(atPath: dir.appendingPathComponent("vocab.bin").path)
        let hasSplitVocab = fm.fileExists(atPath: dir.appendingPathComponent("srcVocab.bin").path)
            && fm.fileExists(atPath: dir.appendingPathComponent("trgVocab.bin").path)
        return hasModel && hasLex && (hasSingleVocab || hasSplitVocab)
    }

    /// Resolves direct (`[src-tgt]`) or pivot (`[src-en, en-tgt]`) installed model route.
    func resolveInstalledRoute(sourceLang: String, targetLang: String) -> [String]? {
        let src = Self.bergamotLangCode(for: sourceLang)
        let tgt = Self.bergamotLangCode(for: targetLang)
        guard !src.isEmpty, !tgt.isEmpty, src != tgt else { return nil }
        let direct = "\(src)-\(tgt)"
        if Self.isPairInstalled(direct) {
            return [direct]
        }
        if src != "en" && tgt != "en" {
            let leg1 = "\(src)-en"
            let leg2 = "en-\(tgt)"
            if Self.isPairInstalled(leg1) && Self.isPairInstalled(leg2) {
                return [leg1, leg2]
            }
        }
        return nil
    }

    func hasInstalledRoute(sourceLang: String, targetLang: String) -> Bool {
        Self.locateBundledEngineDir() != nil && resolveInstalledRoute(sourceLang: sourceLang, targetLang: targetLang) != nil
    }

    func inspectStatus() -> ModelStatus {
        let fm = FileManager.default
        let root = Self.modelsRootDir()
        var pairs: [String] = []
        var totalBytes: UInt64 = 0

        if let entries = try? fm.contentsOfDirectory(at: root, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles]) {
            for url in entries {
                let pairName = url.lastPathComponent
                if Self.isPairInstalled(pairName) {
                    pairs.append(pairName)
                }
                if let subFiles = try? fm.contentsOfDirectory(at: url, includingPropertiesForKeys: [.fileSizeKey]) {
                    for f in subFiles {
                        if let sz = try? f.resourceValues(forKeys: [.fileSizeKey]).fileSize {
                            totalBytes += UInt64(max(0, sz))
                        }
                    }
                }
            }
        }
        pairs.sort()
        return ModelStatus(
            engineBundled: Self.locateBundledEngineDir() != nil,
            installedPairs: pairs,
            diskSizeBytes: totalBytes
        )
    }

    // MARK: - Offline Translation API (Zero Main-Thread IO)

    /// Debounced offline translation via Bergamot WASM on a dedicated background serial queue.
    func translateOffline(
        text: String,
        sourceLang: String,
        targetLang: String,
        completion: @escaping (String?) -> Void
    ) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              let route = resolveInstalledRoute(sourceLang: sourceLang, targetLang: targetLang) else {
            return
        }

        let cacheKey = "\(sourceLang)|\(targetLang)|\(trimmed)"
        stateLock.lock()
        if let cached = resultCache[cacheKey] {
            stateLock.unlock()
            DispatchQueue.main.async {
                completion(cached)
            }
            return
        }
        pendingWorkItem?.cancel()
        requestGen &+= 1
        let myGen = requestGen

        let work = DispatchWorkItem { [weak self] in
            guard let self = self else { return }
            self.stateLock.lock()
            let stillCurrent = (self.requestGen == myGen)
            self.stateLock.unlock()
            guard stillCurrent else { return }

            let translated = self.runTranslateOnEngineQueue(text: trimmed, route: route)

            self.stateLock.lock()
            let stillCurrentAfter = (self.requestGen == myGen)
            if let out = translated, !out.isEmpty {
                if self.resultCache.count >= 512 {
                    self.resultCache.removeAll(keepingCapacity: true)
                }
                self.resultCache[cacheKey] = out
            }
            self.stateLock.unlock()

            if stillCurrentAfter, let out = translated, !out.isEmpty {
                DispatchQueue.main.async {
                    completion(out)
                }
            }
        }
        pendingWorkItem = work
        stateLock.unlock()

        // 110ms debounce avoids churning WASM inference on throwaway mid-word prefixes during rapid typing
        engineQueue.asyncAfter(deadline: .now() + .milliseconds(110), execute: work)
    }

    /// Synchronous translation helper (intended for CLI verification/tests; never call on UI thread).
    func translateOfflineSync(text: String, sourceLang: String, targetLang: String) -> String? {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              let route = resolveInstalledRoute(sourceLang: sourceLang, targetLang: targetLang) else {
            return nil
        }
        return engineQueue.sync {
            self.runTranslateOnEngineQueue(text: trimmed, route: route)
        }
    }

    /// Releases loaded WASM VM & model memory when user toggles Bergamot OFF or deletes models.
    func unloadEngine() {
        stateLock.lock()
        pendingWorkItem?.cancel()
        pendingWorkItem = nil
        requestGen &+= 1
        resultCache.removeAll()
        stateLock.unlock()

        engineQueue.async { [weak self] in
            guard let self = self else { return }
            if let ctx = self.jsContext {
                ctx.evaluateScript("if (typeof __freeAllModels === 'function') { __freeAllModels(); }")
            }
            self.loadedPairs.removeAll()
            self.jsContext = nil
        }
    }

    // MARK: - JavaScriptCore Bergamot WASM Runtime (engineQueue only)

    private func ensureContextLoaded() -> JSContext? {
        if let existing = jsContext {
            return existing
        }
        guard let engineDir = Self.locateBundledEngineDir() else {
            return nil
        }

        let jsURL = engineDir.appendingPathComponent("bergamot-translator-worker.js")
        guard let glueJs = try? String(contentsOf: jsURL, encoding: .utf8) else {
            return nil
        }

        let wasmRawURL = engineDir.appendingPathComponent("bergamot-translator-worker.wasm")
        let wasmGzURL = engineDir.appendingPathComponent("bergamot-translator-worker.wasm.gz")
        let wasmBytes: Data
        if let raw = try? Data(contentsOf: wasmRawURL) {
            wasmBytes = raw
        } else if let gz = try? Data(contentsOf: wasmGzURL), let decompressed = Self.gunzip(gz) {
            wasmBytes = decompressed
        } else {
            return nil
        }

        guard let ctx = JSContext() else { return nil }
        ctx.exceptionHandler = { _, _ in }

        let perfNow: @convention(block) () -> Double = { CFAbsoluteTimeGetCurrent() * 1000.0 }
        let noopLog: @convention(block) (String) -> Void = { _ in }
        ctx.setObject(perfNow, forKeyedSubscript: "__perfNow" as NSString)
        ctx.setObject(noopLog, forKeyedSubscript: "__noopLog" as NSString)

        ctx.evaluateScript("""
        var globalThis = this;
        var self = this;
        var console = { log: __noopLog, warn: __noopLog, error: __noopLog };
        var performance = { now: __perfNow };
        """)

        ctx.setObject(Self.makeJSUint8Array(wasmBytes, in: ctx), forKeyedSubscript: "__wasmBytes" as NSString)

        ctx.evaluateScript("""
        var Module = {
          instantiateWasm: function(info, accept) {
            var gemmMap = {
              'int8_prepare_a': 'int8PrepareAFallback',
              'int8_prepare_b': 'int8PrepareBFallback',
              'int8_prepare_b_from_transposed': 'int8PrepareBFromTransposedFallback',
              'int8_prepare_b_from_quantized_transposed': 'int8PrepareBFromQuantizedTransposedFallback',
              'int8_prepare_bias': 'int8PrepareBiasFallback',
              'int8_multiply_and_add_bias': 'int8MultiplyAndAddBiasFallback',
              'int8_select_columns_of_b': 'int8SelectColumnsOfBFallback'
            };
            var wasmGemm = {};
            for (var k in gemmMap) {
              (function(key, fnName) {
                wasmGemm[key] = function() { return Module['asm'][fnName].apply(null, arguments); };
              })(k, gemmMap[k]);
            }
            var imports = Object.assign({}, info, { wasm_gemm: wasmGemm });
            var mod = new WebAssembly.Module(__wasmBytes);
            var inst = new WebAssembly.Instance(mod, imports);
            accept(inst);
            return inst.exports;
          }
        };
        """)

        ctx.evaluateScript(glueJs)
        // Release raw WASM input buffer after module compilation
        ctx.evaluateScript("__wasmBytes = null;")

        ctx.evaluateScript("""
        var __service = new Module.BlockingService({ cacheSize: 1024 });
        var __models = {};

        function __toAligned(u8, align) {
          var mem = new Module.AlignedMemory(u8.byteLength, align);
          mem.getByteArrayView().set(new Int8Array(u8.buffer, u8.byteOffset, u8.byteLength));
          return mem;
        }

        function __loadPair(pairKey, modelU8, lexU8, vocab1U8, vocab2U8) {
          if (__models[pairKey]) {
            __models[pairKey].delete();
            delete __models[pairKey];
          }
          var modelMem = __toAligned(modelU8, 256);
          var lexMem = __toAligned(lexU8, 64);
          var vocabs = new Module.AlignedMemoryList();
          vocabs.push_back(__toAligned(vocab1U8, 64));
          if (vocab2U8 && vocab2U8.byteLength > 0) {
            vocabs.push_back(__toAligned(vocab2U8, 64));
          }
          var yaml =
            "beam-size: 1\\n" +
            "normalize: 1.0\\n" +
            "word-penalty: 0\\n" +
            "cpu-threads: 0\\n" +
            "gemm-precision: int8shiftAlphaAll\\n" +
            "skip-cost: true\\n" +
            "alignment: soft\\n" +
            "quiet: true\\n" +
            "quiet-translation: true\\n" +
            "max-length-break: 128\\n" +
            "mini-batch-words: 1024\\n" +
            "workspace: 128\\n" +
            "max-length-factor: 2.0\\n";
          __models[pairKey] = new Module.TranslationModel(yaml, modelMem, lexMem, vocabs, null);
          return true;
        }

        function __translateDirect(pairKey, text) {
          var mdl = __models[pairKey];
          if (!mdl) return "";
          var input = new Module.VectorString();
          input.push_back(text);
          var opts = new Module.VectorResponseOptions();
          opts.push_back({ alignment: false, html: false, qualityScores: false });
          var resp = __service.translate(mdl, input, opts);
          var out = resp.get(0).getTranslatedText();
          input.delete();
          opts.delete();
          resp.delete();
          return out || "";
        }

        function __translatePivot(pairKey1, pairKey2, text) {
          var m1 = __models[pairKey1];
          var m2 = __models[pairKey2];
          if (!m1 || !m2) return "";
          var input = new Module.VectorString();
          input.push_back(text);
          var opts = new Module.VectorResponseOptions();
          opts.push_back({ alignment: false, html: false, qualityScores: false });
          var resp = __service.translateViaPivoting(m1, m2, input, opts);
          var out = resp.get(0).getTranslatedText();
          input.delete();
          opts.delete();
          resp.delete();
          return out || "";
        }

        function __freeAllModels() {
          for (var k in __models) {
            try { __models[k].delete(); } catch (e) {}
            delete __models[k];
          }
          if (__service) {
            try { __service.delete(); } catch (e) {}
            __service = null;
          }
        }
        """)

        jsContext = ctx
        loadedPairs.removeAll()
        return ctx
    }

    private func ensurePairLoaded(_ pair: String, in ctx: JSContext) -> Bool {
        if loadedPairs.contains(pair) {
            return true
        }
        let dir = Self.pairDirectory(for: pair)
        guard let modelData = try? Data(contentsOf: dir.appendingPathComponent("model.bin")),
              let lexData = try? Data(contentsOf: dir.appendingPathComponent("lexicalShortlist.bin")) else {
            return false
        }

        let vocab1Data: Data
        let vocab2Data: Data?
        if let single = try? Data(contentsOf: dir.appendingPathComponent("vocab.bin")) {
            vocab1Data = single
            vocab2Data = nil
        } else if let src = try? Data(contentsOf: dir.appendingPathComponent("srcVocab.bin")),
                  let trg = try? Data(contentsOf: dir.appendingPathComponent("trgVocab.bin")) {
            vocab1Data = src
            vocab2Data = trg
        } else {
            return false
        }

        guard let loadFn = ctx.objectForKeyedSubscript("__loadPair") else { return false }
        let args: [Any] = [
            pair,
            Self.makeJSUint8Array(modelData, in: ctx),
            Self.makeJSUint8Array(lexData, in: ctx),
            Self.makeJSUint8Array(vocab1Data, in: ctx),
            vocab2Data.map { Self.makeJSUint8Array($0, in: ctx) } ?? JSValue(nullIn: ctx)!,
        ]
        let ok = loadFn.call(withArguments: args)?.toBool() ?? false
        if ok {
            loadedPairs.insert(pair)
        }
        return ok
    }

    private func runTranslateOnEngineQueue(text: String, route: [String]) -> String? {
        guard let ctx = ensureContextLoaded() else { return nil }
        for pair in route {
            guard ensurePairLoaded(pair, in: ctx) else { return nil }
        }
        let result: String?
        if route.count == 1 {
            result = ctx.objectForKeyedSubscript("__translateDirect")?
                .call(withArguments: [route[0], text])?
                .toString()
        } else if route.count == 2 {
            result = ctx.objectForKeyedSubscript("__translatePivot")?
                .call(withArguments: [route[0], route[1], text])?
                .toString()
        } else {
            result = nil
        }
        let trimmed = result?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return trimmed.isEmpty ? nil : trimmed
    }

    private static func makeJSUint8Array(_ data: Data, in ctx: JSContext) -> JSValue {
        var exc: JSValueRef? = nil
        let jsRef = JSObjectMakeTypedArray(ctx.jsGlobalContextRef, kJSTypedArrayTypeUint8Array, data.count, &exc)
        if let ptr = JSObjectGetTypedArrayBytesPtr(ctx.jsGlobalContextRef, jsRef, &exc) {
            data.copyBytes(to: ptr.assumingMemoryBound(to: UInt8.self), count: data.count)
        }
        return JSValue(jsValueRef: jsRef, in: ctx)
    }

    // MARK: - Official Mozilla Model Downloader & Manager

    func downloadPairs(
        _ pairs: [String] = ["zh-en", "en-zh"],
        progress: @escaping (Double, String) -> Void,
        completion: @escaping (Result<ModelStatus, Error>) -> Void
    ) {
        stateLock.lock()
        if isDownloadingFlag {
            stateLock.unlock()
            return
        }
        isDownloadingFlag = true
        stateLock.unlock()

        downloadQueue.async { [weak self] in
            guard let self = self else { return }
            defer {
                self.stateLock.lock()
                self.isDownloadingFlag = false
                self.stateLock.unlock()
            }

            do {
                DispatchQueue.main.async { progress(0.03, "models.json") }
                let registryData = try self.fetchSync(url: Self.mozillaModelsRegistryURL, timeout: 20)
                guard let rootObj = try JSONSerialization.jsonObject(with: registryData) as? [String: Any],
                      let baseUrl = rootObj["baseUrl"] as? String,
                      let modelsMap = rootObj["models"] as? [String: [[String: Any]]] else {
                    throw NSError(domain: "Bergamot", code: 1, userInfo: [NSLocalizedDescriptionKey: "Invalid Mozilla models registry JSON"])
                }

                // Collect exact download tasks across requested pairs
                struct DownloadTaskItem {
                    let pair: String
                    let filename: String
                    let url: URL
                }
                var tasks: [DownloadTaskItem] = []

                for pair in pairs {
                    guard let candidates = modelsMap[pair], !candidates.isEmpty else { continue }
                    let chosen = Self.pickBestModelEntry(from: candidates)
                    guard let files = chosen["files"] as? [String: [String: Any]] else { continue }

                    let keysToFetch = ["model", "lexicalShortlist", "vocab", "srcVocab", "trgVocab"]
                    for k in keysToFetch {
                        if let fileMeta = files[k], let relPath = fileMeta["path"] as? String,
                           let fullURL = URL(string: "\(baseUrl)/\(relPath)") {
                            tasks.append(DownloadTaskItem(pair: pair, filename: "\(k).bin", url: fullURL))
                        }
                    }
                }

                guard !tasks.isEmpty else {
                    throw NSError(domain: "Bergamot", code: 2, userInfo: [NSLocalizedDescriptionKey: "No matching Bergamot models found in Mozilla registry"])
                }

                let fm = FileManager.default
                for (idx, item) in tasks.enumerated() {
                    let frac = 0.08 + (Double(idx) / Double(tasks.count)) * 0.88
                    DispatchQueue.main.async {
                        progress(frac, "\(item.pair) · \(item.filename)")
                    }
                    let pairDir = Self.pairDirectory(for: item.pair)
                    try fm.createDirectory(at: pairDir, withIntermediateDirectories: true)

                    let gzData = try self.fetchSync(url: item.url, timeout: 120)
                    guard let rawData = Self.gunzip(gzData), !rawData.isEmpty else {
                        throw NSError(domain: "Bergamot", code: 3, userInfo: [NSLocalizedDescriptionKey: "Failed to decompress \(item.filename)"])
                    }

                    let destURL = pairDir.appendingPathComponent(item.filename)
                    let tmpURL = pairDir.appendingPathComponent(".\(item.filename).tmp")
                    try rawData.write(to: tmpURL, options: .atomic)
                    if fm.fileExists(atPath: destURL.path) {
                        try fm.removeItem(at: destURL)
                    }
                    try fm.moveItem(at: tmpURL, to: destURL)
                }

                // Clear stale loaded models so newly downloaded weights load cleanly on next query
                self.unloadEngine()

                let finalStatus = self.inspectStatus()
                DispatchQueue.main.async {
                    progress(1.0, "done")
                    completion(.success(finalStatus))
                }
            } catch {
                DispatchQueue.main.async {
                    completion(.failure(error))
                }
            }
        }
    }

    func deleteAllModels() -> ModelStatus {
        unloadEngine()
        let root = Self.modelsRootDir()
        try? FileManager.default.removeItem(at: root)
        return inspectStatus()
    }

    private static func pickBestModelEntry(from entries: [[String: Any]]) -> [String: Any] {
        // Prefer `base-memory` (~43MB, fast CPU load & high accuracy), then `Release Desktop` / `Release`
        if let baseMemRelease = entries.first(where: {
            ($0["architecture"] as? String) == "base-memory"
                && (($0["releaseStatus"] as? String)?.hasPrefix("Release") ?? false)
        }) {
            return baseMemRelease
        }
        if let baseMem = entries.first(where: { ($0["architecture"] as? String) == "base-memory" }) {
            return baseMem
        }
        if let release = entries.first(where: {
            (($0["releaseStatus"] as? String)?.hasPrefix("Release") ?? false)
        }) {
            return release
        }
        return entries[0]
    }

    private func fetchSync(url: URL, timeout: TimeInterval) throws -> Data {
        let sem = DispatchSemaphore(value: 0)
        var outData: Data?
        var outError: Error?

        let cfg = URLSessionConfiguration.default
        cfg.timeoutIntervalForRequest = timeout
        cfg.timeoutIntervalForResource = timeout
        let session = URLSession(configuration: cfg)
        defer { session.finishTasksAndInvalidate() }

        var req = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: timeout)
        req.setValue("Keyling/0.3 (Bergamot-Offline)", forHTTPHeaderField: "User-Agent")

        let task = session.dataTask(with: req) { data, resp, err in
            defer { sem.signal() }
            if let err = err {
                outError = err
                return
            }
            if let http = resp as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
                outError = NSError(
                    domain: "BergamotHTTP",
                    code: http.statusCode,
                    userInfo: [NSLocalizedDescriptionKey: "HTTP \(http.statusCode) downloading \(url.lastPathComponent)"]
                )
                return
            }
            outData = data
        }
        task.resume()
        sem.wait()

        if let err = outError {
            throw err
        }
        guard let data = outData, !data.isEmpty else {
            throw NSError(domain: "BergamotHTTP", code: -1, userInfo: [NSLocalizedDescriptionKey: "Empty response from \(url.lastPathComponent)"])
        }
        return data
    }

    // MARK: - Native zlib Gzip Decompression

    static func gunzip(_ data: Data) -> Data? {
        guard !data.isEmpty else { return nil }
        var stream = z_stream()
        let initRes = inflateInit2_(&stream, MAX_WBITS + 32, ZLIB_VERSION, Int32(MemoryLayout<z_stream>.size))
        guard initRes == Z_OK else { return nil }
        defer { inflateEnd(&stream) }

        var output = Data()
        output.reserveCapacity(data.count * 2)
        let chunkSize = 65_536
        var buffer = [UInt8](repeating: 0, count: chunkSize)

        let ok: Bool = data.withUnsafeBytes { rawBuf in
            guard let base = rawBuf.bindMemory(to: Bytef.self).baseAddress else { return false }
            stream.next_in = UnsafeMutablePointer<Bytef>(mutating: base)
            stream.avail_in = uInt(data.count)

            while true {
                let status: Int32 = buffer.withUnsafeMutableBytes { outBuf in
                    stream.next_out = outBuf.bindMemory(to: Bytef.self).baseAddress
                    stream.avail_out = uInt(chunkSize)
                    return inflate(&stream, Z_NO_FLUSH)
                }
                let produced = chunkSize - Int(stream.avail_out)
                if produced > 0 {
                    output.append(buffer, count: produced)
                }
                if status == Z_STREAM_END {
                    return true
                }
                if status != Z_OK {
                    return false
                }
            }
        }
        return ok ? output : nil
    }
}
