import Cocoa
import SwiftUI
import UniformTypeIdentifiers
#if canImport(Translation)
import Translation
#endif

final class PreferencesWindowController {
    static let shared = PreferencesWindowController()
    private var window: NSWindow?

    /// Invoked by the background IMK daemon when the user clicks Preferences in the top menu bar.
    /// Launches the standalone nested helper app (`KeylingPreferences.app`) in its own process with
    /// a separate bundle identifier so macOS NEVER deactivates the IMK server or switches the input method.
    func openFromIMK() {
        let running = NSRunningApplication.runningApplications(withBundleIdentifier: "com.keyling.preferences")
        if !running.isEmpty {
            LlimeIPC.notifyShowPreferences()
            return
        }

        let helperURL = Bundle.main.bundleURL
            .appendingPathComponent("Contents/Helpers/KeylingPreferences.app")
        if FileManager.default.fileExists(atPath: helperURL.path) {
            let config = NSWorkspace.OpenConfiguration()
            config.activates = true
            config.createsNewApplicationInstance = false
            NSWorkspace.shared.openApplication(at: helperURL, configuration: config) { _, _ in }
            return
        }

        if let exeURL = Bundle.main.executableURL {
            let proc = Process()
            proc.executableURL = exeURL
            proc.arguments = ["--preferences"]
            try? proc.run()
        }
    }

    func refreshWindowTitle() {
        window?.title = L10n.shared.t(.prefsWindowTitle)
    }

    /// Invoked inside the standalone `KeylingPreferences.app` process.
    func showStandaloneWindow() {
        let win: NSWindow
        if let existing = window {
            win = existing
            win.title = L10n.shared.t(.prefsWindowTitle)
        } else {
            let hosting = NSHostingController(rootView: PreferencesRootView())
            let created = NSWindow(
                contentRect: NSRect(x: 0, y: 0, width: 880, height: 660),
                styleMask: [.titled, .closable, .miniaturizable, .resizable],
                backing: .buffered,
                defer: false
            )
            created.title = L10n.shared.t(.prefsWindowTitle)
            created.titlebarSeparatorStyle = .line
            created.contentMinSize = NSSize(width: 800, height: 560)
            created.contentViewController = hosting
            created.setContentSize(NSSize(width: 880, height: 660))
            created.center()
            created.isReleasedWhenClosed = false
            created.level = .normal
            created.hidesOnDeactivate = false
            self.window = created
            win = created
        }

        NSApp.activate(ignoringOtherApps: true)
        win.makeKeyAndOrderFront(nil)
    }
}

final class PreferencesStore: ObservableObject {
    @Published var config: AppConfigDTO
    @Published var themes: [ThemeDefinitionDTO] = []
    @Published var themesDir: String = ""
    @Published var plugins: [PluginManifestDTO] = []
    @Published var vocab: [VocabEntryDTO] = []
    @Published var dictStats: DictStatsDTO?
    @Published var appleTranslationStatus: AppleOfflineTranslator.AvailabilityStatus = AppleOfflineTranslator.shared.status
    @Published var bergamotStatus: BergamotOfflineTranslator.ModelStatus = BergamotOfflineTranslator.shared.inspectStatus()
    @Published var bergamotDownloading: Bool = false
    @Published var bergamotDownloadProgress: Double = 0.0
    @Published var bergamotDownloadDetail: String = ""
    @Published var availableUpdate: ReleaseUpdateInfo? = UpdateChecker.shared.cachedAvailableUpdate()
    @Published var isCheckingUpdate: Bool = false
    @Published var updateStatusText: String = ""
    @Published var updateStatusIsError: Bool = false
    @Published var apiKeyDrafts: [String: String] = [:]
    @Published var statusMessage: String = ""
    @Published var statusIsError: Bool = false

    private let bridge = LlimeBridge.shared
    private var externalChangeObserver: NSObjectProtocol?
    private var lastSyncedConfigData: Data?
    private let configEncoder = JSONEncoder()

    init() {
        self.config = bridge.getConfig() ?? AppConfigDTO(
            ui_language: "system",
            input_mode: "chinese",
            learning_target_lang: "en",
            english_target_lang: "zh-CN",
            enable_english_candidates: true,
            enable_bilingual_input: true,
            enable_aux_learning_info: false,
            enable_vocab_book: false,
            enable_ai_polish_grammar: false,
            translation_mode: "traditional",
            network_enabled: true,
            auto_pair_enabled: true,
            chinese_full_width_punctuation: true,
            candidate_orientation: "horizontal",
            candidates_per_page: 6,
            expandable_candidates_enabled: true,
            active_theme_id: "default",
            fuzzy_pinyin: FuzzyPinyinConfigDTO(
                enabled: true, z_zh: true, c_ch: true, s_sh: true, l_n: true,
                f_h: false, r_l: false, an_ang: true, en_eng: true, in_ing: true,
                ian_iang: false, uan_uang: false
            ),
            pinyin_scheme: "full_pinyin",
            jianpin_enabled: true,
            shortcuts: ShortcutConfigDTO(
                switch_language: "Shift",
                toggle_target_language: "Tab",
                toggle_vocab_bookmark: "Shift+Tab",
                toggle_translation_mode: "Ctrl+T",
                toggle_expand_candidates: "`",
                toggle_punctuation: "Ctrl+."
            ),
            dict_auto_sync_enabled: true,
            dict_sync_interval_hours: 168,
            dict_last_sync_secs: 0,
            dict_google_source_url: "",
            dict_cedict_source_url: ""
        )
        L10n.shared.apply(setting: self.config.ui_language)
        reloadAll()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { [weak self] in
            self?.dictStats = self?.bridge.getDictStats()
            // Quietly refresh GitHub Release status in Preferences (even when popups are muted!)
            self?.checkForUpdates(forceNetwork: false)
        }
        externalChangeObserver = NotificationCenter.default.addObserver(
            forName: .llimeConfigDidChange,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.reloadAll()
        }
    }

    deinit {
        if let obs = externalChangeObserver {
            NotificationCenter.default.removeObserver(obs)
        }
    }

    func reloadAll() {
        if let latest = bridge.getConfig() {
            lastSyncedConfigData = try? configEncoder.encode(latest)
            config = latest
            L10n.shared.apply(setting: latest.ui_language)
        }
        themes = bridge.listThemesFull()
        themesDir = bridge.getThemesDir()
        plugins = bridge.listPlugins()
        vocab = bridge.listVocab()
        dictStats = bridge.getDictStats()
        availableUpdate = UpdateChecker.shared.cachedAvailableUpdate()
        bergamotStatus = BergamotOfflineTranslator.shared.inspectStatus()
        AppleOfflineTranslator.shared.refreshAvailability { [weak self] st in
            self?.appleTranslationStatus = st
        }
    }

    func checkForUpdates(forceNetwork: Bool) {
        guard !isCheckingUpdate else { return }
        if !config.network_enabled {
            availableUpdate = UpdateChecker.shared.cachedAvailableUpdate()
            if forceNetwork {
                updateStatusText = L10n.shared.t(.updateOfflineHint)
                updateStatusIsError = true
            }
            return
        }

        isCheckingUpdate = true
        if forceNetwork {
            updateStatusText = ""
            updateStatusIsError = false
        }

        UpdateChecker.shared.checkForUpdates(forceNetwork: forceNetwork) { [weak self] result in
            guard let self = self else { return }
            self.isCheckingUpdate = false
            switch result {
            case .updateAvailable(let info):
                self.availableUpdate = info
                self.updateStatusText = L10n.shared.updateAvailableSummary(
                    latest: info.version,
                    current: UpdateChecker.currentAppVersion
                )
                self.updateStatusIsError = false
            case .upToDate:
                self.availableUpdate = nil
                if forceNetwork {
                    self.updateStatusText = L10n.shared.t(.updateUpToDate)
                    self.updateStatusIsError = false
                }
            case .offline:
                self.availableUpdate = UpdateChecker.shared.cachedAvailableUpdate()
                if forceNetwork {
                    self.updateStatusText = L10n.shared.t(.updateOfflineHint)
                    self.updateStatusIsError = true
                }
            case .failure(let msg):
                self.availableUpdate = UpdateChecker.shared.cachedAvailableUpdate()
                if forceNetwork {
                    self.updateStatusText = L10n.shared.updateCheckFailed(msg)
                    self.updateStatusIsError = true
                }
            }
        }
    }

