import Foundation
import SwiftUI

enum AppLocale: String, CaseIterable {
    case zhHans = "zh-Hans"
    case en = "en"
    case ja = "ja"

    static func resolve(setting: String?) -> AppLocale {
        switch setting {
        case "zh-Hans", "zh", "zh-CN":
            return .zhHans
        case "en", "en-US", "en-GB":
            return .en
        case "ja", "jp":
            return .ja
        default:
            for lang in Locale.preferredLanguages {
                let lower = lang.lowercased()
                if lower.hasPrefix("zh") { return .zhHans }
                if lower.hasPrefix("ja") { return .ja }
                if lower.hasPrefix("en") { return .en }
            }
            return .en
        }
    }
}

/// Compile-time exhaustive localization keys for Preferences, Theme Editor, and macOS IMK Menu Bar.
enum L10nKey {
    // Window & App Menu
    case prefsWindowTitle
    case appMenuCloseWindow
    case appMenuQuit
    case editMenuTitle
    case editUndo
    case editRedo
    case editCut
    case editCopy
    case editPaste
    case editSelectAll

    // Sidebar Sections
    case sectionGeneral
    case sectionLearning
    case sectionShortcuts
    case sectionThemes
    case sectionPlugins
    case sectionVocab

    // Footer & Common
    case footerAutoSaved
    case cancel
    case delete
    case refresh
    case apply
    case edit
    case duplicate
    case save
    case saveAndApply
    case close

    // General Tab — Language
    case secInterfaceLanguage
    case labelInterfaceLanguage
    case langFollowSystem

    // General Tab — Pinyin
    case secPinyin
    case labelPinyinScheme
    case schemeFullPinyin
    case schemeXiaohe
    case schemeMicrosoft
    case schemeZiranma
    case schemeSogou
    case schemeZhinengAbc
    case toggleJianpin
    case toggleChineseMixedEnglish
    case hintChineseMixedEnglish

    // General Tab — Layout & Appearance
    case secAppearance
    case labelCandidateLayout
    case layoutHorizontal
    case layoutVertical
    case labelCandidatesPerPage
    case toggleExpandableGrid
    case hintExpandCandidates

    // General Tab — Punctuation & Pairs
    case secPunctuation
    case toggleFullWidthPunct
    case toggleAutoPair

    // General Tab — Network
    case secNetwork
    case toggleNetwork

    // General Tab — Clipboard History
    case secClipboard
    case toggleClipboardHistory
    case labelClipboardMaxItems
    case btnClearClipboardHistory
    case statusClipboardCleared
    case prefsClipboardGlobalReady
    case prefsClipboardGlobalNeedsAx
    case btnGrantAccessibility

    // General Tab — Fuzzy Pinyin
    case secFuzzyPinyin
    case toggleFuzzyPinyin
    case btnSaveFuzzy
    case fuzzyPresetsLabel
    case fuzzyPresetDefault
    case fuzzyPresetSouthern
    case fuzzyPresetSouthwest
    case fuzzyPresetCantoneseMin
    case fuzzyPresetClearAll
    case fuzzyCatInitials
    case fuzzyCatFinals
    case fuzzyCatSyllables
    case fuzzyCustomTitle
    case fuzzyCustomSubtitle
    case fuzzyPlaceholderFrom
    case fuzzyPlaceholderTo
    case fuzzyDirBidirectional
    case fuzzyDirUnidirectional
    case fuzzyScopeAuto
    case fuzzyScopeInitial
    case fuzzyScopeFinal
    case fuzzyScopeSyllable
    case fuzzyPlaceholderNote
    case fuzzyBtnAddRule
    case fuzzyBtnUpdateRule
    case fuzzyBtnCancelEdit
    case fuzzyBtnBatchImport
    case fuzzyBtnClearCustom
    case fuzzyEmptyCustom
    case fuzzyErrInvalidChars
    case fuzzyErrIdentical
    case fuzzyErrDuplicate
    case fuzzyBatchSheetTitle
    case fuzzyBatchSheetHint
    case fuzzyBtnImportConfirm
    case fuzzyBatchNoValidRules

    // Learning Tab
    case secTranslation
    case labelZhTargetLang
    case labelEnTargetLang
    case toggleEnglishCandidates
    case labelTranslationMode
    case modeTraditional
    case modeAi
    case langEn
    case langJa
    case langKo
    case langFr
    case langDe
    case langEs
    case langRu
    case langZhHans
    case langZhHant
    case langOff

    // Learning Tab — Apple Offline Translation
    case secAppleOffline
    case applePackInstalled
    case applePackAvailable
    case applePackUnsupported
    case btnRefreshStatus
    case btnDownloadApplePack

    // Learning Tab — Bergamot Local Offline NMT
    case secBergamotOffline
    case toggleBergamotOffline
    case bergamotInstalledPrefix
    case bergamotNotInstalled
    case bergamotDownloadingPrefix
    case btnDownloadBergamotZhEn
    case btnDeleteBergamotModels
    case bergamotDesc
    case statusBergamotDownloadDone
    case statusBergamotDownloadFailed
    case statusBergamotModelsDeleted

    // Learning Tab — Features
    case secLearningFeatures
    case toggleBilingualInput
    case toggleAuxLearningCard
    case toggleAutoVocab
    case toggleAiPolish

    // Shortcuts Tab
    case secShortcuts
    case shortcutSwitchLanguage
    case shortcutToggleTarget
    case shortcutToggleVocab
    case shortcutToggleTranslationMode
    case shortcutToggleExpand
    case shortcutTogglePunctuation
    case shortcutOpenClipboard
    case btnApplyShortcuts
    case btnResetShortcuts

    // Themes Tab
    case themesTitle
    case themesDirPrefix
    case btnNewTheme
    case btnImportTheme
    case helpImportTheme
    case helpReloadThemes
    case helpOpenThemesDir
    case badgeBuiltin
    case badgeCustom
    case badgeStickers
    case labelActiveTheme
    case helpExportTheme
    case helpDeleteTheme
    case alertDeleteThemeTitle
    case defaultCustomThemeName
    case defaultCustomThemeDesc
    case themeCopySuffix

    // Theme Editor Sheet
    case editorTitle
    case editorSecBasic
    case editorThemeName
    case editorThemeId
    case editorAuthor
    case editorDescription
    case editorSecLayout
    case editorDefaultOrientation
    case editorCornerRadius
    case editorBorderWidth
    case editorFontStyle
    case fontSfPro
    case fontSfRounded
    case fontPingFang
    case fontNewYork
    case editorSecColors
    case editorColorMode
    case colorModeLight
    case colorModeDark
    case colorBg
    case colorBorder
    case colorAccent
    case colorTextPrimary
    case colorHighlightBg
    case colorHighlightText
    case toggleGradientBg
    case colorGradientEnd
    case labelBgImageNone
    case btnClearBgImage
    case btnPickBgCurrent
    case btnPickBgBoth
    case labelBgImageOpacity
    case editorSecStickers
    case labelCornerPicker
    case cornerTopLeft
    case cornerTopRight
    case cornerBottomLeft
    case cornerBottomRight
    case labelNoStickers
    case labelCornerUnset
    case btnClearCorner
    case btnChooseImage
    case labelWidth
    case labelHeight
    case labelOffsetX
    case labelOffsetY
    case labelOpacity
    case panelPickBgTitle
    case panelPickStickerTitle

    // Plugins Tab
    case pluginsTitle
    case labelNetworkRequired
    case labelOfflineLocal
    case placeholderApiKey
    case btnSaveApiKey

    // Vocab & Dict Tab
    case btnExportAnki
    case btnExportCsv
    case secDictSync
    case btnSyncNow
    case toggleAutoSync
    case labelSyncInterval
    case interval12h
    case interval24h
    case interval7d
    case interval30d
    case toggleSourceWanxiang
    case toggleSourceZhwiki
    case toggleSourcePhrasePinyin
    case placeholderCustomDictUrl
    case btnAddCustomDictUrl
    case labelGboardDict
    case btnImportGboard
    case btnExportGboard

    // Panels & Status Messages
    case panelImportThemeTitle
    case panelImportThemePrompt
    case panelExportThemeTitle
    case statusConfigSaved
    case statusThemeApplyFailed
    case statusSyncStarted
    case statusOfflineCannotSync
    case statusUnknownError

    // macOS Top Input Method Menu Bar
    case menuModeZh
    case menuModeEn
    case menuEnCandOn
    case menuEnCandOff
    case menuTransTrad
    case menuTransAi
    case menuNetOn
    case menuNetOff
    case menuLayoutHoriz
    case menuLayoutVert
    case menuSwitchThemeHeader
    case menuOpenClipboard
    case menuPreferences

    // Clipboard History Floating Panel (Win+V style)
    case clipboardPanelTitle
    case clipboardClearUnpinned
    case clipboardEmptyTitle
    case clipboardEmptyDesc
    case clipboardFooterHint
    case clipboardPermBannerText
    case clipboardPermGrantBtn
    case clipboardCopiedToast

    // Software Updates (GitHub Releases)
    case secUpdates
    case labelCurrentVersion
    case toggleAutoCheckUpdates
    case toggleUpdatePopups
    case hintUpdateAlwaysInSettings
    case btnCheckUpdatesNow
    case btnCheckingUpdates
    case btnDownloadUpdate
    case btnViewReleaseNotes
    case btnRemindLater
    case btnDontShowAgain
    case updateUpToDate
    case updateOfflineHint
    case updatePromptWindowTitle
    case updatePromptHeading
    case updateNoNotes
    case updateBannerTitle