    func downloadBergamotZhEn() {
        guard !bergamotDownloading else { return }
        bergamotDownloading = true
        bergamotDownloadProgress = 0.02
        bergamotDownloadDetail = "models.json"
        BergamotOfflineTranslator.shared.downloadPairs(["zh-en", "en-zh"]) { [weak self] prog, detail in
            self?.bergamotDownloadProgress = prog
            self?.bergamotDownloadDetail = detail
        } completion: { [weak self] result in
            guard let self = self else { return }
            self.bergamotDownloading = false
            switch result {
            case .success(let st):
                self.bergamotStatus = st
                if !self.config.enable_bergamot_offline {
                    self.config.enable_bergamot_offline = true
                    self.saveConfig()
                } else {
                    LlimeIPC.notifyExternalStateDidChange()
                }
                self.setStatus(L10n.shared.t(.statusBergamotDownloadDone))
            case .failure(let err):
                self.setStatus("\(L10n.shared.t(.statusBergamotDownloadFailed))\(err.localizedDescription)", isError: true)
            }
        }
    }

    func deleteBergamotModels() {
        bergamotStatus = BergamotOfflineTranslator.shared.deleteAllModels()
        LlimeIPC.notifyExternalStateDidChange()
        setStatus(L10n.shared.t(.statusBergamotModelsDeleted))
    }

    func setStatus(_ msg: String, isError: Bool = false) {
        statusIsError = isError
        statusMessage = msg
    }

    func updateUiLanguage(_ newValue: String) {
        config.ui_language = newValue
        L10n.shared.apply(setting: newValue)
        if bridge.updateConfig(config) {
            LlimeIPC.notifyExternalStateDidChange()
            NotificationCenter.default.post(name: .llimeLocaleDidChange, object: nil)
            setStatus(L10n.shared.t(.statusConfigSaved))
        }
    }

    func applyTheme(id: String) {
        config.active_theme_id = id
        if bridge.updateConfig(config) {
            ThemeImageCache.shared.clear()
            LlimeIPC.notifyExternalStateDidChange()
            let name = themes.first(where: { $0.id == id })?.meta.name ?? id
            setStatus(L10n.shared.statusThemeApplied(name))
        } else {
            setStatus(L10n.shared.t(.statusThemeApplyFailed), isError: true)
        }
    }

    func reloadThemesFromDisk() {
        ThemeImageCache.shared.clear()
        themes = bridge.reloadThemes()
        if let latest = bridge.getConfig() {
            config = latest
        }
        LlimeIPC.notifyExternalStateDidChange()
        setStatus(L10n.shared.statusThemesRefreshed(themes.count))
    }

    func openThemesFolder() {
        let dir = themesDir.isEmpty ? bridge.getThemesDir() : themesDir
        guard !dir.isEmpty else { return }
        try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
        NSWorkspace.shared.open(URL(fileURLWithPath: dir))
    }

    func importThemeFromPanel() {
        let l10n = L10n.shared
        let panel = NSOpenPanel()
        panel.title = l10n.t(.panelImportThemeTitle)
        panel.prompt = l10n.t(.panelImportThemePrompt)
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        var types: [UTType] = [.zip]
        if let llthemeType = UTType(filenameExtension: "lltheme") {
            types.insert(llthemeType, at: 0)
        }
        panel.allowedContentTypes = types
        if panel.runModal() == .OK, let url = panel.url {
            let res = bridge.importTheme(path: url.path)
            if res.ok, let meta = res.meta {
                ThemeImageCache.shared.clear()
                themes = bridge.listThemesFull()
                LlimeIPC.notifyExternalStateDidChange()
                setStatus(l10n.statusThemeImported(meta.name))
            } else {
                setStatus(l10n.statusImportFailed(res.error ?? l10n.t(.statusUnknownError)), isError: true)
            }
        }
    }

    func exportThemeArchive(id: String) {
        let l10n = L10n.shared
        let panel = NSSavePanel()
        panel.title = l10n.t(.panelExportThemeTitle)
        panel.nameFieldStringValue = "\(id).lltheme"
        if let llthemeType = UTType(filenameExtension: "lltheme") {
            panel.allowedContentTypes = [llthemeType, .zip]
        } else {
            panel.allowedContentTypes = [.zip]
        }
        if panel.runModal() == .OK, let url = panel.url {
            let res = bridge.exportThemeArchive(id: id, destPath: url.path)
            if res.ok {
                setStatus(l10n.statusThemeExported(url.lastPathComponent))
            } else {
                setStatus(l10n.statusExportFailed(res.error ?? l10n.t(.statusUnknownError)), isError: true)
            }
        }
    }

    func saveCustomTheme(_ theme: ThemeDefinitionDTO, applyNow: Bool) -> Bool {
        let l10n = L10n.shared
        let res = bridge.saveCustomTheme(theme)
        if res.ok, let meta = res.meta {
            ThemeImageCache.shared.clear()
            themes = bridge.listThemesFull()
            if applyNow {
                applyTheme(id: meta.id)
            } else {
                LlimeIPC.notifyExternalStateDidChange()
                setStatus(l10n.statusThemeSaved(meta.name))
            }
            return true
        } else {
            setStatus(l10n.statusThemeSaveFailed(res.error ?? l10n.t(.statusUnknownError)), isError: true)
            return false
        }
    }

    func deleteTheme(id: String) {
        let l10n = L10n.shared
        let name = themes.first(where: { $0.id == id })?.meta.name ?? id
        let res = bridge.deleteTheme(id: id)
        if res.ok {
            ThemeImageCache.shared.clear()
            themes = bridge.listThemesFull()
            if let latest = bridge.getConfig() {
                config = latest
            }
            LlimeIPC.notifyExternalStateDidChange()
            setStatus(l10n.statusThemeDeleted(name))
        } else {
            setStatus(l10n.statusDeleteFailed(res.error ?? l10n.t(.statusUnknownError)), isError: true)
        }
    }

    func triggerDictSync() {
        let l10n = L10n.shared
        if bridge.triggerDictSync() {
            setStatus(l10n.t(.statusSyncStarted))
        } else {
            setStatus(l10n.t(.statusOfflineCannotSync), isError: true)
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.5) { [weak self] in
            self?.dictStats = self?.bridge.getDictStats()
            LlimeIPC.notifyExternalStateDidChange()
        }
    }

    func saveConfig() {
        let encoded = try? configEncoder.encode(config)
        if let encoded, encoded == lastSyncedConfigData {
            return
        }
        if bridge.updateConfig(config) {
            lastSyncedConfigData = encoded
            LlimeIPC.notifyExternalStateDidChange()
            setStatus(L10n.shared.t(.statusConfigSaved))
        }
    }

    func togglePlugin(id: String, enabled: Bool) {
        bridge.setPluginEnabled(id: id, enabled: enabled)
        plugins = bridge.listPlugins()
        LlimeIPC.notifyExternalStateDidChange()
    }

    func savePluginApiKey(pluginId: String) {
        let key = apiKeyDrafts[pluginId] ?? ""
        bridge.setPluginSecret(pluginId: pluginId, key: "api_key", value: key)
        LlimeIPC.notifyExternalStateDidChange()
        setStatus(L10n.shared.statusApiKeySaved(pluginId))
    }

    func exportFile(content: String, defaultName: String) {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = defaultName
        if panel.runModal() == .OK, let url = panel.url {
            try? content.write(to: url, atomically: true, encoding: .utf8)
            setStatus(L10n.shared.statusFileExported(url.lastPathComponent))
        }
    }

    func importGboardTsv() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.plainText, .tabSeparatedText]
        if panel.runModal() == .OK, let url = panel.url,
           let content = try? String(contentsOf: url, encoding: .utf8) {
            let count = bridge.importGboardTsv(content)
            LlimeIPC.notifyExternalStateDidChange()
            setStatus(L10n.shared.statusGboardImported(count))
        }
    }
}

private enum PreferencesSection: String, CaseIterable, Identifiable {
    case general
    case learning
    case shortcuts
    case themes
    case plugins
    case vocab

    var id: String { rawValue }

    var titleKey: L10nKey {
        switch self {
        case .general: return .sectionGeneral
        case .learning: return .sectionLearning
        case .shortcuts: return .sectionShortcuts
        case .themes: return .sectionThemes
        case .plugins: return .sectionPlugins
        case .vocab: return .sectionVocab
        }
    }

    var systemImage: String {
        switch self {
        case .general: return "keyboard"
        case .learning: return "character.book.closed"
        case .shortcuts: return "command"
        case .themes: return "paintbrush"
        case .plugins: return "puzzlepiece.extension"
        case .vocab: return "star.square.on.square"
        }
    }
}

struct PreferencesRootView: View {
    @StateObject private var store = PreferencesStore()
    @ObservedObject private var l10n = L10n.shared
    @State private var selectedSection: PreferencesSection = .general
    @State private var editingDraft: ThemeDefinitionDTO?
    @State private var pendingDeleteTheme: ThemeDefinitionDTO?

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                // Native macOS Settings-style left sidebar
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(PreferencesSection.allCases) { section in
                        let isSelected = (selectedSection == section)
                        Button {
                            selectedSection = section
                        } label: {
                            HStack(spacing: 8) {
                                Image(systemName: section.systemImage)
                                    .font(.system(size: 13, weight: .medium))
                                    .frame(width: 18)
                                    .foregroundColor(isSelected ? .white : .accentColor)
                                Text(l10n.t(section.titleKey))
                                    .font(.system(size: 13, weight: isSelected ? .semibold : .regular))
                                    .foregroundColor(isSelected ? .white : .primary)
                                Spacer()
                                if section == .general && store.availableUpdate != nil {
                                    Circle()
                                        .fill(isSelected ? Color.white : Color.accentColor)
                                        .frame(width: 7, height: 7)
                                }
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 7)
                            .background(
                                RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .fill(isSelected ? Color.accentColor : Color.clear)
                            )
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                    Spacer()
                }
                .padding(.top, 14)
                .padding(.bottom, 12)
                .padding(.horizontal, 10)
                .frame(width: 184)
                .background(Color(NSColor.controlBackgroundColor).opacity(0.6))

                Divider()

                VStack(spacing: 0) {
                    // Always-visible update banner whenever a newer GitHub Release exists,
                    // even if the user selected "Don't Ask Again" for popups.
                    if let update = store.availableUpdate {
                        HStack(spacing: 10) {
                            Image(systemName: "arrow.down.circle.fill")
                                .foregroundColor(.accentColor)
                            VStack(alignment: .leading, spacing: 1) {
                                Text(l10n.updateAvailableSummary(latest: update.version, current: UpdateChecker.currentAppVersion))
                                    .font(.system(size: 12.5, weight: .semibold))
                            }
                            Spacer()
                            Button(l10n.t(.btnViewReleaseNotes)) {
                                UpdatePromptWindowController.shared.showUpdatePrompt(release: update)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)

                            Button(l10n.t(.btnDownloadUpdate)) {
                                UpdateChecker.openDownload(for: update)
                            }
                            .buttonStyle(.borderedProminent)
                            .controlSize(.small)
                        }
                        .padding(.horizontal, 16)
                        .padding(.vertical, 9)
                        .background(Color.accentColor.opacity(0.10))
                        Divider()
                    }

                    Group {
                        switch selectedSection {
                        case .general: generalTab.padding(.top, 8)
                        case .learning: learningTab.padding(.top, 8)
                        case .shortcuts: shortcutsTab.padding(.top, 8)
                        case .themes: themesTab.padding(.horizontal, 16).padding(.vertical, 16)
                        case .plugins: pluginsTab.padding(.horizontal, 16).padding(.vertical, 16)
                        case .vocab: vocabTab.padding(.horizontal, 16).padding(.vertical, 16)
                        }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .clipped()
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            Divider()

            HStack(spacing: 6) {
                if !store.statusMessage.isEmpty {
                    Image(systemName: store.statusIsError ? "exclamationmark.triangle.fill" : "checkmark.circle.fill")
                        .foregroundColor(store.statusIsError ? .orange : .green)
                    Text(store.statusMessage)
                        .font(.caption)
                        .lineLimit(1)
                        .truncationMode(.tail)
                } else {
                    Text(l10n.t(.footerAutoSaved))
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
                Spacer()
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 9)
            .frame(maxWidth: .infinity)
            .background(Color(NSColor.windowBackgroundColor))
            .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onAppear { store.reloadAll() }
        .onReceive(NotificationCenter.default.publisher(for: .llimeConfigDidChange)) { _ in
            store.reloadAll()
        }
        .sheet(item: $editingDraft) { draft in
            ThemeEditorSheet(initialTheme: draft) { savedTheme, applyNow in
                if store.saveCustomTheme(savedTheme, applyNow: applyNow) {
                    editingDraft = nil
                }
            } onCancel: {
                editingDraft = nil
            }
        }
        .alert(l10n.t(.alertDeleteThemeTitle), isPresented: Binding(
            get: { pendingDeleteTheme != nil },
            set: { if !$0 { pendingDeleteTheme = nil } }
        )) {
            Button(l10n.t(.cancel), role: .cancel) { pendingDeleteTheme = nil }
            Button(l10n.t(.delete), role: .destructive) {
                if let target = pendingDeleteTheme {
                    store.deleteTheme(id: target.id)
                }
                pendingDeleteTheme = nil
            }
        } message: {
            if let target = pendingDeleteTheme {
                Text(l10n.alertDeleteThemeMessage(name: target.meta.name, id: target.id))
            }
        }
    }

    private var generalTab: some View {
        Form {
            Section(l10n.t(.secInterfaceLanguage)) {
                Picker(l10n.t(.labelInterfaceLanguage), selection: Binding(
                    get: { store.config.ui_language },
                    set: { store.updateUiLanguage($0) }
                )) {
                    Text(l10n.t(.langFollowSystem)).tag("system")
                    Text("简体中文").tag("zh-Hans")
                    Text("English").tag("en")
                    Text("日本語").tag("ja")
                }
            }

            Section(l10n.t(.secPinyin)) {
                Toggle(l10n.t(.toggleEnableEnglishMode), isOn: $store.config.enable_english_mode)
                    .onChange(of: store.config.enable_english_mode) { enabled in
                        if !enabled {
                            store.config.input_mode = "chinese"
                        }
                        store.saveConfig()
                    }

                Text(l10n.t(.hintEnableEnglishMode))
                    .font(.caption)
                    .foregroundColor(.secondary)

                Picker(l10n.t(.labelPinyinScheme), selection: $store.config.pinyin_scheme) {
                    Text(l10n.t(.schemeFullPinyin)).tag("full_pinyin")
                    Text(l10n.t(.schemeXiaohe)).tag("xiaohe")
                    Text(l10n.t(.schemeMicrosoft)).tag("microsoft")
                    Text(l10n.t(.schemeZiranma)).tag("ziranma")
                    Text(l10n.t(.schemeSogou)).tag("sogou")
                    Text(l10n.t(.schemeZhinengAbc)).tag("zhineng_abc")
                }
                .onChange(of: store.config.pinyin_scheme) { _ in store.saveConfig() }

                Toggle(l10n.t(.toggleJianpin), isOn: $store.config.jianpin_enabled)
                    .onChange(of: store.config.jianpin_enabled) { _ in store.saveConfig() }
            }

            Section(l10n.t(.secAppearance)) {
                Picker(l10n.t(.labelCandidateLayout), selection: $store.config.candidate_orientation) {
                    Text(l10n.t(.layoutHorizontal)).tag("horizontal")
                    Text(l10n.t(.layoutVertical)).tag("vertical")
                }
                .onChange(of: store.config.candidate_orientation) { _ in store.saveConfig() }

                Picker(l10n.t(.labelCandidatesPerPage), selection: $store.config.candidates_per_page) {
                    ForEach(3...9, id: \.self) { count in
                        Text("\(count)").tag(count)
                    }
                }
                .onChange(of: store.config.candidates_per_page) { _ in store.saveConfig() }

                Toggle(l10n.t(.toggleExpandableGrid), isOn: $store.config.expandable_candidates_enabled)
                    .onChange(of: store.config.expandable_candidates_enabled) { _ in store.saveConfig() }

                Text(l10n.t(.hintExpandCandidates))
                    .font(.caption)
                    .foregroundColor(.secondary)
            }

            Section(l10n.t(.secPunctuation)) {
                Toggle(l10n.t(.toggleFullWidthPunct), isOn: $store.config.chinese_full_width_punctuation)
                    .onChange(of: store.config.chinese_full_width_punctuation) { _ in store.saveConfig() }

                Toggle(l10n.t(.toggleAutoPair), isOn: $store.config.auto_pair_enabled)
                    .onChange(of: store.config.auto_pair_enabled) { _ in store.saveConfig() }
            }

            Section(l10n.t(.secNetwork)) {
                Toggle(l10n.t(.toggleNetwork), isOn: $store.config.network_enabled)
                    .onChange(of: store.config.network_enabled) { _ in store.saveConfig() }
            }

            Section(l10n.t(.secClipboard)) {
                Toggle(l10n.t(.toggleClipboardHistory), isOn: $store.config.clipboard_history_enabled)
                    .onChange(of: store.config.clipboard_history_enabled) { _ in store.saveConfig() }

                Picker(l10n.t(.labelClipboardMaxItems), selection: $store.config.clipboard_max_items) {
                    Text("25").tag(25)
                    Text("50").tag(50)
                    Text("100").tag(100)
                    Text("200").tag(200)
                }
                .onChange(of: store.config.clipboard_max_items) { _ in store.saveConfig() }

                Button(l10n.t(.btnClearClipboardHistory), role: .destructive) {
                    _ = LlimeBridge.shared.clearClipboard(includePinned: true)
                    LlimeIPC.notifyExternalStateDidChange()
                    store.statusMessage = l10n.t(.statusClipboardCleared)
                }
            }

            Section(l10n.t(.secFuzzyPinyin)) {
                Toggle(l10n.t(.toggleFuzzyPinyin), isOn: $store.config.fuzzy_pinyin.enabled)
                    .onChange(of: store.config.fuzzy_pinyin.enabled) { _ in store.saveConfig() }
                if store.config.fuzzy_pinyin.enabled {
                    HStack(spacing: 16) {
                        Toggle("z ↔ zh", isOn: $store.config.fuzzy_pinyin.z_zh)
                        Toggle("c ↔ ch", isOn: $store.config.fuzzy_pinyin.c_ch)
                        Toggle("s ↔ sh", isOn: $store.config.fuzzy_pinyin.s_sh)
                        Toggle("l ↔ n", isOn: $store.config.fuzzy_pinyin.l_n)
                    }
                    HStack(spacing: 16) {
                        Toggle("an ↔ ang", isOn: $store.config.fuzzy_pinyin.an_ang)
                        Toggle("en ↔ eng", isOn: $store.config.fuzzy_pinyin.en_eng)
                        Toggle("in ↔ ing", isOn: $store.config.fuzzy_pinyin.in_ing)
                        Toggle("f ↔ h", isOn: $store.config.fuzzy_pinyin.f_h)
                    }
                    Button(l10n.t(.btnSaveFuzzy)) { store.saveConfig() }
                }
            }

            Section(l10n.t(.secUpdates)) {
                HStack {
                    Text(l10n.t(.labelCurrentVersion))
                    Spacer()
                    Text("v\(UpdateChecker.currentAppVersion)")
                        .font(.system(.body, design: .monospaced))
                        .foregroundColor(.secondary)
                    if let update = store.availableUpdate {
                        Text("\(l10n.t(.updateBannerTitle)) v\(update.version)")
                            .font(.caption.weight(.semibold))
                            .foregroundColor(.white)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 2)
                            .background(Color.accentColor)
                            .cornerRadius(5)
                    }
                }

                if let update = store.availableUpdate {
                    VStack(alignment: .leading, spacing: 8) {
                        HStack(spacing: 8) {
                            Text(update.title)
                                .font(.subheadline.weight(.semibold))
                            if !update.publishedAt.isEmpty {
                                Text(update.publishedAt)
                                    .font(.caption)
                                    .foregroundColor(.secondary)
                            }
                            Spacer()
                        }

                        if !update.notes.isEmpty {
                            ScrollView {
                                ReleaseNotesMarkdownView(
                                    markdown: update.notes,
                                    skipLeadingTitle: update.version
                                )
                                .padding(8)
                            }
                            .frame(maxHeight: 150)
                            .background(Color(NSColor.textBackgroundColor).opacity(0.8))
                            .cornerRadius(6)
                        }

                        HStack(spacing: 8) {
                            Button(l10n.t(.btnDownloadUpdate)) {
                                UpdateChecker.openDownload(for: update)
                            }
                            .buttonStyle(.borderedProminent)
                            .controlSize(.small)

                            Button(l10n.t(.btnViewReleaseNotes)) {
                                UpdateChecker.openReleasePage(for: update)
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                        }
                    }
                    .padding(10)
                    .background(Color.accentColor.opacity(0.07))
                    .cornerRadius(8)
                }

                Toggle(l10n.t(.toggleAutoCheckUpdates), isOn: $store.config.auto_check_updates)
                    .onChange(of: store.config.auto_check_updates) { _ in store.saveConfig() }

                Toggle(
                    l10n.t(.toggleUpdatePopups),
                    isOn: Binding(
                        get: { !store.config.update_suppress_popups },
                        set: { newVal in
                            store.config.update_suppress_popups = !newVal
                            store.saveConfig()
                        }
                    )
                )

                Text(l10n.t(.hintUpdateAlwaysInSettings))
                    .font(.caption)
                    .foregroundColor(.secondary)

                HStack(spacing: 10) {
                    Button(store.isCheckingUpdate ? l10n.t(.btnCheckingUpdates) : l10n.t(.btnCheckUpdatesNow)) {
                        store.checkForUpdates(forceNetwork: true)
                    }
                    .disabled(store.isCheckingUpdate)

                    if store.isCheckingUpdate {
                        ProgressView()
                            .controlSize(.small)
                    } else if !store.updateStatusText.isEmpty {
                        Text(store.updateStatusText)
                            .font(.caption)
                            .foregroundColor(store.updateStatusIsError ? .orange : .secondary)
                    }
                }
            }
        }
        .formStyle(.grouped)
    }

    private var learningTab: some View {
        Form {
            Section(l10n.t(.secTranslation)) {
                Picker(l10n.t(.labelZhTargetLang), selection: $store.config.learning_target_lang) {
                    Text(l10n.t(.langEn)).tag("en")
                    Text(l10n.t(.langJa)).tag("ja")
                    Text(l10n.t(.langKo)).tag("ko")
                    Text(l10n.t(.langFr)).tag("fr")
                    Text(l10n.t(.langDe)).tag("de")
                    Text(l10n.t(.langEs)).tag("es")
                    Text(l10n.t(.langRu)).tag("ru")
                    Text(l10n.t(.langOff)).tag("none")
                }
                .onChange(of: store.config.learning_target_lang) { _ in store.saveConfig() }

                Picker(l10n.t(.labelEnTargetLang), selection: $store.config.english_target_lang) {
                    Text(l10n.t(.langZhHans)).tag("zh-CN")
                    Text(l10n.t(.langZhHant)).tag("zh-TW")
                    Text(l10n.t(.langJa)).tag("ja")
                    Text(l10n.t(.langKo)).tag("ko")
                    Text(l10n.t(.langFr)).tag("fr")
                    Text(l10n.t(.langDe)).tag("de")
                    Text(l10n.t(.langEs)).tag("es")
                    Text(l10n.t(.langRu)).tag("ru")
                    Text(l10n.t(.langOff)).tag("none")
                }
                .disabled(!store.config.enable_english_mode)
                .onChange(of: store.config.english_target_lang) { _ in store.saveConfig() }

                Toggle(l10n.t(.toggleEnglishCandidates), isOn: $store.config.enable_english_candidates)
                    .disabled(!store.config.enable_english_mode)
                    .onChange(of: store.config.enable_english_candidates) { _ in store.saveConfig() }

                Picker(l10n.t(.labelTranslationMode), selection: $store.config.translation_mode) {
                    Text(l10n.t(.modeTraditional)).tag("traditional")
                    Text(l10n.t(.modeAi)).tag("ai")
                }
                .onChange(of: store.config.translation_mode) { _ in store.saveConfig() }
            }

            Section(l10n.t(.secBergamotOffline)) {
                Toggle(l10n.t(.toggleBergamotOffline), isOn: $store.config.enable_bergamot_offline)
                    .onChange(of: store.config.enable_bergamot_offline) { _ in store.saveConfig() }

                if store.bergamotDownloading {
                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text("\(l10n.t(.bergamotDownloadingPrefix))\(store.bergamotDownloadDetail)")
                                .font(.caption)
                                .foregroundColor(.secondary)
                            Spacer()
                            Text("\(Int(store.bergamotDownloadProgress * 100))%")
                                .font(.caption.monospacedDigit())
                                .foregroundColor(.secondary)
                        }
                        ProgressView(value: store.bergamotDownloadProgress)
                    }
                } else {
                    HStack {
                        if store.bergamotStatus.hasAnyModel {
                            Label(
                                "\(l10n.t(.bergamotInstalledPrefix))\(store.bergamotStatus.installedPairs.joined(separator: ", ")) (\(store.bergamotStatus.diskSizeMBString))",
                                systemImage: "checkmark.seal.fill"
                            )
                            .foregroundColor(.green)
                        } else {
                            Label(l10n.t(.bergamotNotInstalled), systemImage: "arrow.down.circle")
                                .foregroundColor(.orange)
                        }
                        Spacer()
                        if store.bergamotStatus.hasAnyModel {
                            Button(l10n.t(.btnDeleteBergamotModels), role: .destructive) {
                                store.deleteBergamotModels()
                            }
                        }
                    }

                    if !store.bergamotStatus.hasZhEnBidirectional {
                        Button(l10n.t(.btnDownloadBergamotZhEn)) {
                            store.downloadBergamotZhEn()
                        }
                        .buttonStyle(.borderedProminent)
                    }
                }

                Text(l10n.t(.bergamotDesc))
                    .font(.caption)
                    .foregroundColor(.secondary)
            }

            Section(l10n.t(.secAppleOffline)) {
                HStack {
                    switch store.appleTranslationStatus {
                    case .installed:
                        Label(l10n.t(.applePackInstalled), systemImage: "checkmark.seal.fill")
                            .foregroundColor(.green)
                    case .supported:
                        Label(l10n.t(.applePackAvailable), systemImage: "arrow.down.circle")
                            .foregroundColor(.orange)
                    case .unsupported:
                        Label(l10n.t(.applePackUnsupported), systemImage: "info.circle")
                            .foregroundColor(.secondary)
                    }
                    Spacer()
                    Button(l10n.t(.btnRefreshStatus)) { store.reloadAll() }
                }
                if store.appleTranslationStatus == .supported {
                    AppleTranslationDownloadButton {
                        store.reloadAll()
                    }
                }
            }

            Section(l10n.t(.secLearningFeatures)) {
                Toggle(l10n.t(.toggleBilingualInput), isOn: $store.config.enable_bilingual_input)
                    .onChange(of: store.config.enable_bilingual_input) { _ in store.saveConfig() }

                Toggle(l10n.t(.toggleAuxLearningCard), isOn: $store.config.enable_aux_learning_info)
                    .onChange(of: store.config.enable_aux_learning_info) { _ in store.saveConfig() }

                Toggle(l10n.t(.toggleAutoVocab), isOn: $store.config.enable_vocab_book)
                    .onChange(of: store.config.enable_vocab_book) { _ in store.saveConfig() }

                Toggle(l10n.t(.toggleAiPolish), isOn: $store.config.enable_ai_polish_grammar)
                    .onChange(of: store.config.enable_ai_polish_grammar) { _ in store.saveConfig() }
            }
        }
        .formStyle(.grouped)
    }

    private var shortcutsTab: some View {
        Form {
            Section(l10n.t(.secShortcuts)) {
                TextField(l10n.t(.shortcutSwitchLanguage), text: $store.config.shortcuts.switch_language)
                    .disabled(!store.config.enable_english_mode)
                if !store.config.enable_english_mode {
                    Text(l10n.t(.hintSwitchShortcutDisabled))
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
                TextField(l10n.t(.shortcutToggleTarget), text: $store.config.shortcuts.toggle_target_language)
                TextField(l10n.t(.shortcutToggleVocab), text: $store.config.shortcuts.toggle_vocab_bookmark)
                TextField(l10n.t(.shortcutToggleTranslationMode), text: $store.config.shortcuts.toggle_translation_mode)
                TextField(l10n.t(.shortcutToggleExpand), text: $store.config.shortcuts.toggle_expand_candidates)
                TextField(l10n.t(.shortcutTogglePunctuation), text: $store.config.shortcuts.toggle_punctuation)
                TextField(l10n.t(.shortcutOpenClipboard), text: $store.config.shortcuts.open_clipboard)
            }
            HStack {
                Button(l10n.t(.btnApplyShortcuts)) { store.saveConfig() }
                    .buttonStyle(.borderedProminent)
                Button(l10n.t(.btnResetShortcuts)) {
                    store.config.shortcuts = ShortcutConfigDTO(
                        switch_language: "Shift",
                        toggle_target_language: "Tab",
                        toggle_vocab_bookmark: "Shift+Tab",
                        toggle_translation_mode: "Ctrl+T",
                        toggle_expand_candidates: "`",
                        toggle_punctuation: "Ctrl+.",
                        open_clipboard: "Ctrl+Shift+V"
                    )
                    store.saveConfig()
                }
            }
            .padding(.top, 8)
        }
        .formStyle(.grouped)
    }

    private var themesTab: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(l10n.t(.themesTitle))
                        .font(.headline)
                    Text("\(l10n.t(.themesDirPrefix))\(store.themesDir)")
                        .font(.caption2)
                        .foregroundColor(.secondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                Spacer()
                Button {
                    editingDraft = makeNewThemeDraft(from: store.themes.first(where: { $0.id == store.config.active_theme_id }) ?? store.themes.first)
                } label: {
                    Label(l10n.t(.btnNewTheme), systemImage: "plus")
                }
                .buttonStyle(.borderedProminent)

                Button {
                    store.importThemeFromPanel()
                } label: {
                    Label(l10n.t(.btnImportTheme), systemImage: "archivebox.fill")
                }
                .help(l10n.t(.helpImportTheme))

                Button {
                    store.reloadThemesFromDisk()
                } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .help(l10n.t(.helpReloadThemes))

                Button {
                    store.openThemesFolder()
                } label: {
                    Image(systemName: "folder")
                }
                .help(l10n.t(.helpOpenThemesDir))
            }

            List(store.themes) { theme in
                HStack(spacing: 12) {
                    ThemeMiniPreviewCard(theme: theme)

                    VStack(alignment: .leading, spacing: 4) {
                        HStack(spacing: 6) {
                            Text(theme.meta.name).font(.headline)
                            Text(theme.meta.is_builtin ? l10n.t(.badgeBuiltin) : l10n.t(.badgeCustom))
                                .font(.caption2)
                                .padding(.horizontal, 5)
                                .padding(.vertical, 1)
                                .background(
                                    RoundedRectangle(cornerRadius: 4)
                                        .fill(theme.meta.is_builtin ? Color.secondary.opacity(0.16) : Color.accentColor.opacity(0.16))
                                )
                                .foregroundColor(theme.meta.is_builtin ? .secondary : .accentColor)
                            if !theme.decorations.isEmpty {
                                Text(l10n.t(.badgeStickers))
                                    .font(.caption2)
                                    .padding(.horizontal, 5)
                                    .padding(.vertical, 1)
                                    .background(RoundedRectangle(cornerRadius: 4).fill(Color.pink.opacity(0.16)))
                                    .foregroundColor(.pink)
                            }
                        }
                        if !theme.meta.description.isEmpty {
                            Text(theme.meta.description)
                                .font(.caption)
                                .foregroundColor(.secondary)
                                .lineLimit(2)
                        }
                        Text("\(theme.id) · v\(theme.meta.version) · \(theme.meta.author)")
                            .font(.caption2)
                            .foregroundColor(.secondary)
                    }

                    Spacer()

                    HStack(spacing: 6) {
                        if store.config.active_theme_id == theme.id {
                            Label(l10n.t(.labelActiveTheme), systemImage: "checkmark.circle.fill")
                                .font(.subheadline.weight(.medium))
                                .foregroundColor(.green)
                        } else {
                            Button(l10n.t(.apply)) {
                                store.applyTheme(id: theme.id)
                            }
                            .buttonStyle(.borderedProminent)
                        }

                        Button(theme.meta.is_builtin ? l10n.t(.duplicate) : l10n.t(.edit)) {
                            editingDraft = makeEditableDraft(from: theme)
                        }

                        Button {
                            store.exportThemeArchive(id: theme.id)
                        } label: {
                            Image(systemName: "square.and.arrow.up")
                        }
                        .help(l10n.t(.helpExportTheme))

                        if !theme.meta.is_builtin {
                            Button(role: .destructive) {
                                pendingDeleteTheme = theme
                            } label: {
                                Image(systemName: "trash")
                            }
                            .help(l10n.t(.helpDeleteTheme))
                        }
                    }
                }
                .padding(.vertical, 6)
            }
        }
    }