    // English Input Mode Toggle
    case toggleEnableEnglishMode
    case hintEnableEnglishMode
    case hintSwitchShortcutDisabled
}

final class L10n: ObservableObject {
    static let shared = L10n()

    @Published private(set) var locale: AppLocale

    private init() {
        self.locale = AppLocale.resolve(setting: "system")
    }

    func apply(setting: String?) {
        let next = AppLocale.resolve(setting: setting)
        if next != locale {
            if Thread.isMainThread {
                locale = next
            } else {
                DispatchQueue.main.async {
                    self.locale = next
                }
            }
        }
    }

    func t(_ key: L10nKey) -> String {
        switch locale {
        case .zhHans: return Self.zh(key)
        case .en: return Self.en(key)
        case .ja: return Self.ja(key)
        }
    }

    // MARK: - Formatted Helpers

    func statusThemeApplied(_ name: String) -> String {
        switch locale {
        case .zhHans: return "已应用主题「\(name)」"
        case .en: return "Applied theme \"\(name)\""
        case .ja: return "テーマ「\(name)」を適用しました"
        }
    }

    func updateAvailableSummary(latest: String, current: String) -> String {
        switch locale {
        case .zhHans: return "发现新版本 v\(latest)（当前 v\(current)）"
        case .en: return "Update available: v\(latest) (current v\(current))"
        case .ja: return "新バージョン v\(latest) が利用可能（現在 v\(current)）"
        }
    }

    func menuUpdateAvailable(_ version: String) -> String {
        switch locale {
        case .zhHans: return "发现新版本 v\(version)..."
        case .en: return "Update Available: v\(version)..."
        case .ja: return "新バージョン v\(version)..."
        }
    }

    func updateCheckFailed(_ reason: String) -> String {
        switch locale {
        case .zhHans: return "检查更新失败：\(reason)"
        case .en: return "Update check failed: \(reason)"
        case .ja: return "アップデート確認に失敗：\(reason)"
        }
    }

    func statusThemesRefreshed(_ count: Int) -> String {
        switch locale {
        case .zhHans: return "已刷新主题列表（共 \(count) 个）"
        case .en: return "Reloaded themes (\(count) total)"
        case .ja: return "テーマ一覧を更新しました（\(count) 件）"
        }
    }

    func statusThemeImported(_ name: String) -> String {
        switch locale {
        case .zhHans: return "已导入主题「\(name)」"
        case .en: return "Imported theme \"\(name)\""
        case .ja: return "テーマ「\(name)」をインポートしました"
        }
    }

    func statusImportFailed(_ err: String) -> String {
        switch locale {
        case .zhHans: return "导入失败：\(err)"
        case .en: return "Import failed: \(err)"
        case .ja: return "インポート失敗：\(err)"
        }
    }

    func statusThemeExported(_ file: String) -> String {
        switch locale {
        case .zhHans: return "已导出主题包：\(file)"
        case .en: return "Exported theme archive: \(file)"
        case .ja: return "テーマをエクスポートしました：\(file)"
        }
    }

    func statusExportFailed(_ err: String) -> String {
        switch locale {
        case .zhHans: return "导出失败：\(err)"
        case .en: return "Export failed: \(err)"
        case .ja: return "エクスポート失敗：\(err)"
        }
    }

    func statusThemeSaved(_ name: String) -> String {
        switch locale {
        case .zhHans: return "已保存主题「\(name)」"
        case .en: return "Saved theme \"\(name)\""
        case .ja: return "テーマ「\(name)」を保存しました"
        }
    }

    func statusThemeSaveFailed(_ err: String) -> String {
        switch locale {
        case .zhHans: return "保存失败：\(err)"
        case .en: return "Save failed: \(err)"
        case .ja: return "保存失敗：\(err)"
        }
    }

    func statusThemeDeleted(_ name: String) -> String {
        switch locale {
        case .zhHans: return "已删除主题「\(name)」"
        case .en: return "Deleted theme \"\(name)\""
        case .ja: return "テーマ「\(name)」を削除しました"
        }
    }

    func statusDeleteFailed(_ err: String) -> String {
        switch locale {
        case .zhHans: return "删除失败：\(err)"
        case .en: return "Delete failed: \(err)"
        case .ja: return "削除失敗：\(err)"
        }
    }

    func statusApiKeySaved(_ pluginId: String) -> String {
        switch locale {
        case .zhHans: return "已保存插件 \(pluginId) 的 API 密钥"
        case .en: return "Saved API key for \(pluginId)"
        case .ja: return "\(pluginId) の API キーを保存しました"
        }
    }

    func statusFileExported(_ file: String) -> String {
        switch locale {
        case .zhHans: return "已导出至 \(file)"
        case .en: return "Exported to \(file)"
        case .ja: return "\(file) にエクスポートしました"
        }
    }

    func statusGboardImported(_ count: Int) -> String {
        switch locale {
        case .zhHans: return "已导入 \(count) 条 Gboard 词条"
        case .en: return "Imported \(count) Gboard entries"
        case .ja: return "Gboard 辞書を \(count) 件インポートしました"
        }
    }

    func alertDeleteThemeMessage(name: String, id: String) -> String {
        switch locale {
        case .zhHans: return "将移除主题「\(name)」（\(id)）。如果正在使用该主题，将自动切回默认主题。"
        case .en: return "Remove theme \"\(name)\" (\(id))? If currently active, it will revert to the default theme."
        case .ja: return "テーマ「\(name)」（\(id)）を削除しますか？使用中の場合はデフォルトテーマに戻ります。"
        }
    }

    func vocabTitle(_ count: Int) -> String {
        switch locale {
        case .zhHans: return "生词本（\(count)）"
        case .en: return "Vocabulary (\(count))"
        case .ja: return "単語帳（\(count)）"
        }
    }

    func dictStatsLine(lexicon: Int, bilingual: Int, bigrams: Int = 0) -> String {
        switch locale {
        case .zhHans:
            if bigrams > 0 {
                return "已加载 \(lexicon) 拼音词条 · \(bilingual) 双语词条 · \(bigrams) 组词搭配"
            }
            return "已加载 \(lexicon) 拼音词条 · \(bilingual) 双语词条"
        case .en:
            if bigrams > 0 {
                return "Loaded \(lexicon) Pinyin entries · \(bilingual) bilingual · \(bigrams) bigrams"
            }
            return "Loaded \(lexicon) Pinyin entries · \(bilingual) bilingual entries"
        case .ja:
            if bigrams > 0 {
                return "ピンイン \(lexicon) 語 · 対訳 \(bilingual) 語 · 連接 \(bigrams) 組を読み込み済み"
            }
            return "ピンイン \(lexicon) 語 · 対訳 \(bilingual) 語を読み込み済み"
        }
    }

    func bgImageLabel(_ filename: String) -> String {
        switch locale {
        case .zhHans: return "背景图：\(filename)"
        case .en: return "Background: \(filename)"
        case .ja: return "背景画像：\(filename)"
        }
    }

    func stickersConfiguredLine(count: Int, corners: String) -> String {
        switch locale {
        case .zhHans: return "已配置 \(count)/4：\(corners)"
        case .en: return "Configured \(count)/4: \(corners)"
        case .ja: return "設定済み \(count)/4：\(corners)"
        }
    }

    func cornerAssetLabel(corner: String, file: String) -> String {
        switch locale {
        case .zhHans: return "\(corner)：\(file)"
        case .en: return "\(corner): \(file)"
        case .ja: return "\(corner)：\(file)"
        }
    }

    func menuPinyinScheme(_ schemeLabel: String) -> String {
        switch locale {
        case .zhHans: return "拼音方案：\(schemeLabel)"
        case .en: return "Pinyin: \(schemeLabel)"
        case .ja: return "ピンイン方式：\(schemeLabel)"
        }
    }

    func pinyinSchemeLabel(_ id: String) -> String {
        switch id {
        case "xiaohe": return t(.schemeXiaohe)
        case "microsoft": return t(.schemeMicrosoft)
        case "ziranma": return t(.schemeZiranma)
        case "sogou": return t(.schemeSogou)
        case "zhineng_abc": return t(.schemeZhinengAbc)
        default: return t(.schemeFullPinyin)
        }
    }

    func fuzzyResolvedScopePill(resolvedLabel: String, isAuto: Bool) -> String {
        guard isAuto else { return resolvedLabel }
        switch locale {
        case .zhHans: return "\(resolvedLabel) (自动)"
        case .en: return "\(resolvedLabel) (Auto)"
        case .ja: return "\(resolvedLabel) (自動)"
        }
    }

    func fuzzyPreviewLine(ruleText: String, scopeLabel: String) -> String {
        switch locale {
        case .zhHans: return "预览：\(ruleText) · 作用范围：\(scopeLabel)"
        case .en: return "Preview: \(ruleText) · Scope: \(scopeLabel)"
        case .ja: return "プレビュー：\(ruleText) · 適用範囲：\(scopeLabel)"
        }
    }

    func fuzzyBatchDetectedCount(_ count: Int) -> String {
        switch locale {
        case .zhHans: return "已识别 \(count) 条有效规则"
        case .en: return "\(count) valid rule\(count == 1 ? "" : "s") detected"
        case .ja: return "有効なルール \(count) 件を認識"
        }
    }

    func statusFuzzyBatchImported(count: Int, skipped: Int) -> String {
        switch locale {
        case .zhHans:
            return skipped > 0
                ? "已导入 \(count) 条自定义模糊音（跳过 \(skipped) 条无效规则）"
                : "已导入 \(count) 条自定义模糊音"
        case .en:
            return skipped > 0
                ? "Imported \(count) custom fuzzy rules (\(skipped) invalid skipped)"
                : "Imported \(count) custom fuzzy rules"
        case .ja:
            return skipped > 0
                ? "カスタムあいまい音を \(count) 件インポートしました（無効 \(skipped) 件をスキップ）"
                : "カスタムあいまい音を \(count) 件インポートしました"
        }
    }

    // MARK: - Simplified Chinese

    private static func zh(_ key: L10nKey) -> String {
        switch key {
        case .prefsWindowTitle: return "Keyling 偏好设置"
        case .appMenuCloseWindow: return "关闭窗口"
        case .appMenuQuit: return "退出偏好设置"
        case .editMenuTitle: return "编辑"
        case .editUndo: return "撤销"
        case .editRedo: return "重做"
        case .editCut: return "剪切"
        case .editCopy: return "拷贝"
        case .editPaste: return "粘贴"
        case .editSelectAll: return "全选"

        case .sectionGeneral: return "通用与输入"
        case .sectionLearning: return "语言学习"
        case .sectionShortcuts: return "快捷键"
        case .sectionThemes: return "主题外观"
        case .sectionPlugins: return "翻译插件"
        case .sectionVocab: return "生词本与词库"

        case .footerAutoSaved: return "更改已自动保存并实时生效"
        case .cancel: return "取消"
        case .delete: return "删除"
        case .refresh: return "刷新"
        case .apply: return "应用"
        case .edit: return "编辑"
        case .duplicate: return "复制"
        case .save: return "仅保存"
        case .saveAndApply: return "保存并应用"
        case .close: return "关闭"

        case .secInterfaceLanguage: return "界面语言"
        case .labelInterfaceLanguage: return "显示语言"
        case .langFollowSystem: return "跟随系统"

        case .secPinyin: return "简体中文拼音"
        case .labelPinyinScheme: return "拼音方案"
        case .schemeFullPinyin: return "全拼"
        case .schemeXiaohe: return "小鹤双拼"
        case .schemeMicrosoft: return "微软双拼"
        case .schemeZiranma: return "自然码双拼"
        case .schemeSogou: return "搜狗双拼"
        case .schemeZhinengAbc: return "智能ABC双拼"
        case .toggleJianpin: return "启用简拼与简全混拼"
        case .toggleChineseMixedEnglish: return "启用中文模式下英文单词混输与补全"
        case .hintChineseMixedEnglish: return "支持在全拼或双拼下直接输入大写开头的英文（如 Book、iPhone、GitHub、API）或常见小写英文单词，实时展示中文释义与音标。"

        case .secAppearance: return "候选栏外观"
        case .labelCandidateLayout: return "候选词布局"
        case .layoutHorizontal: return "横版"
        case .layoutVertical: return "竖版"
        case .labelCandidatesPerPage: return "每页候选词数量"
        case .toggleExpandableGrid: return "启用候选词网格展开"
        case .hintExpandCandidates: return "横版候选框下按 ↓ 方向键可直接展开网格，在首行按 ↑ 收起；也可按 ` 键或自定义快捷键切换。"

        case .secPunctuation: return "标点与自动补全"
        case .toggleFullWidthPunct: return "中文模式下使用中文全角标点"
        case .toggleAutoPair: return "括号与引号自动补全"

        case .secNetwork: return "网络与隐私"
        case .toggleNetwork: return "允许联网翻译"

        case .secClipboard: return "剪贴板历史"
        case .toggleClipboardHistory: return "记录剪贴板历史（自动跳过密码管理器）"
        case .labelClipboardMaxItems: return "最大保存条数"
        case .btnClearClipboardHistory: return "清空剪贴板历史"
        case .statusClipboardCleared: return "已清空剪贴板历史"
        case .prefsClipboardGlobalReady: return "全局热键已启用 · 辅助功能已授权（在系统 ABC 等任意输入法下均可呼出并自动粘贴）"
        case .prefsClipboardGlobalNeedsAx: return "全局热键已启用 · 未授权辅助功能（在系统 ABC 等其他输入法下呼出并选择后将自动复制到剪贴板，授权后可直接自动粘贴）"
        case .btnGrantAccessibility: return "授权辅助功能..."

        case .secFuzzyPinyin: return "模糊音"
        case .toggleFuzzyPinyin: return "启用模糊音匹配"
        case .btnSaveFuzzy: return "保存模糊音设置"
        case .fuzzyPresetsLabel: return "快捷预设"
        case .fuzzyPresetDefault: return "常用默认"
        case .fuzzyPresetSouthern: return "南方/江淮"
        case .fuzzyPresetSouthwest: return "川渝/西南"
        case .fuzzyPresetCantoneseMin: return "粤闽客方言"
        case .fuzzyPresetClearAll: return "全部清空"
        case .fuzzyCatInitials: return "声母模糊音"
        case .fuzzyCatFinals: return "韵母模糊音"
        case .fuzzyCatSyllables: return "方言音节模糊音"
        case .fuzzyCustomTitle: return "自定义模糊音映射"
        case .fuzzyCustomSubtitle: return "支持双向 ↔ 与单向 → 映射（例如单向 z → zh 仅在输入 z 时匹配 zh，输入 zh 不触发 z），适用于声母、韵母或完整音节。"
        case .fuzzyPlaceholderFrom: return "原拼音"
        case .fuzzyPlaceholderTo: return "目标拼音"
        case .fuzzyDirBidirectional: return "双向 ↔"
        case .fuzzyDirUnidirectional: return "单向 →"
        case .fuzzyScopeAuto: return "自动识别"
        case .fuzzyScopeInitial: return "声母"
        case .fuzzyScopeFinal: return "韵母"
        case .fuzzyScopeSyllable: return "整音节"
        case .fuzzyPlaceholderNote: return "备注（可选）"
        case .fuzzyBtnAddRule: return "添加映射"
        case .fuzzyBtnUpdateRule: return "保存修改"
        case .fuzzyBtnCancelEdit: return "取消编辑"
        case .fuzzyBtnBatchImport: return "批量导入..."
        case .fuzzyBtnClearCustom: return "清空自定义"
        case .fuzzyEmptyCustom: return "暂无自定义映射"
        case .fuzzyErrInvalidChars: return "仅支持 1–6 位英文字母（a–z，ü 可写为 v）"
        case .fuzzyErrIdentical: return "原拼音与目标拼音不能相同"
        case .fuzzyErrDuplicate: return "已存在相同作用范围的模糊音映射"
        case .fuzzyBatchSheetTitle: return "批量导入自定义模糊音"
        case .fuzzyBatchSheetHint: return "每行或逗号分隔一条规则：使用 = 或 <-> 表示双向（如 wang=huang），使用 > 或 -> 表示单向（如 fong->feng、z>zh），也支持 ^声母、韵母$ 或 Rime derive/^g/k/ 语法，# 后可写备注。"
        case .fuzzyBtnImportConfirm: return "导入"
        case .fuzzyBatchNoValidRules: return "未识别到有效的模糊音规则"

        case .secTranslation: return "翻译语言与模式"
        case .labelZhTargetLang: return "中文输入 → 目标语言"
        case .labelEnTargetLang: return "英文输入 → 目标语言"
        case .toggleEnglishCandidates: return "启用英文候选词与实时翻译"
        case .labelTranslationMode: return "翻译模式"
        case .modeTraditional: return "传统翻译模式"
        case .modeAi: return "AI 翻译模式"
        case .langEn: return "英语"
        case .langJa: return "日语"
        case .langKo: return "韩语"
        case .langFr: return "法语"
        case .langDe: return "德语"
        case .langEs: return "西班牙语"
        case .langRu: return "俄语"
        case .langZhHans: return "简体中文"
        case .langZhHant: return "繁体中文"
        case .langOff: return "关闭翻译"

        case .secAppleOffline: return "Apple 离线翻译"
        case .applePackInstalled: return "已安装中↔英离线翻译包"
        case .applePackAvailable: return "尚未下载中↔英离线翻译包"
        case .applePackUnsupported: return "当前系统不支持 Apple 离线翻译"
        case .btnRefreshStatus: return "刷新状态"
        case .btnDownloadApplePack: return "下载中↔英离线翻译包"

        case .secBergamotOffline: return "Bergamot 本地离线神经翻译（全版本 macOS 通用）"
        case .toggleBergamotOffline: return "启用 Bergamot 本地离线翻译"
        case .bergamotInstalledPrefix: return "已下载离线模型："
        case .bergamotNotInstalled: return "尚未下载本地模型（开启后需先下载）"
        case .bergamotDownloadingPrefix: return "正在下载模型："
        case .btnDownloadBergamotZhEn: return "下载中↔英离线模型（约 50 MB）"
        case .btnDeleteBergamotModels: return "删除本地模型"
        case .bergamotDesc: return "基于 Mozilla Firefox 同款 Bergamot WASM 引擎，纯本地推理整句翻译，无需 API Key，macOS 13–26（Apple 芯片 / Intel）断网也能用。"
        case .statusBergamotDownloadDone: return "Bergamot 中↔英离线模型下载完成"
        case .statusBergamotDownloadFailed: return "Bergamot 模型下载失败："
        case .statusBergamotModelsDeleted: return "已删除本地 Bergamot 模型并释放内存"

        case .secLearningFeatures: return "学习辅助"
        case .toggleBilingualInput: return "双语输入与目标语候选"
        case .toggleAuxLearningCard: return "常驻辅助学习信息卡片"
        case .toggleAutoVocab: return "生词本自动记录"
        case .toggleAiPolish: return "AI 表达润色与语法纠错"

        case .secShortcuts: return "自定义快捷键"
        case .shortcutSwitchLanguage: return "中 / 英语言切换"
        case .shortcutToggleTarget: return "切换目标语候选"
        case .shortcutToggleVocab: return "加入 / 移出生词本"
        case .shortcutToggleTranslationMode: return "切换翻译模式"
        case .shortcutToggleExpand: return "展开 / 收起候选网格"
        case .shortcutTogglePunctuation: return "切换全角 / 半角标点"
        case .shortcutOpenClipboard: return "打开剪贴板历史"
        case .btnApplyShortcuts: return "应用快捷键"
        case .btnResetShortcuts: return "恢复默认"

        case .themesTitle: return "主题管理"
        case .themesDirPrefix: return "主题目录："
        case .btnNewTheme: return "新建主题"
        case .btnImportTheme: return "导入主题包..."
        case .helpImportTheme: return "导入 .lltheme 或 .zip 主题包"
        case .helpReloadThemes: return "刷新主题列表"
        case .helpOpenThemesDir: return "在 Finder 中打开"
        case .badgeBuiltin: return "内置"
        case .badgeCustom: return "自定义"
        case .badgeStickers: return "贴纸"
        case .labelActiveTheme: return "当前使用"
        case .helpExportTheme: return "导出为 .lltheme"
        case .helpDeleteTheme: return "删除主题"
        case .alertDeleteThemeTitle: return "确认删除主题？"
        case .defaultCustomThemeName: return "自定义主题"
        case .defaultCustomThemeDesc: return "自定义主题"
        case .themeCopySuffix: return "副本"

        case .editorTitle: return "编辑主题"
        case .editorSecBasic: return "基本信息"
        case .editorThemeName: return "主题名称"
        case .editorThemeId: return "主题 ID"
        case .editorAuthor: return "作者"
        case .editorDescription: return "简介"
        case .editorSecLayout: return "布局与字体"
        case .editorDefaultOrientation: return "默认方向"
        case .editorCornerRadius: return "圆角半径"
        case .editorBorderWidth: return "边框宽度"
        case .editorFontStyle: return "字体风格"
        case .fontSfPro: return "系统默认 (SF Pro)"
        case .fontSfRounded: return "圆体 (SF Rounded)"
        case .fontPingFang: return "苹方简体 (PingFang SC)"
        case .fontNewYork: return "衬线 (New York)"
        case .editorSecColors: return "配色与背景"
        case .editorColorMode: return "外观模式"
        case .colorModeLight: return "浅色"
        case .colorModeDark: return "深色"
        case .colorBg: return "背景色"
        case .colorBorder: return "边框色"
        case .colorAccent: return "强调色"
        case .colorTextPrimary: return "主文字"
        case .colorHighlightBg: return "高亮背景"
        case .colorHighlightText: return "高亮文字"
        case .toggleGradientBg: return "双色渐变背景"
        case .colorGradientEnd: return "渐变尾色"
        case .labelBgImageNone: return "背景图：未设置"
        case .btnClearBgImage: return "清除背景图"
        case .btnPickBgCurrent: return "当前模式选图..."
        case .btnPickBgBoth: return "浅深共用选图..."
        case .labelBgImageOpacity: return "背景图透明度"
        case .editorSecStickers: return "四角贴纸"
        case .labelCornerPicker: return "角落位置"
        case .cornerTopLeft: return "左上角"
        case .cornerTopRight: return "右上角"
        case .cornerBottomLeft: return "左下角"
        case .cornerBottomRight: return "右下角"
        case .labelNoStickers: return "未配置贴纸"
        case .labelCornerUnset: return "未设置"
        case .btnClearCorner: return "清除"
        case .btnChooseImage: return "选择图片..."
        case .labelWidth: return "宽度"
        case .labelHeight: return "高度"
        case .labelOffsetX: return "偏移 X"
        case .labelOffsetY: return "偏移 Y"
        case .labelOpacity: return "透明度"
        case .panelPickBgTitle: return "选择背景图"
        case .panelPickStickerTitle: return "选择角落贴纸图片"

        case .pluginsTitle: return "翻译插件"
        case .labelNetworkRequired: return "联网"
        case .labelOfflineLocal: return "本地"
        case .placeholderApiKey: return "输入 API Key"
        case .btnSaveApiKey: return "保存密钥"

        case .btnExportAnki: return "导出 Anki TSV"
        case .btnExportCsv: return "导出 CSV"
        case .secDictSync: return "多源词库订阅与定时更新"
        case .btnSyncNow: return "立即同步"
        case .toggleAutoSync: return "定时自动同步"
        case .labelSyncInterval: return "同步周期"
        case .interval12h: return "每 12 小时"
        case .interval24h: return "每 24 小时"
        case .interval7d: return "每 7 天"
        case .interval30d: return "每 30 天"
        case .toggleSourceWanxiang: return "万象拼音每日词库（现代热词 · 口语短语 · 多音字，CC-BY-4.0）"
        case .toggleSourceZhwiki: return "中文维基与网络流行语词库（新词热梗 · 百科词条）"
        case .toggleSourcePhrasePinyin: return "现代汉语多音词组词库（mozillazg MIT）"
        case .placeholderCustomDictUrl: return "添加自定义词库 URL（支持 Rime .dict.yaml / .tsv / .gz / .zip）"
        case .btnAddCustomDictUrl: return "添加订阅"
        case .labelGboardDict: return "Gboard 个人词典"
        case .btnImportGboard: return "导入 TSV..."
        case .btnExportGboard: return "导出 TSV..."

        case .panelImportThemeTitle: return "导入主题包"
        case .panelImportThemePrompt: return "导入"
        case .panelExportThemeTitle: return "导出主题包"
        case .statusConfigSaved: return "配置已保存"
        case .statusThemeApplyFailed: return "应用主题失败"
        case .statusSyncStarted: return "已开始后台同步词库..."
        case .statusOfflineCannotSync: return "当前为离线模式，请先开启联网"
        case .statusUnknownError: return "未知错误"

        case .menuModeZh: return "输入模式：简体中文"
        case .menuModeEn: return "输入模式：英文 EN"
        case .menuEnCandOn: return "英文候选与翻译：开启"
        case .menuEnCandOff: return "英文候选与翻译：关闭"
        case .menuTransTrad: return "翻译模式：传统"
        case .menuTransAi: return "翻译模式：AI"
        case .menuNetOn: return "联网翻译：开启"
        case .menuNetOff: return "联网翻译：纯本地"
        case .menuLayoutHoriz: return "候选栏布局：横版"
        case .menuLayoutVert: return "候选栏布局：竖版"
        case .menuSwitchThemeHeader: return "切换主题"
        case .menuOpenClipboard: return "剪贴板历史..."
        case .menuPreferences: return "偏好设置与主题管理..."

        case .clipboardPanelTitle: return "剪贴板历史"
        case .clipboardClearUnpinned: return "清空未固定"
        case .clipboardEmptyTitle: return "暂无剪贴板记录"
        case .clipboardEmptyDesc: return "复制文本或截图后将自动保存在这里"
        case .clipboardFooterHint: return "↑↓ 选择 · Enter/1-9 粘贴 · P 固定 · ⌫ 删除 · Esc 关闭"
        case .clipboardPermBannerText: return "非当前输入法下自动上屏需辅助功能权限（已支持自动复制后 ⌘V）"
        case .clipboardPermGrantBtn: return "去开启"
        case .clipboardCopiedToast: return "已复制到剪贴板，按 ⌘V 粘贴"

        case .secUpdates: return "软件更新"
        case .labelCurrentVersion: return "当前版本"
        case .toggleAutoCheckUpdates: return "自动检查 GitHub Release 新版本"
        case .toggleUpdatePopups: return "发现新版本时弹窗提醒"
        case .hintUpdateAlwaysInSettings: return "选择「不再提示」后将不再弹出更新提醒，但新版本信息会一直在偏好设置中显示。"
        case .btnCheckUpdatesNow: return "立即检查更新"
        case .btnCheckingUpdates: return "正在检查..."
        case .btnDownloadUpdate: return "下载安装包"
        case .btnViewReleaseNotes: return "查看 GitHub Release"
        case .btnRemindLater: return "稍后提醒"
        case .btnDontShowAgain: return "不再提示"
        case .updateUpToDate: return "已是最新版本"
        case .updateOfflineHint: return "当前为离线模式，开启联网后可检查更新"
        case .updatePromptWindowTitle: return "Keyling 软件更新"
        case .updatePromptHeading: return "发现 Keyling 新版本"
        case .updateNoNotes: return "暂无详细更新说明，可前往 GitHub Release 页面查看。"
        case .updateBannerTitle: return "发现新版本"

        case .toggleEnableEnglishMode: return "启用内置英文输入模式"
        case .hintEnableEnglishMode: return "若系统无法移除自带英文（ABC）输入法，可关闭此项：Keyling 将仅保留中文输入，并彻底停止监听中/英文切换快捷键（如 Shift）。"
        case .hintSwitchShortcutDisabled: return "已关闭内置英文输入模式，当前不监听此快捷键。"
        }
    }