    private func makeNewThemeDraft(from base: ThemeDefinitionDTO?) -> ThemeDefinitionDTO {
        let suffix = Int(Date().timeIntervalSince1970) % 10000
        if var copy = base {
            copy.meta = ThemeMetaDTO(
                id: "my-theme-\(suffix)",
                name: "\(l10n.t(.defaultCustomThemeName)) \(suffix)",
                author: NSFullUserName().isEmpty ? "User" : NSFullUserName(),
                version: "1.0.0",
                description: l10n.t(.defaultCustomThemeDesc),
                is_builtin: false,
                source_path: nil
            )
            return copy
        }
        return store.themes.first!
    }

    private func makeEditableDraft(from theme: ThemeDefinitionDTO) -> ThemeDefinitionDTO {
        var copy = theme
        if theme.meta.is_builtin {
            let suffix = Int(Date().timeIntervalSince1970) % 1000
            copy.meta.id = "\(theme.id)-custom-\(suffix)"
            copy.meta.name = "\(theme.meta.name) \(l10n.t(.themeCopySuffix))"
            copy.meta.is_builtin = false
            copy.meta.source_path = nil
        }
        return copy
    }

    private var pluginsTab: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(l10n.t(.pluginsTitle))
                .font(.headline)

            List(store.plugins) { plugin in
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(plugin.name).font(.headline)
                            Text("\(plugin.kind == "ai" ? l10n.t(.modeAi) : l10n.t(.modeTraditional)) · \(plugin.requires_network ? l10n.t(.labelNetworkRequired) : l10n.t(.labelOfflineLocal))")
                                .font(.caption).foregroundColor(.secondary)
                        }
                        Spacer()
                        Toggle("", isOn: Binding(
                            get: { plugin.enabled },
                            set: { store.togglePlugin(id: plugin.id, enabled: $0) }
                        ))
                        .labelsHidden()
                    }
                    if plugin.kind == "ai" && !plugin.is_local_loopback {
                        HStack {
                            SecureField(l10n.t(.placeholderApiKey), text: Binding(
                                get: { store.apiKeyDrafts[plugin.id] ?? "" },
                                set: { store.apiKeyDrafts[plugin.id] = $0 }
                            ))
                            Button(l10n.t(.btnSaveApiKey)) { store.savePluginApiKey(pluginId: plugin.id) }
                        }
                    }
                }
                .padding(.vertical, 4)
            }
        }
    }

    private var vocabTab: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(l10n.vocabTitle(store.vocab.count)).font(.headline)
                Spacer()
                Button(l10n.t(.refresh)) { store.reloadAll() }
                Button(l10n.t(.btnExportAnki)) {
                    store.exportFile(content: LlimeBridge.shared.exportVocabAnki(), defaultName: "keyling_vocab_anki.tsv")
                }
                Button(l10n.t(.btnExportCsv)) {
                    store.exportFile(content: LlimeBridge.shared.exportVocabCsv(), defaultName: "keyling_vocab.csv")
                }
            }

            List(store.vocab) { entry in
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(spacing: 8) {
                            Text(entry.source_word).font(.headline)
                            Text("→ \(entry.target_word)").font(.headline).foregroundColor(.accentColor)
                            if !entry.ipa.isEmpty {
                                Text(entry.ipa).font(.system(.caption, design: .monospaced)).foregroundColor(.secondary)
                            }
                        }
                        if !entry.meaning.isEmpty {
                            Text("\(entry.pos) \(entry.meaning)").font(.caption).foregroundColor(.secondary)
                        }
                    }
                    Spacer()
                }
            }

            Divider()

            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text(l10n.t(.secDictSync))
                        .font(.subheadline.bold())
                    Spacer()
                    Button(l10n.t(.btnSyncNow)) { store.triggerDictSync() }
                }
                if let stats = store.dictStats {
                    Text(l10n.dictStatsLine(lexicon: stats.lexicon_entries, bilingual: stats.bilingual_entries))
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
                HStack(spacing: 16) {
                    Toggle(l10n.t(.toggleAutoSync), isOn: $store.config.dict_auto_sync_enabled)
                        .onChange(of: store.config.dict_auto_sync_enabled) { _ in store.saveConfig() }
                    Picker(l10n.t(.labelSyncInterval), selection: $store.config.dict_sync_interval_hours) {
                        Text(l10n.t(.interval24h)).tag(UInt64(24))
                        Text(l10n.t(.interval7d)).tag(UInt64(168))
                        Text(l10n.t(.interval30d)).tag(UInt64(720))
                    }
                    .frame(width: 200)
                    .onChange(of: store.config.dict_sync_interval_hours) { _ in store.saveConfig() }
                }
            }

            Divider()

            HStack {
                Text(l10n.t(.labelGboardDict)).font(.subheadline)
                Spacer()
                Button(l10n.t(.btnImportGboard)) { store.importGboardTsv() }
                Button(l10n.t(.btnExportGboard)) {
                    store.exportFile(content: LlimeBridge.shared.exportGboardTsv(), defaultName: "gboard_personal_dict.tsv")
                }
            }
        }
    }
}