    // MARK: - English

    private static func en(_ key: L10nKey) -> String {
        switch key {
        case .prefsWindowTitle: return "Keyling Preferences"
        case .appMenuCloseWindow: return "Close Window"
        case .appMenuQuit: return "Quit Preferences"
        case .editMenuTitle: return "Edit"
        case .editUndo: return "Undo"
        case .editRedo: return "Redo"
        case .editCut: return "Cut"
        case .editCopy: return "Copy"
        case .editPaste: return "Paste"
        case .editSelectAll: return "Select All"

        case .sectionGeneral: return "General"
        case .sectionLearning: return "Learning"
        case .sectionShortcuts: return "Shortcuts"
        case .sectionThemes: return "Themes"
        case .sectionPlugins: return "Plugins"
        case .sectionVocab: return "Vocabulary & Dict"

        case .footerAutoSaved: return "Changes are saved automatically"
        case .cancel: return "Cancel"
        case .delete: return "Delete"
        case .refresh: return "Refresh"
        case .apply: return "Apply"
        case .edit: return "Edit"
        case .duplicate: return "Duplicate"
        case .save: return "Save"
        case .saveAndApply: return "Save & Apply"
        case .close: return "Close"

        case .secInterfaceLanguage: return "Language"
        case .labelInterfaceLanguage: return "Interface Language"
        case .langFollowSystem: return "Follow System"

        case .secPinyin: return "Simplified Chinese Pinyin"
        case .labelPinyinScheme: return "Pinyin Scheme"
        case .schemeFullPinyin: return "Full Pinyin"
        case .schemeXiaohe: return "Xiaohe Shuangpin"
        case .schemeMicrosoft: return "Microsoft Shuangpin"
        case .schemeZiranma: return "Ziranma Shuangpin"
        case .schemeSogou: return "Sogou Shuangpin"
        case .schemeZhinengAbc: return "Zhineng ABC Shuangpin"
        case .toggleJianpin: return "Enable Initialism & Mixed Pinyin"
        case .toggleChineseMixedEnglish: return "Mix English Words & Completions in Chinese Mode"
        case .hintChineseMixedEnglish: return "Type capitalized or camelCase words (e.g. Book, iPhone, GitHub, API) or common lowercase English words directly in Full Pinyin or Shuangpin with live glosses and IPA."

        case .secAppearance: return "Candidate Window"
        case .labelCandidateLayout: return "Layout"
        case .layoutHorizontal: return "Horizontal"
        case .layoutVertical: return "Vertical"
        case .labelCandidatesPerPage: return "Candidates per Page"
        case .toggleExpandableGrid: return "Expandable Candidate Grid"
        case .hintExpandCandidates: return "Press ↓ in horizontal mode to expand the grid (↑ on top row to collapse), or press ` / your custom expand shortcut."

        case .secPunctuation: return "Punctuation & Auto-Pair"
        case .toggleFullWidthPunct: return "Full-Width Punctuation in Chinese Mode"
        case .toggleAutoPair: return "Auto-Pair Brackets & Quotes"

        case .secNetwork: return "Network & Privacy"
        case .toggleNetwork: return "Allow Network Translation"

        case .secClipboard: return "Clipboard History"
        case .toggleClipboardHistory: return "Record Clipboard History (skips password managers)"
        case .labelClipboardMaxItems: return "Max Saved Items"
        case .btnClearClipboardHistory: return "Clear Clipboard History"
        case .statusClipboardCleared: return "Clipboard history cleared"
        case .prefsClipboardGlobalReady: return "Global hotkey active · Accessibility granted (triggers & auto-pastes in ABC and all input sources)"
        case .prefsClipboardGlobalNeedsAx: return "Global hotkey active · Accessibility not granted (copies to clipboard in ABC/other input sources; grant to auto-paste)"
        case .btnGrantAccessibility: return "Grant Accessibility..."

        case .secFuzzyPinyin: return "Fuzzy Pinyin"
        case .toggleFuzzyPinyin: return "Enable Fuzzy Pinyin"
        case .btnSaveFuzzy: return "Save Fuzzy Rules"
        case .fuzzyPresetsLabel: return "Quick Presets"
        case .fuzzyPresetDefault: return "Common Default"
        case .fuzzyPresetSouthern: return "Southern / Jianghuai"
        case .fuzzyPresetSouthwest: return "Sichuan / Southwest"
        case .fuzzyPresetCantoneseMin: return "Cantonese / Min / Hakka"
        case .fuzzyPresetClearAll: return "Clear All"
        case .fuzzyCatInitials: return "Initials"
        case .fuzzyCatFinals: return "Finals"
        case .fuzzyCatSyllables: return "Dialect Syllables"
        case .fuzzyCustomTitle: return "Custom Fuzzy Mappings"
        case .fuzzyCustomSubtitle: return "Supports bidirectional ↔ and unidirectional → mappings (e.g. unidirectional z → zh matches zh when typing z, without triggering z when typing zh) across initials, finals, or full syllables."
        case .fuzzyPlaceholderFrom: return "From"
        case .fuzzyPlaceholderTo: return "To"
        case .fuzzyDirBidirectional: return "Bidirectional ↔"
        case .fuzzyDirUnidirectional: return "One-way →"
        case .fuzzyScopeAuto: return "Auto"
        case .fuzzyScopeInitial: return "Initial"
        case .fuzzyScopeFinal: return "Final"
        case .fuzzyScopeSyllable: return "Syllable"
        case .fuzzyPlaceholderNote: return "Note (optional)"
        case .fuzzyBtnAddRule: return "Add"
        case .fuzzyBtnUpdateRule: return "Update"
        case .fuzzyBtnCancelEdit: return "Cancel"
        case .fuzzyBtnBatchImport: return "Batch Import..."
        case .fuzzyBtnClearCustom: return "Clear Custom"
        case .fuzzyEmptyCustom: return "No custom mappings yet"
        case .fuzzyErrInvalidChars: return "Use 1–6 ASCII letters (a–z; write v for ü)"
        case .fuzzyErrIdentical: return "From and To Pinyin cannot be identical"
        case .fuzzyErrDuplicate: return "A mapping with the same pair and scope already exists"
        case .fuzzyBatchSheetTitle: return "Batch Import Custom Fuzzy Mappings"
        case .fuzzyBatchSheetHint: return "One rule per line or comma-separated: use = or <-> for bidirectional (e.g. wang=huang), > or -> for one-way (e.g. fong->feng, z>zh). Also supports ^initial, final$, or Rime derive/^g/k/ syntax, with optional # notes."
        case .fuzzyBtnImportConfirm: return "Import"
        case .fuzzyBatchNoValidRules: return "No valid fuzzy Pinyin rules detected"

        case .secTranslation: return "Translation Languages & Mode"
        case .labelZhTargetLang: return "Chinese Input → Target"
        case .labelEnTargetLang: return "English Input → Target"
        case .toggleEnglishCandidates: return "English Candidates & Live Translation"
        case .labelTranslationMode: return "Translation Mode"
        case .modeTraditional: return "Traditional"
        case .modeAi: return "AI"
        case .langEn: return "English"
        case .langJa: return "Japanese"
        case .langKo: return "Korean"
        case .langFr: return "French"
        case .langDe: return "German"
        case .langEs: return "Spanish"
        case .langRu: return "Russian"
        case .langZhHans: return "Simplified Chinese"
        case .langZhHant: return "Traditional Chinese"
        case .langOff: return "Off"

        case .secAppleOffline: return "Apple Offline Translation"
        case .applePackInstalled: return "ZH ↔ EN offline pack installed"
        case .applePackAvailable: return "ZH ↔ EN offline pack not downloaded"
        case .applePackUnsupported: return "Not supported on this macOS version"
        case .btnRefreshStatus: return "Refresh"
        case .btnDownloadApplePack: return "Download ZH ↔ EN Offline Pack"

        case .secBergamotOffline: return "Bergamot Local Offline NMT (macOS 13+)"
        case .toggleBergamotOffline: return "Enable Bergamot Local Offline Translation"
        case .bergamotInstalledPrefix: return "Installed models: "
        case .bergamotNotInstalled: return "No local models downloaded yet"
        case .bergamotDownloadingPrefix: return "Downloading: "
        case .btnDownloadBergamotZhEn: return "Download ZH ↔ EN Models (~50 MB)"
        case .btnDeleteBergamotModels: return "Delete Local Models"
        case .bergamotDesc: return "Powered by Mozilla's open-source Bergamot WASM engine (same as Firefox Translations). Translates full sentences 100% locally with zero API keys on macOS 13–26 (Apple Silicon & Intel)."
        case .statusBergamotDownloadDone: return "Bergamot ZH ↔ EN models downloaded"
        case .statusBergamotDownloadFailed: return "Bergamot download failed: "
        case .statusBergamotModelsDeleted: return "Deleted local Bergamot models"

        case .secLearningFeatures: return "Learning Features"
        case .toggleBilingualInput: return "Bilingual Candidates"
        case .toggleAuxLearningCard: return "Always Show Learning Info Card"
        case .toggleAutoVocab: return "Auto-Save to Vocabulary"
        case .toggleAiPolish: return "AI Polish & Grammar Notes"

        case .secShortcuts: return "Custom Shortcuts"
        case .shortcutSwitchLanguage: return "Switch Language (ZH / EN)"
        case .shortcutToggleTarget: return "Toggle Target Candidates"
        case .shortcutToggleVocab: return "Bookmark / Unbookmark Word"
        case .shortcutToggleTranslationMode: return "Switch Translation Mode"
        case .shortcutToggleExpand: return "Expand / Collapse Grid"
        case .shortcutTogglePunctuation: return "Toggle Punctuation Width"
        case .shortcutOpenClipboard: return "Open Clipboard History"
        case .btnApplyShortcuts: return "Apply Shortcuts"
        case .btnResetShortcuts: return "Reset Defaults"

        case .themesTitle: return "Themes"
        case .themesDirPrefix: return "Folder: "
        case .btnNewTheme: return "New Theme"
        case .btnImportTheme: return "Import..."
        case .helpImportTheme: return "Import .lltheme or .zip archive"
        case .helpReloadThemes: return "Reload themes from disk"
        case .helpOpenThemesDir: return "Reveal in Finder"
        case .badgeBuiltin: return "Built-in"
        case .badgeCustom: return "Custom"
        case .badgeStickers: return "Stickers"
        case .labelActiveTheme: return "Active"
        case .helpExportTheme: return "Export as .lltheme"
        case .helpDeleteTheme: return "Delete Theme"
        case .alertDeleteThemeTitle: return "Delete Theme?"
        case .defaultCustomThemeName: return "Custom Theme"
        case .defaultCustomThemeDesc: return "Custom theme"
        case .themeCopySuffix: return "Copy"

        case .editorTitle: return "Edit Theme"
        case .editorSecBasic: return "General"
        case .editorThemeName: return "Name"
        case .editorThemeId: return "Theme ID"
        case .editorAuthor: return "Author"
        case .editorDescription: return "Description"
        case .editorSecLayout: return "Layout & Typography"
        case .editorDefaultOrientation: return "Default Orientation"
        case .editorCornerRadius: return "Corner Radius"
        case .editorBorderWidth: return "Border Width"
        case .editorFontStyle: return "Font"
        case .fontSfPro: return "System (SF Pro)"
        case .fontSfRounded: return "Rounded (SF Rounded)"
        case .fontPingFang: return "PingFang SC"
        case .fontNewYork: return "Serif (New York)"
        case .editorSecColors: return "Colors & Background"
        case .editorColorMode: return "Appearance"
        case .colorModeLight: return "Light"
        case .colorModeDark: return "Dark"
        case .colorBg: return "Background"
        case .colorBorder: return "Border"
        case .colorAccent: return "Accent"
        case .colorTextPrimary: return "Primary Text"
        case .colorHighlightBg: return "Highlight BG"
        case .colorHighlightText: return "Highlight Text"
        case .toggleGradientBg: return "Gradient Background"
        case .colorGradientEnd: return "End Color"
        case .labelBgImageNone: return "Background Image: None"
        case .btnClearBgImage: return "Clear"
        case .btnPickBgCurrent: return "Choose (Current)..."
        case .btnPickBgBoth: return "Choose (Both)..."
        case .labelBgImageOpacity: return "Image Opacity"
        case .editorSecStickers: return "Corner Stickers"
        case .labelCornerPicker: return "Corner"
        case .cornerTopLeft: return "Top Left"
        case .cornerTopRight: return "Top Right"
        case .cornerBottomLeft: return "Bottom Left"
        case .cornerBottomRight: return "Bottom Right"
        case .labelNoStickers: return "No corner stickers configured"
        case .labelCornerUnset: return "Not set"
        case .btnClearCorner: return "Clear"
        case .btnChooseImage: return "Choose Image..."
        case .labelWidth: return "Width"
        case .labelHeight: return "Height"
        case .labelOffsetX: return "Offset X"
        case .labelOffsetY: return "Offset Y"
        case .labelOpacity: return "Opacity"
        case .panelPickBgTitle: return "Choose Background Image"
        case .panelPickStickerTitle: return "Choose Corner Sticker Image"

        case .pluginsTitle: return "Translation Plugins"
        case .labelNetworkRequired: return "Online"
        case .labelOfflineLocal: return "Local"
        case .placeholderApiKey: return "Enter API Key"
        case .btnSaveApiKey: return "Save Key"

        case .btnExportAnki: return "Export Anki TSV"
        case .btnExportCsv: return "Export CSV"
        case .secDictSync: return "Multi-Source Dictionary Sync"
        case .btnSyncNow: return "Sync Now"
        case .toggleAutoSync: return "Auto Sync"
        case .labelSyncInterval: return "Interval"
        case .interval12h: return "Every 12 Hours"
        case .interval24h: return "Every 24 Hours"
        case .interval7d: return "Every 7 Days"
        case .interval30d: return "Every 30 Days"
        case .toggleSourceWanxiang: return "Wanxiang Daily Lexicon (modern phrases, idioms & polyphones, CC-BY-4.0)"
        case .toggleSourceZhwiki: return "Chinese Wiktionary & Web Slang Lexicon"
        case .toggleSourcePhrasePinyin: return "Modern Phrase Pinyin Lexicon (mozillazg MIT)"
        case .placeholderCustomDictUrl: return "Add custom dictionary URL (Rime .dict.yaml / .tsv / .gz / .zip)"
        case .btnAddCustomDictUrl: return "Add Source"
        case .labelGboardDict: return "Gboard Personal Dictionary"
        case .btnImportGboard: return "Import TSV..."
        case .btnExportGboard: return "Export TSV..."

        case .panelImportThemeTitle: return "Import Theme Archive"
        case .panelImportThemePrompt: return "Import"
        case .panelExportThemeTitle: return "Export Theme Archive"
        case .statusConfigSaved: return "Settings saved"
        case .statusThemeApplyFailed: return "Failed to apply theme"
        case .statusSyncStarted: return "Dictionary sync started..."
        case .statusOfflineCannotSync: return "Offline mode enabled; enable network to sync"
        case .statusUnknownError: return "Unknown error"

        case .menuModeZh: return "Mode: Chinese"
        case .menuModeEn: return "Mode: English"
        case .menuEnCandOn: return "English Candidates: On"
        case .menuEnCandOff: return "English Candidates: Off"
        case .menuTransTrad: return "Translator: Traditional"
        case .menuTransAi: return "Translator: AI"
        case .menuNetOn: return "Network Translation: On"
        case .menuNetOff: return "Network Translation: Offline"
        case .menuLayoutHoriz: return "Layout: Horizontal"
        case .menuLayoutVert: return "Layout: Vertical"
        case .menuSwitchThemeHeader: return "Switch Theme"
        case .menuOpenClipboard: return "Clipboard History..."
        case .menuPreferences: return "Preferences & Themes..."

        case .clipboardPanelTitle: return "Clipboard"
        case .clipboardClearUnpinned: return "Clear all"
        case .clipboardEmptyTitle: return "Clipboard history is empty"
        case .clipboardEmptyDesc: return "Copied text and screenshots will appear here automatically"
        case .clipboardFooterHint: return "↑↓ Move · Enter/1-9 Paste · P Pin · ⌫ Delete · Esc Close"
        case .clipboardPermBannerText: return "Grant Accessibility to auto-paste when another input source is active (copied for ⌘V)"
        case .clipboardPermGrantBtn: return "Enable"
        case .clipboardCopiedToast: return "Copied to clipboard — press ⌘V to paste"

        case .secUpdates: return "Software Updates"
        case .labelCurrentVersion: return "Current Version"
        case .toggleAutoCheckUpdates: return "Automatically check GitHub Releases for updates"
        case .toggleUpdatePopups: return "Show popup alert when a new version is available"
        case .hintUpdateAlwaysInSettings: return "Even if you choose \"Don't Ask Again\", available updates always remain visible here in Preferences."
        case .btnCheckUpdatesNow: return "Check for Updates Now"
        case .btnCheckingUpdates: return "Checking..."
        case .btnDownloadUpdate: return "Download Installer"
        case .btnViewReleaseNotes: return "View on GitHub"
        case .btnRemindLater: return "Remind Me Later"
        case .btnDontShowAgain: return "Don't Ask Again"
        case .updateUpToDate: return "You're up to date"
        case .updateOfflineHint: return "Offline mode is active; enable network to check for updates"
        case .updatePromptWindowTitle: return "Keyling Software Update"
        case .updatePromptHeading: return "A New Version of Keyling Is Available"
        case .updateNoNotes: return "No release notes provided. Open GitHub Releases for details."
        case .updateBannerTitle: return "Update Available"

        case .toggleEnableEnglishMode: return "Enable Built-in English Input Mode"
        case .hintEnableEnglishMode: return "Turn off if macOS keeps the built-in ABC keyboard: Keyling stays strictly in Chinese mode and stops listening to the mode-switch shortcut (e.g. Shift)."
        case .hintSwitchShortcutDisabled: return "Built-in English input mode is off; this shortcut is not monitored."
        }
    }