/// Native SwiftUI helper that triggers macOS's official offline neural translation pack download sheet.
struct AppleTranslationDownloadButton: View {
    let onCompleted: () -> Void

    var body: some View {
        #if canImport(Translation)
        if #available(macOS 15.0, *) {
            AppleTranslationDownloadButtonMac15(onCompleted: onCompleted)
        } else {
            EmptyView()
        }
        #else
        EmptyView()
        #endif
    }
}

#if canImport(Translation)
@available(macOS 15.0, *)
private struct AppleTranslationDownloadButtonMac15: View {
    let onCompleted: () -> Void
    @ObservedObject private var l10n = L10n.shared
    @State private var config: TranslationSession.Configuration?

    var body: some View {
        Button(l10n.t(.btnDownloadApplePack)) {
            config = TranslationSession.Configuration(
                source: Locale.Language(identifier: "zh-Hans"),
                target: Locale.Language(identifier: "en")
            )
        }
        .buttonStyle(.borderedProminent)
        .translationTask(config) { session in
            do {
                try await session.prepareTranslation()
            } catch {}
            DispatchQueue.main.async {
                config = nil
                onCompleted()
            }
        }
    }
}
#endif

// MARK: - Live Mini Preview Card for Theme List & Editor

private struct ThemeMiniPreviewCard: View {
    let theme: ThemeDefinitionDTO
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let palette = (colorScheme == .dark) ? theme.tokens.dark : theme.tokens.light
        let radius = min(14, max(4, theme.layout.corner_radius * 0.6))