    // MARK: - Japanese

    private static func ja(_ key: L10nKey) -> String {
        switch key {
        case .prefsWindowTitle: return "Keyling 環境設定"
        case .appMenuCloseWindow: return "ウインドウを閉じる"
        case .appMenuQuit: return "環境設定を終了"
        case .editMenuTitle: return "編集"
        case .editUndo: return "取り消す"
        case .editRedo: return "やり直す"
        case .editCut: return "カット"
        case .editCopy: return "コピー"
        case .editPaste: return "ペースト"
        case .editSelectAll: return "すべてを選択"

        case .sectionGeneral: return "一般と入力"
        case .sectionLearning: return "言語学習"
        case .sectionShortcuts: return "ショートカット"
        case .sectionThemes: return "テーマ外観"
        case .sectionPlugins: return "翻訳プラグイン"
        case .sectionVocab: return "単語帳と辞書"

        case .footerAutoSaved: return "変更は自動的に保存されます"
        case .cancel: return "キャンセル"
        case .delete: return "削除"
        case .refresh: return "更新"
        case .apply: return "適用"
        case .edit: return "編集"
        case .duplicate: return "複製"
        case .save: return "保存"
        case .saveAndApply: return "保存して適用"
        case .close: return "閉じる"

        case .secInterfaceLanguage: return "表示言語"
        case .labelInterfaceLanguage: return "アプリの言語"
        case .langFollowSystem: return "システム設定に従う"

        case .secPinyin: return "簡体字ピンイン"
        case .labelPinyinScheme: return "ピンイン方式"
        case .schemeFullPinyin: return "全ピン"
        case .schemeXiaohe: return "小鶴双ピン"
        case .schemeMicrosoft: return "Microsoft 双ピン"
        case .schemeZiranma: return "自然碼双ピン"
        case .schemeSogou: return "Sogou 双ピン"
        case .schemeZhinengAbc: return "智能ABC双ピン"
        case .toggleJianpin: return "簡ピン・混在入力を有効にする"
        case .toggleChineseMixedEnglish: return "中国語モードでの英単語混在入力・補完を有効にする"
        case .hintChineseMixedEnglish: return "全ピン・双ピン入力中に大文字始まりの英単語（Book、iPhone、GitHub、API など）や一般的な英単語をそのまま入力し、訳語と発音記号を表示します。"

        case .secAppearance: return "候補ウインドウ"
        case .labelCandidateLayout: return "候補レイアウト"
        case .layoutHorizontal: return "横向き"
        case .layoutVertical: return "縦向き"
        case .labelCandidatesPerPage: return "1ページの候補数"
        case .toggleExpandableGrid: return "候補グリッド展開を有効にする"
        case .hintExpandCandidates: return "横表示では ↓ キーでグリッド展開（最上段で ↑ で収納）、または ` キーや設定したショートカットで切替できます。"

        case .secPunctuation: return "句読点と自動補完"
        case .toggleFullWidthPunct: return "中国語モードで全角句読点を使う"
        case .toggleAutoPair: return "括弧・引用符の自動補完"

        case .secNetwork: return "ネットワークとプライバシー"
        case .toggleNetwork: return "オンライン翻訳を許可"

        case .secClipboard: return "クリップボード履歴"
        case .toggleClipboardHistory: return "クリップボード履歴を記録（パスワード除外）"
        case .labelClipboardMaxItems: return "最大保存件数"
        case .btnClearClipboardHistory: return "クリップボード履歴を消去"
        case .statusClipboardCleared: return "クリップボード履歴を消去しました"
        case .prefsClipboardGlobalReady: return "グローバルホットキー有効 · アクセシビリティ許可済み（ABC 等の全入力ソースで呼出・自動貼付可能）"
        case .prefsClipboardGlobalNeedsAx: return "グローバルホットキー有効 · アクセシビリティ未許可（ABC 等の他入力ソースではコピーのみ、許可で自動貼付）"
        case .btnGrantAccessibility: return "アクセシビリティを許可..."

        case .secFuzzyPinyin: return "あいまいピンイン"
        case .toggleFuzzyPinyin: return "あいまい音を有効にする"
        case .btnSaveFuzzy: return "設定を保存"
        case .fuzzyPresetsLabel: return "クイックプリセット"
        case .fuzzyPresetDefault: return "常用デフォルト"
        case .fuzzyPresetSouthern: return "南方・江淮"
        case .fuzzyPresetSouthwest: return "川渝・西南"
        case .fuzzyPresetCantoneseMin: return "広東・閩・客家"
        case .fuzzyPresetClearAll: return "すべて解除"
        case .fuzzyCatInitials: return "声母（子音）"
        case .fuzzyCatFinals: return "韻母（母音・鼻音）"
        case .fuzzyCatSyllables: return "方言音節ペア"
        case .fuzzyCustomTitle: return "カスタムあいまい音マッピング"
        case .fuzzyCustomSubtitle: return "双方向 ↔ と片方向 → のマッピングに対応（例：片方向 z → zh は z 入力時のみ zh にマッチし、zh 入力時は z を展開しません）。声母・韻母・音節全体に適用できます。"
        case .fuzzyPlaceholderFrom: return "元の音"
        case .fuzzyPlaceholderTo: return "変換先"
        case .fuzzyDirBidirectional: return "双方向 ↔"
        case .fuzzyDirUnidirectional: return "片方向 →"
        case .fuzzyScopeAuto: return "自動判別"
        case .fuzzyScopeInitial: return "声母"
        case .fuzzyScopeFinal: return "韻母"
        case .fuzzyScopeSyllable: return "音節"
        case .fuzzyPlaceholderNote: return "メモ（任意）"
        case .fuzzyBtnAddRule: return "追加"
        case .fuzzyBtnUpdateRule: return "変更を保存"
        case .fuzzyBtnCancelEdit: return "キャンセル"
        case .fuzzyBtnBatchImport: return "一括インポート..."
        case .fuzzyBtnClearCustom: return "カスタムを消去"
        case .fuzzyEmptyCustom: return "カスタムマッピングはまだありません"
        case .fuzzyErrInvalidChars: return "1〜6文字の英字（a–z、ü は v）を入力してください"
        case .fuzzyErrIdentical: return "元の音と変換先に同じピンインは指定できません"
        case .fuzzyErrDuplicate: return "同じ組み合わせ・適用範囲のマッピングが既に存在します"
        case .fuzzyBatchSheetTitle: return "カスタムあいまい音の一括インポート"
        case .fuzzyBatchSheetHint: return "1行またはカンマ区切りで1ルール：双方向は = または <->（例: wang=huang）、片方向は > または ->（例: fong->feng、z>zh）。^声母、韻母$、Rime の derive/^g/k/ 構文、# 以降のメモにも対応しています。"
        case .fuzzyBtnImportConfirm: return "インポート"
        case .fuzzyBatchNoValidRules: return "有効なあいまい音ルールが見つかりませんでした"

        case .secTranslation: return "翻訳言語とモード"
        case .labelZhTargetLang: return "中国語入力 → 翻訳先"
        case .labelEnTargetLang: return "英語入力 → 翻訳先"
        case .toggleEnglishCandidates: return "英語候補とリアルタイム翻訳"
        case .labelTranslationMode: return "翻訳モード"
        case .modeTraditional: return "通常翻訳"
        case .modeAi: return "AI 翻訳"
        case .langEn: return "英語"
        case .langJa: return "日本語"
        case .langKo: return "韓国語"
        case .langFr: return "フランス語"
        case .langDe: return "ドイツ語"
        case .langEs: return "スペイン語"
        case .langRu: return "ロシア語"
        case .langZhHans: return "簡体字中国語"
        case .langZhHant: return "繁体字中国語"
        case .langOff: return "オフ"

        case .secAppleOffline: return "Apple オフライン翻訳"
        case .applePackInstalled: return "中↔英オフラインパック導入済み"
        case .applePackAvailable: return "中↔英オフラインパック未ダウンロード"
        case .applePackUnsupported: return "この macOS では利用できません"
        case .btnRefreshStatus: return "再確認"
        case .btnDownloadApplePack: return "中↔英オフラインパックを取得"

        case .secBergamotOffline: return "Bergamot ローカルオフライン翻訳（macOS 13+ 対応）"
        case .toggleBergamotOffline: return "Bergamot ローカルオフライン翻訳を有効にする"
        case .bergamotInstalledPrefix: return "導入済みモデル: "
        case .bergamotNotInstalled: return "ローカルモデル未ダウンロード"
        case .bergamotDownloadingPrefix: return "ダウンロード中: "
        case .btnDownloadBergamotZhEn: return "中↔英オフラインモデルを取得（約 50 MB）"
        case .btnDeleteBergamotModels: return "ローカルモデルを削除"
        case .bergamotDesc: return "Mozilla Firefox と同じ Bergamot WASM エンジンで全文を完全ローカル翻訳します。API キー不要で macOS 13–26（Apple Silicon / Intel）で動作します。"
        case .statusBergamotDownloadDone: return "Bergamot 中↔英モデルのダウンロードが完了しました"
        case .statusBergamotDownloadFailed: return "Bergamot ダウンロード失敗: "
        case .statusBergamotModelsDeleted: return "Bergamot ローカルモデルを削除しました"

        case .secLearningFeatures: return "学習機能"
        case .toggleBilingualInput: return "バイリンガル候補表示"
        case .toggleAuxLearningCard: return "学習情報カードを常時表示"
        case .toggleAutoVocab: return "単語帳へ自動保存"
        case .toggleAiPolish: return "AI 表現ブラッシュアップと文法"

        case .secShortcuts: return "カスタムショートカット"
        case .shortcutSwitchLanguage: return "言語切替（中 / 英）"
        case .shortcutToggleTarget: return "翻訳先候補に切替"
        case .shortcutToggleVocab: return "単語帳に登録 / 解除"
        case .shortcutToggleTranslationMode: return "翻訳モード切替"
        case .shortcutToggleExpand: return "候補グリッド展開 / 収納"
        case .shortcutTogglePunctuation: return "全角 / 半角句読点切替"
        case .shortcutOpenClipboard: return "クリップボード履歴を開く"
        case .btnApplyShortcuts: return "ショートカットを適用"
        case .btnResetShortcuts: return "デフォルトに戻す"

        case .themesTitle: return "テーマ管理"
        case .themesDirPrefix: return "フォルダ："
        case .btnNewTheme: return "新規テーマ"
        case .btnImportTheme: return "インポート..."
        case .helpImportTheme: return ".lltheme / .zip テーマを読み込む"
        case .helpReloadThemes: return "テーマ一覧を再読み込み"
        case .helpOpenThemesDir: return "Finder で開く"
        case .badgeBuiltin: return "内蔵"
        case .badgeCustom: return "カスタム"
        case .badgeStickers: return "ステッカー"
        case .labelActiveTheme: return "使用中"
        case .helpExportTheme: return ".lltheme として書き出す"
        case .helpDeleteTheme: return "テーマを削除"
        case .alertDeleteThemeTitle: return "テーマを削除しますか？"
        case .defaultCustomThemeName: return "カスタムテーマ"
        case .defaultCustomThemeDesc: return "カスタムテーマ"
        case .themeCopySuffix: return "コピー"

        case .editorTitle: return "テーマ編集"
        case .editorSecBasic: return "基本情報"
        case .editorThemeName: return "テーマ名"
        case .editorThemeId: return "テーマ ID"
        case .editorAuthor: return "作成者"
        case .editorDescription: return "説明"
        case .editorSecLayout: return "レイアウトとフォント"
        case .editorDefaultOrientation: return "既定の方向"
        case .editorCornerRadius: return "角丸半径"
        case .editorBorderWidth: return "枠線の太さ"
        case .editorFontStyle: return "フォント"
        case .fontSfPro: return "システム (SF Pro)"
        case .fontSfRounded: return "丸ゴシック (SF Rounded)"
        case .fontPingFang: return "PingFang SC"
        case .fontNewYork: return "明朝 (New York)"
        case .editorSecColors: return "配色と背景"
        case .editorColorMode: return "外観モード"
        case .colorModeLight: return "ライト"
        case .colorModeDark: return "ダーク"
        case .colorBg: return "背景色"
        case .colorBorder: return "枠線色"
        case .colorAccent: return "アクセント"
        case .colorTextPrimary: return "文字色"
        case .colorHighlightBg: return "選択背景"
        case .colorHighlightText: return "選択文字"
        case .toggleGradientBg: return "グラデーション背景"
        case .colorGradientEnd: return "終了色"
        case .labelBgImageNone: return "背景画像：なし"
        case .btnClearBgImage: return "クリア"
        case .btnPickBgCurrent: return "現在の外観に選択..."
        case .btnPickBgBoth: return "両方の外観に選択..."
        case .labelBgImageOpacity: return "背景画像の不透明度"
        case .editorSecStickers: return "四隅ステッカー"
        case .labelCornerPicker: return "位置"
        case .cornerTopLeft: return "左上"
        case .cornerTopRight: return "右上"
        case .cornerBottomLeft: return "左下"
        case .cornerBottomRight: return "右下"
        case .labelNoStickers: return "ステッカー未設定"
        case .labelCornerUnset: return "未設定"
        case .btnClearCorner: return "クリア"
        case .btnChooseImage: return "画像を選択..."
        case .labelWidth: return "幅"
        case .labelHeight: return "高さ"
        case .labelOffsetX: return "オフセット X"
        case .labelOffsetY: return "オフセット Y"
        case .labelOpacity: return "不透明度"
        case .panelPickBgTitle: return "背景画像を選択"
        case .panelPickStickerTitle: return "ステッカー画像を選択"

        case .pluginsTitle: return "翻訳プラグイン"
        case .labelNetworkRequired: return "オンライン"
        case .labelOfflineLocal: return "ローカル"
        case .placeholderApiKey: return "API キーを入力"
        case .btnSaveApiKey: return "保存"

        case .btnExportAnki: return "Anki TSV 書き出し"
        case .btnExportCsv: return "CSV 書き出し"
        case .secDictSync: return "マルチソース辞書同期"
        case .btnSyncNow: return "今すぐ同期"
        case .toggleAutoSync: return "自動同期"
        case .labelSyncInterval: return "同期間隔"
        case .interval12h: return "12 時間ごと"
        case .interval24h: return "24 時間ごと"
        case .interval7d: return "7 日ごと"
        case .interval30d: return "30 日ごと"
        case .toggleSourceWanxiang: return "万象ピンイン日次辞書（現代語・成語・多音字、CC-BY-4.0）"
        case .toggleSourceZhwiki: return "中国語ウィクショナリー・ネット流行語辞書"
        case .toggleSourcePhrasePinyin: return "現代中国語フレーズピンイン辞書（mozillazg MIT）"
        case .placeholderCustomDictUrl: return "カスタム辞書 URL を追加（Rime .dict.yaml / .tsv / .gz / .zip）"
        case .btnAddCustomDictUrl: return "購読追加"
        case .labelGboardDict: return "Gboard ユーザー辞書"
        case .btnImportGboard: return "TSV 読み込み..."
        case .btnExportGboard: return "TSV 書き出し..."

        case .panelImportThemeTitle: return "テーマを読み込む"
        case .panelImportThemePrompt: return "読み込む"
        case .panelExportThemeTitle: return "テーマを書き出す"
        case .statusConfigSaved: return "設定を保存しました"
        case .statusThemeApplyFailed: return "テーマの適用に失敗しました"
        case .statusSyncStarted: return "辞書の同期を開始しました..."
        case .statusOfflineCannotSync: return "オフラインモードのため同期できません"
        case .statusUnknownError: return "不明なエラー"

        case .menuModeZh: return "入力モード：中国語"
        case .menuModeEn: return "入力モード：英語"
        case .menuEnCandOn: return "英語候補と翻訳：オン"
        case .menuEnCandOff: return "英語候補と翻訳：オフ"
        case .menuTransTrad: return "翻訳モード：通常"
        case .menuTransAi: return "翻訳モード：AI"
        case .menuNetOn: return "オンライン翻訳：オン"
        case .menuNetOff: return "オンライン翻訳：オフライン"
        case .menuLayoutHoriz: return "候補レイアウト：横向き"
        case .menuLayoutVert: return "候補レイアウト：縦向き"
        case .menuSwitchThemeHeader: return "テーマ切替"
        case .menuOpenClipboard: return "クリップボード履歴..."
        case .menuPreferences: return "環境設定とテーマ管理..."

        case .clipboardPanelTitle: return "クリップボード"
        case .clipboardClearUnpinned: return "すべて消去"
        case .clipboardEmptyTitle: return "履歴はまだありません"
        case .clipboardEmptyDesc: return "テキストや画像をコピーするとここに表示されます"
        case .clipboardFooterHint: return "↑↓ 選択 · Enter/1-9 貼付 · P ピン留め · ⌫ 削除 · Esc 閉じる"
        case .clipboardPermBannerText: return "他の入力ソース使用時の自動貼付にはアクセシビリティ権限が必要です（⌘V 用にコピー済み）"
        case .clipboardPermGrantBtn: return "許可する"
        case .clipboardCopiedToast: return "クリップボードにコピーしました（⌘V で貼り付け）"

        case .secUpdates: return "ソフトウェアアップデート"
        case .labelCurrentVersion: return "現在のバージョン"
        case .toggleAutoCheckUpdates: return "GitHub Release の新バージョンを自動確認"
        case .toggleUpdatePopups: return "新バージョン検出時にポップアップ通知"
        case .hintUpdateAlwaysInSettings: return "「今後表示しない」を選んでも、新バージョン情報は常に環境設定に表示されます。"
        case .btnCheckUpdatesNow: return "今すぐ確認"
        case .btnCheckingUpdates: return "確認中..."
        case .btnDownloadUpdate: return "インストーラーをダウンロード"
        case .btnViewReleaseNotes: return "GitHub で見る"
        case .btnRemindLater: return "後で通知"
        case .btnDontShowAgain: return "今後表示しない"
        case .updateUpToDate: return "最新バージョンです"
        case .updateOfflineHint: return "オフラインモード中です。ネットワークを有効にして確認してください"
        case .updatePromptWindowTitle: return "Keyling ソフトウェアアップデート"
        case .updatePromptHeading: return "Keyling の新バージョンがあります"
        case .updateNoNotes: return "リリースノートはありません。GitHub Release ページでご確認ください。"
        case .updateBannerTitle: return "新しいバージョン"

        case .toggleEnableEnglishMode: return "内蔵の英語入力モードを有効にする"
        case .hintEnableEnglishMode: return "macOS 標準の ABC 入力ソースを削除できない場合はオフにしてください。Keyling は中国語専用となり、英中切替ショートカット（Shift など）の監視も完全に停止します。"
        case .hintSwitchShortcutDisabled: return "英語入力モードがオフのため、このショートカットは監視されません。"
        }
    }
}