        let card = VStack(alignment: .leading, spacing: 3) {
            Text("ni hao")
                .font(.system(size: 8.5, weight: .medium))
                .foregroundColor(Color(hex: palette.text_secondary))
            HStack(spacing: 4) {
                Text("1. 你好")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundColor(Color(hex: palette.highlight_text))
                    .padding(.horizontal, 4)
                    .padding(.vertical, 1)
                    .background(RoundedRectangle(cornerRadius: 3).fill(Color(hex: palette.highlight_bg)))
                Text("2. 拟好")
                    .font(.system(size: 10))
                    .foregroundColor(Color(hex: palette.text_primary))
            }
            HStack(spacing: 3) {
                Text("EN")
                    .font(.system(size: 7.5, weight: .bold))
                    .foregroundColor(Color(hex: palette.target_badge_text))
                    .padding(.horizontal, 3)
                    .padding(.vertical, 0.5)
                    .background(RoundedRectangle(cornerRadius: 2).fill(Color(hex: palette.target_badge_bg)))
                Text("hello")
                    .font(.system(size: 8.5))
                    .foregroundColor(Color(hex: palette.text_primary))
            }
        }
        .padding(6)
        .frame(width: 118, height: 58, alignment: .leading)
        .background(
            ZStack {
                if let grads = palette.background_gradient, grads.count >= 2 {
                    LinearGradient(colors: grads.map { Color(hex: $0) }, startPoint: .topLeading, endPoint: .bottomTrailing)
                } else {
                    Color(hex: palette.background)
                }
                if let bgImgPath = palette.background_image,
                   let nsImg = ThemeImageCache.shared.image(named: bgImgPath, baseDir: theme.base_dir) {
                    Image(nsImage: nsImg)
                        .resizable()
                        .aspectRatio(contentMode: .fill)
                        .opacity(palette.background_image_opacity)
                }
            }
        )
        .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: radius, style: .continuous)
                .stroke(Color(hex: palette.border), lineWidth: max(1, theme.layout.border_width * 0.7))
        )

        card
            .overlay(alignment: .topLeading) { miniCornerOverlay(["top_left"]) }
            .overlay(alignment: .topTrailing) { miniCornerOverlay(["top_right"]) }
            .overlay(alignment: .bottomLeading) { miniCornerOverlay(["bottom_left"]) }
            .overlay(alignment: .bottomTrailing) { miniCornerOverlay(["bottom_right", "right"]) }
            .padding(6)
    }

    @ViewBuilder
    private func miniCornerOverlay(_ anchors: [String]) -> some View {
        let matched = theme.decorations.filter { anchors.contains($0.anchor) }
        if !matched.isEmpty {
            ZStack {
                ForEach(matched) { dec in
                    if let img = ThemeImageCache.shared.image(named: dec.image, baseDir: theme.base_dir) {
                        Image(nsImage: img)
                            .resizable()
                            .aspectRatio(contentMode: .fit)
                            .frame(
                                width: min(32, max(10, dec.width * 0.42)),
                                height: min(34, max(10, dec.height * 0.42))
                            )
                            .opacity(dec.opacity)
                            .offset(x: dec.offset_x * 0.35, y: dec.offset_y * 0.35)
                    }
                }
            }
            .allowsHitTesting(false)
        }
    }
}

// MARK: - Interactive Theme Creator / Editor Sheet

private enum StickerCorner: String, CaseIterable, Identifiable {
    case topLeft = "top_left"
    case topRight = "top_right"
    case bottomLeft = "bottom_left"
    case bottomRight = "bottom_right"

    var id: String { rawValue }

    var labelKey: L10nKey {
        switch self {
        case .topLeft: return .cornerTopLeft
        case .topRight: return .cornerTopRight
        case .bottomLeft: return .cornerBottomLeft
        case .bottomRight: return .cornerBottomRight
        }
    }

    var defaultOffset: (Double, Double) {
        switch self {
        case .topLeft: return (-12, -20)
        case .topRight: return (14, -22)
        case .bottomLeft: return (-8, 8)
        case .bottomRight: return (12, 10)
        }
    }

    var defaultSize: (Double, Double) {
        switch self {
        case .topLeft, .topRight: return (52, 68)
        case .bottomLeft, .bottomRight: return (26, 26)
        }
    }
}

private struct ThemeEditorSheet: View {
    @ObservedObject private var l10n = L10n.shared
    @State private var draft: ThemeDefinitionDTO
    @State private var editingDarkMode = false
    @State private var useGradient = false
    @State private var gradEndColor = Color(hex: "#FFE4EC")
    @State private var selectedCorner: StickerCorner = .topRight

    let onSave: (ThemeDefinitionDTO, Bool) -> Void
    let onCancel: () -> Void

    init(
        initialTheme: ThemeDefinitionDTO,
        onSave: @escaping (ThemeDefinitionDTO, Bool) -> Void,
        onCancel: @escaping () -> Void
    ) {
        _draft = State(initialValue: initialTheme)
        let hasGrad = (initialTheme.tokens.light.background_gradient?.count ?? 0) >= 2
        _useGradient = State(initialValue: hasGrad)
        if let lastHex = initialTheme.tokens.light.background_gradient?.last {
            _gradEndColor = State(initialValue: Color(hex: lastHex))
        }
        if let firstAnchor = initialTheme.decorations.first?.anchor,
           let corner = StickerCorner(rawValue: firstAnchor == "right" ? "bottom_right" : firstAnchor) {
            _selectedCorner = State(initialValue: corner)
        }
        self.onSave = onSave
        self.onCancel = onCancel
    }

    private func decorationIndex(for corner: StickerCorner) -> Int? {
        draft.decorations.firstIndex {
            $0.anchor == corner.rawValue || (corner == .bottomRight && $0.anchor == "right")
        }
    }

    private func cornerBinding<T>(_ corner: StickerCorner, _ keyPath: WritableKeyPath<ThemeDecorationDTO, T>, fallback: T) -> Binding<T> {
        Binding(
            get: {
                guard let idx = decorationIndex(for: corner) else { return fallback }
                return draft.decorations[idx][keyPath: keyPath]
            },
            set: { newVal in
                guard let idx = decorationIndex(for: corner) else { return }
                draft.decorations[idx][keyPath: keyPath] = newVal
            }
        )
    }

    private var currentPalette: ColorPaletteDTO {
        editingDarkMode ? draft.tokens.dark : draft.tokens.light
    }

    private func bgImageOpacityBinding() -> Binding<Double> {
        Binding(
            get: { currentPalette.background_image_opacity },
            set: { val in
                if editingDarkMode {
                    draft.tokens.dark.background_image_opacity = val
                } else {
                    draft.tokens.light.background_image_opacity = val
                }
            }
        )
    }

    private func pickBackgroundImage(applyToBothModes: Bool) {
        let panel = NSOpenPanel()
        panel.title = l10n.t(.panelPickBgTitle)
        panel.allowedContentTypes = [.png, .jpeg, .webP, .svg]
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        if panel.runModal() == .OK, let url = panel.url {
            if applyToBothModes {
                draft.tokens.light.background_image = url.path
                draft.tokens.dark.background_image = url.path
            } else if editingDarkMode {
                draft.tokens.dark.background_image = url.path
            } else {
                draft.tokens.light.background_image = url.path
            }
        }
    }

    private func paletteBinding(_ keyPath: WritableKeyPath<ColorPaletteDTO, String>) -> Binding<Color> {
        Binding(
            get: {
                let pal = editingDarkMode ? draft.tokens.dark : draft.tokens.light
                return Color(hex: pal[keyPath: keyPath])
            },
            set: { newColor in
                let hex = newColor.toHexRGBA()
                if editingDarkMode {
                    draft.tokens.dark[keyPath: keyPath] = hex
                    if keyPath == \.background, useGradient {
                        draft.tokens.dark.background_gradient = [hex, gradEndColor.toHexRGBA()]
                    }
                } else {
                    draft.tokens.light[keyPath: keyPath] = hex
                    if keyPath == \.background, useGradient {
                        draft.tokens.light.background_gradient = [hex, gradEndColor.toHexRGBA()]
                    }
                }
            }
        )
    }

    var body: some View {
        VStack(spacing: 12) {
            HStack {
                Text(l10n.t(.editorTitle)).font(.title3.bold())
                Spacer()
                ThemeMiniPreviewCard(theme: draft)
            }
            .padding(.horizontal, 16)
            .padding(.top, 14)

            Form {
                Section(l10n.t(.editorSecBasic)) {
                    TextField(l10n.t(.editorThemeName), text: $draft.meta.name)
                    TextField(l10n.t(.editorThemeId), text: $draft.meta.id)
                    TextField(l10n.t(.editorAuthor), text: $draft.meta.author)
                    TextField(l10n.t(.editorDescription), text: $draft.meta.description)
                }

                Section(l10n.t(.editorSecLayout)) {
                    Picker(l10n.t(.editorDefaultOrientation), selection: $draft.layout.default_orientation) {
                        Text(l10n.t(.layoutHorizontal)).tag("horizontal")
                        Text(l10n.t(.layoutVertical)).tag("vertical")
                    }
                    HStack {
                        Text("\(l10n.t(.editorCornerRadius)): \(Int(draft.layout.corner_radius)) pt")
                        Slider(value: $draft.layout.corner_radius, in: 4...28, step: 1)
                    }
                    HStack {
                        Text("\(l10n.t(.editorBorderWidth)): \(String(format: "%.1f", draft.layout.border_width)) pt")
                        Slider(value: $draft.layout.border_width, in: 0...3.0, step: 0.5)
                    }
                    Picker(l10n.t(.editorFontStyle), selection: $draft.typography.font_family) {
                        Text(l10n.t(.fontSfPro)).tag("SF Pro Text")
                        Text(l10n.t(.fontSfRounded)).tag("SF Rounded")
                        Text(l10n.t(.fontPingFang)).tag("PingFang SC")
                        Text(l10n.t(.fontNewYork)).tag("New York")
                    }
                }

                Section(l10n.t(.editorSecColors)) {
                    Picker(l10n.t(.editorColorMode), selection: $editingDarkMode) {
                        Text(l10n.t(.colorModeLight)).tag(false)
                        Text(l10n.t(.colorModeDark)).tag(true)
                    }
                    .pickerStyle(.segmented)
                    .onChange(of: editingDarkMode) { isDark in
                        let pal = isDark ? draft.tokens.dark : draft.tokens.light
                        useGradient = (pal.background_gradient?.count ?? 0) >= 2
                        if let lastHex = pal.background_gradient?.last {
                            gradEndColor = Color(hex: lastHex)
                        }
                    }

                    HStack(spacing: 18) {
                        ColorPicker(l10n.t(.colorBg), selection: paletteBinding(\.background), supportsOpacity: true)
                        ColorPicker(l10n.t(.colorBorder), selection: paletteBinding(\.border), supportsOpacity: true)
                        ColorPicker(l10n.t(.colorAccent), selection: paletteBinding(\.accent), supportsOpacity: false)
                    }
                    HStack(spacing: 18) {
                        ColorPicker(l10n.t(.colorTextPrimary), selection: paletteBinding(\.text_primary), supportsOpacity: false)
                        ColorPicker(l10n.t(.colorHighlightBg), selection: paletteBinding(\.highlight_bg), supportsOpacity: true)
                        ColorPicker(l10n.t(.colorHighlightText), selection: paletteBinding(\.highlight_text), supportsOpacity: false)
                    }
                    HStack(spacing: 16) {
                        Toggle(l10n.t(.toggleGradientBg), isOn: $useGradient)
                            .onChange(of: useGradient) { enabled in
                                if editingDarkMode {
                                    draft.tokens.dark.background_gradient = enabled
                                        ? [draft.tokens.dark.background, gradEndColor.toHexRGBA()]
                                        : nil
                                } else {
                                    draft.tokens.light.background_gradient = enabled
                                        ? [draft.tokens.light.background, gradEndColor.toHexRGBA()]
                                        : nil
                                }
                            }
                        if useGradient {
                            ColorPicker(l10n.t(.colorGradientEnd), selection: $gradEndColor, supportsOpacity: true)
                                .onChange(of: gradEndColor) { c in
                                    if editingDarkMode {
                                        draft.tokens.dark.background_gradient = [draft.tokens.dark.background, c.toHexRGBA()]
                                    } else {
                                        draft.tokens.light.background_gradient = [draft.tokens.light.background, c.toHexRGBA()]
                                    }
                                }
                        }
                    }

                    Divider()

                    HStack {
                        if let bgPath = currentPalette.background_image, !bgPath.isEmpty {
                            Text(l10n.bgImageLabel(URL(fileURLWithPath: bgPath).lastPathComponent))
                                .font(.caption)
                                .lineLimit(1)
                                .truncationMode(.middle)
                            Spacer()
                            Button(l10n.t(.btnClearBgImage), role: .destructive) {
                                if editingDarkMode {
                                    draft.tokens.dark.background_image = nil
                                } else {
                                    draft.tokens.light.background_image = nil
                                }
                            }
                        } else {
                            Text(l10n.t(.labelBgImageNone))
                                .font(.caption)
                                .foregroundColor(.secondary)
                            Spacer()
                        }
                        Button(l10n.t(.btnPickBgCurrent)) {
                            pickBackgroundImage(applyToBothModes: false)
                        }
                        Button(l10n.t(.btnPickBgBoth)) {
                            pickBackgroundImage(applyToBothModes: true)
                        }
                    }

                    if let bgPath = currentPalette.background_image, !bgPath.isEmpty {
                        HStack {
                            Text("\(l10n.t(.labelBgImageOpacity)): \(Int(currentPalette.background_image_opacity * 100))%")
                                .frame(width: 140, alignment: .leading)
                            Slider(value: bgImageOpacityBinding(), in: 0.05...1.0, step: 0.05)
                        }
                    }
                }

                Section(l10n.t(.editorSecStickers)) {
                    let activeCorners = StickerCorner.allCases.filter { decorationIndex(for: $0) != nil }
                    HStack {
                        Picker(l10n.t(.labelCornerPicker), selection: $selectedCorner) {
                            ForEach(StickerCorner.allCases) { corner in
                                let hasSticker = decorationIndex(for: corner) != nil
                                let name = l10n.t(corner.labelKey)
                                Text(hasSticker ? "\(name) ✓" : name).tag(corner)
                            }
                        }
                        .pickerStyle(.segmented)
                    }

                    Text(
                        activeCorners.isEmpty
                            ? l10n.t(.labelNoStickers)
                            : l10n.stickersConfiguredLine(
                                count: activeCorners.count,
                                corners: activeCorners.map { l10n.t($0.labelKey) }.joined(separator: ", ")
                            )
                    )
                    .font(.caption2)
                    .foregroundColor(.secondary)

                    HStack {
                        if let idx = decorationIndex(for: selectedCorner) {
                            let dec = draft.decorations[idx]
                            Text(l10n.cornerAssetLabel(
                                corner: l10n.t(selectedCorner.labelKey),
                                file: URL(fileURLWithPath: dec.image).lastPathComponent
                            ))
                            .font(.caption)
                            .lineLimit(1)
                            .truncationMode(.middle)
                            Spacer()
                            Button(l10n.t(.btnClearCorner), role: .destructive) {
                                draft.decorations.remove(at: idx)
                            }
                        } else {
                            Text(l10n.t(.labelCornerUnset))
                                .font(.caption)
                                .foregroundColor(.secondary)
                            Spacer()
                        }
                        Button(l10n.t(.btnChooseImage)) {
                            pickMascotImage(for: selectedCorner)
                        }
                    }

                    if let idx = decorationIndex(for: selectedCorner) {
                        let dec = draft.decorations[idx]
                        HStack {
                            Text("\(l10n.t(.labelWidth)): \(Int(dec.width)) pt").frame(width: 90, alignment: .leading)
                            Slider(value: cornerBinding(selectedCorner, \.width, fallback: 48), in: 16...140, step: 2)
                            Text("\(l10n.t(.labelHeight)): \(Int(dec.height)) pt").frame(width: 90, alignment: .leading)
                            Slider(value: cornerBinding(selectedCorner, \.height, fallback: 48), in: 16...140, step: 2)
                        }
                        HStack {
                            Text("\(l10n.t(.labelOffsetX)): \(Int(dec.offset_x))").frame(width: 90, alignment: .leading)
                            Slider(value: cornerBinding(selectedCorner, \.offset_x, fallback: 0), in: -60...60, step: 2)
                            Text("\(l10n.t(.labelOffsetY)): \(Int(dec.offset_y))").frame(width: 90, alignment: .leading)
                            Slider(value: cornerBinding(selectedCorner, \.offset_y, fallback: 0), in: -60...60, step: 2)
                        }
                        HStack {
                            Text("\(l10n.t(.labelOpacity)): \(Int(dec.opacity * 100))%").frame(width: 110, alignment: .leading)
                            Slider(value: cornerBinding(selectedCorner, \.opacity, fallback: 0.95), in: 0.2...1.0, step: 0.05)
                        }
                    }
                }
            }
            .formStyle(.grouped)

            HStack {
                Button(l10n.t(.cancel)) { onCancel() }
                Spacer()
                Button(l10n.t(.save)) { onSave(draft, false) }
                Button(l10n.t(.saveAndApply)) { onSave(draft, true) }
                    .buttonStyle(.borderedProminent)
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 14)
        }
        .frame(width: 620, height: 640)
    }

    private func pickMascotImage(for corner: StickerCorner) {
        let panel = NSOpenPanel()
        panel.title = l10n.t(.panelPickStickerTitle)
        panel.allowedContentTypes = [.png, .svg, .jpeg, .webP]
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        if panel.runModal() == .OK, let url = panel.url {
            if let existingIdx = decorationIndex(for: corner) {
                draft.decorations[existingIdx].image = url.path
                draft.decorations[existingIdx].anchor = corner.rawValue
            } else {
                let (w, h) = corner.defaultSize
                let (ox, oy) = corner.defaultOffset
                let dec = ThemeDecorationDTO(
                    id: "corner_\(corner.rawValue)",
                    image: url.path,
                    anchor: corner.rawValue,
                    width: w,
                    height: h,
                    offset_x: ox,
                    offset_y: oy,
                    opacity: 0.96
                )
                draft.decorations.append(dec)
            }
        }
    }
}
