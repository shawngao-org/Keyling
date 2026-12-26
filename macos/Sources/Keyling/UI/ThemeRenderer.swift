import Cocoa
import SwiftUI

// MARK: - Hex Color Parsing (#RRGGBB or #RRGGBBAA)

extension Color {
    init(hex: String) {
        let cleaned = hex.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        var int: UInt64 = 0
        Scanner(string: cleaned).scanHexInt64(&int)
        let r, g, b, a: UInt64
        switch cleaned.count {
        case 6:
            (r, g, b, a) = ((int >> 16) & 0xFF, (int >> 8) & 0xFF, int & 0xFF, 0xFF)
        case 8:
            (r, g, b, a) = ((int >> 24) & 0xFF, (int >> 16) & 0xFF, (int >> 8) & 0xFF, int & 0xFF)
        default:
            (r, g, b, a) = (0, 0, 0, 0xFF)
        }
        self.init(
            .sRGB,
            red: Double(r) / 255.0,
            green: Double(g) / 255.0,
            blue: Double(b) / 255.0,
            opacity: Double(a) / 255.0
        )
    }

    func toHexRGBA() -> String {
        let ns = NSColor(self).usingColorSpace(.sRGB) ?? NSColor.white
        let r = Int(round(ns.redComponent * 255))
        let g = Int(round(ns.greenComponent * 255))
        let b = Int(round(ns.blueComponent * 255))
        let a = Int(round(ns.alphaComponent * 255))
        if a >= 255 {
            return String(format: "#%02X%02X%02X", r, g, b)
        }
        return String(format: "#%02X%02X%02X%02X", r, g, b, a)
    }
}

// MARK: - In-Memory Image Cache for Theme Backgrounds & Anime Decorations (Zero keystroke disk IO)

final class ThemeImageCache {
    static let shared = ThemeImageCache()
    private let cache = NSCache<NSString, NSImage>()

    func image(named relativeOrAbsolute: String, baseDir: String?) -> NSImage? {
        let trimmed = relativeOrAbsolute.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        let resolvedPath: String
        if trimmed.hasPrefix("/") {
            resolvedPath = trimmed
        } else if let base = baseDir, !base.isEmpty {
            resolvedPath = (base as NSString).appendingPathComponent(trimmed)
        } else {
            return nil
        }
        let key = resolvedPath as NSString
        if let cached = cache.object(forKey: key) {
            return cached
        }
        guard FileManager.default.fileExists(atPath: resolvedPath),
              let img = NSImage(contentsOfFile: resolvedPath) else {
            return nil
        }
        cache.setObject(img, forKey: key)
        return img
    }

    func clear() {
        cache.removeAllObjects()
    }
}

// MARK: - NSVisualEffectView Bridge for macOS Vibrancy Themes

struct VibrancyBackgroundView: NSViewRepresentable {
    let vibrancy: String
    let fallbackHex: String
    var cornerRadius: Double = 0

    func makeNSView(context: Context) -> NSVisualEffectView {
        let view = NSVisualEffectView()
        view.blendingMode = .behindWindow
        view.state = .active
        view.wantsLayer = true
        view.setContentHuggingPriority(.defaultLow, for: .horizontal)
        view.setContentHuggingPriority(.defaultLow, for: .vertical)
        view.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        view.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
        configure(view)
        return view
    }

    func updateNSView(_ nsView: NSVisualEffectView, context: Context) {
        configure(nsView)
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSVisualEffectView, context: Context) -> CGSize? {
        proposal.replacingUnspecifiedDimensions(by: .zero)
    }

    private func configure(_ view: NSVisualEffectView) {
        view.layer?.cornerRadius = CGFloat(cornerRadius)
        view.layer?.masksToBounds = cornerRadius > 0
        switch vibrancy {
        case "hud_window":
            view.material = .hudWindow
            view.isHidden = false
        case "popover":
            view.material = .popover
            view.isHidden = false
        case "sidebar":
            view.material = .sidebar
            view.isHidden = false
        default:
            view.isHidden = true
        }
    }
}

private struct CandidateCardSizePreferenceKey: PreferenceKey {
    static var defaultValue: CGSize = .zero
    static func reduce(value: inout CGSize, nextValue: () -> CGSize) {
        let next = nextValue()
        if next.width > 0 && next.height > 0 {
            value = next
        }
    }
}

// MARK: - Flexible Declarative Slot-Based Candidate Window View

struct FlexibleCandidateView: View {
    let snapshot: UiSnapshotDTO?
    let theme: ThemeDefinitionDTO?
    let onSelectCandidate: ((Int) -> Void)?
    let onToggleExpand: (() -> Void)?
    var reserveTranslationSlot: Bool = false
    var minCardSize: CGSize = .zero
    var onMeasuredSize: ((CGSize) -> Void)? = nil
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        if let snap = snapshot, let theme = theme, snap.visible {
            let palette = (colorScheme == .dark) ? theme.tokens.dark : theme.tokens.light
            let layout = theme.layout
            let typo = theme.typography
            let showDecorations = !theme.decorations.isEmpty && !snap.preedit.isEmpty
            let overflow = showDecorations ? decorationOverflowInsets(theme.decorations) : EdgeInsets(top: 0, leading: 0, bottom: 0, trailing: 0)
            let innerMinWidth = max(
                0,
                minCardSize.width - CGFloat(layout.padding.left + layout.padding.right) - overflow.leading - overflow.trailing
            )
            let innerMinHeight = max(
                0,
                minCardSize.height - CGFloat(layout.padding.top + layout.padding.bottom) - overflow.top - overflow.bottom
            )

            let card = VStack(alignment: .leading, spacing: layout.slot_spacing) {
                if let toast = snap.status_toast, snap.preedit.isEmpty {
                    Text(toast)
                        .font(themeFont(size: typo.preedit_size, weight: .medium, family: typo.font_family))
                        .foregroundColor(Color(hex: palette.accent))
                        .padding(.horizontal, 4)
                } else {
                    ForEach(layout.slots) { slot in
                        if shouldRender(slot: slot, snap: snap) {
                            renderSlot(slot: slot, snap: snap, layout: layout, typo: typo, palette: palette)
                        }
                    }
                    if let toast = snap.status_toast {
                        Text(toast)
                            .font(.system(size: typo.index_size, weight: .semibold))
                            .foregroundColor(Color(hex: palette.vocab_star_active))
                    }
                }
            }
            .frame(minWidth: innerMinWidth, minHeight: innerMinHeight, alignment: .topLeading)
            .padding(.top, layout.padding.top)
            .padding(.trailing, layout.padding.right)
            .padding(.bottom, layout.padding.bottom)
            .padding(.leading, layout.padding.left)
            .background(
                ZStack {
                    if palette.vibrancy != "none" {
                        VibrancyBackgroundView(
                            vibrancy: palette.vibrancy,
                            fallbackHex: palette.background,
                            cornerRadius: layout.corner_radius
                        )
                    }
                    if let gradColors = palette.background_gradient, gradColors.count >= 2 {
                        linearGradient(colors: gradColors, angleDegrees: palette.gradient_angle)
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
            .clipShape(RoundedRectangle(cornerRadius: layout.corner_radius, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: layout.corner_radius, style: .continuous)
                    .stroke(Color(hex: palette.border), lineWidth: layout.border_width)
            )

            Group {
                if showDecorations {
                    card
                        .overlay(alignment: .topLeading) {
                            decorationsOverlay(decorations: theme.decorations, baseDir: theme.base_dir, alignment: .topLeading, matchAnchors: ["top_left"])
                        }
                        .overlay(alignment: .topTrailing) {
                            decorationsOverlay(decorations: theme.decorations, baseDir: theme.base_dir, alignment: .topTrailing, matchAnchors: ["top_right"])
                        }
                        .overlay(alignment: .bottomLeading) {
                            decorationsOverlay(decorations: theme.decorations, baseDir: theme.base_dir, alignment: .bottomLeading, matchAnchors: ["bottom_left"])
                        }
                        .overlay(alignment: .bottomTrailing) {
                            decorationsOverlay(decorations: theme.decorations, baseDir: theme.base_dir, alignment: .bottomTrailing, matchAnchors: ["bottom_right", "right"])
                        }
                        .padding(overflow)
                        .fixedSize()
                } else {
                    card.fixedSize()
                }
            }
            .background(
                GeometryReader { geo in
                    Color.clear.preference(key: CandidateCardSizePreferenceKey.self, value: geo.size)
                }
            )
            .onPreferenceChange(CandidateCardSizePreferenceKey.self) { size in
                if size.width > 1 && size.height > 1 {
                    onMeasuredSize?(size)
                }
            }
        }
    }

    private func themeFont(size: Double, weight: Font.Weight, family: String) -> Font {
        let trimmed = family.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty || trimmed == "SF Pro Text" || trimmed == "System" {
            return .system(size: size, weight: weight)
        }
        if trimmed == "New York" {
            return .system(size: size, weight: weight, design: .serif)
        }
        if trimmed == "SF Rounded" {
            return .system(size: size, weight: weight, design: .rounded)
        }
        return .custom(trimmed, size: size)
    }

    private func linearGradient(colors: [String], angleDegrees: Double) -> LinearGradient {
        let rad = angleDegrees * .pi / 180.0
        let dx = cos(rad) * 0.5
        let dy = sin(rad) * 0.5
        return LinearGradient(
            colors: colors.map { Color(hex: $0) },
            startPoint: UnitPoint(x: 0.5 - dx, y: 0.5 - dy),
            endPoint: UnitPoint(x: 0.5 + dx, y: 0.5 + dy)
        )
    }

    private func decorationOverflowInsets(_ decorations: [ThemeDecorationDTO]) -> EdgeInsets {
        var top: CGFloat = 0
        var leading: CGFloat = 0
        var bottom: CGFloat = 0
        var trailing: CGFloat = 0
        for d in decorations {
            switch d.anchor {
            case "top_right":
                top = max(top, CGFloat(max(0, -d.offset_y)))
                trailing = max(trailing, CGFloat(max(0, d.offset_x)))
            case "top_left":
                top = max(top, CGFloat(max(0, -d.offset_y)))
                leading = max(leading, CGFloat(max(0, -d.offset_x)))
            case "bottom_right", "right":
                bottom = max(bottom, CGFloat(max(0, d.offset_y)))
                trailing = max(trailing, CGFloat(max(0, d.offset_x)))
            case "bottom_left":
                bottom = max(bottom, CGFloat(max(0, d.offset_y)))
                leading = max(leading, CGFloat(max(0, -d.offset_x)))
            default:
                break
            }
        }
        return EdgeInsets(top: top, leading: leading, bottom: bottom, trailing: trailing)
    }

    @ViewBuilder
    private func decorationsOverlay(
        decorations: [ThemeDecorationDTO],
        baseDir: String?,
        alignment: Alignment,
        matchAnchors: [String]
    ) -> some View {
        let matched = decorations.filter { matchAnchors.contains($0.anchor) }
        if !matched.isEmpty {
            ZStack(alignment: alignment) {
                ForEach(matched) { dec in
                    if let img = ThemeImageCache.shared.image(named: dec.image, baseDir: baseDir) {
                        Image(nsImage: img)
                            .resizable()
                            .aspectRatio(contentMode: .fit)
                            .frame(width: dec.width, height: dec.height)
                            .opacity(dec.opacity)
                            .offset(x: dec.offset_x, y: dec.offset_y)
                    }
                }
            }
            .allowsHitTesting(false)
        }
    }

    private func shouldRender(slot: LayoutSlotDTO, snap: UiSnapshotDTO) -> Bool {
        switch slot.visible {
        case "always":
            if slot.kind == "candidates" {
                return !snap.candidates.isEmpty
            }
            return true
        case "when_composing":
            return !snap.preedit.isEmpty
        case "when_translation_available":
            // Always show deterministic translation slot (ready / loading / not_found / offline_not_found),
            // and keep an invisible height-matched placeholder while browsing expanded mode if any candidate in
            // this composition uses the translation bar so arrowing across an Emoji/QuickInput never collapses card height!
            return (snap.translation_status != "disabled" || (snap.expanded && reserveTranslationSlot))
                && !snap.candidates.isEmpty
        case "when_learning_info_active":
            return snap.show_learning_card && snap.translation_preview != nil
        default:
            return false
        }
    }

    @ViewBuilder
    private func renderSlot(
        slot: LayoutSlotDTO,
        snap: UiSnapshotDTO,
        layout: ThemeLayoutDTO,
        typo: ThemeTypographyDTO,
        palette: ColorPaletteDTO
    ) -> some View {
        switch slot.kind {
        case "preedit":
            preeditBar(slot: slot, snap: snap, typo: typo, palette: palette)
        case "candidates":
            candidatesSection(slot: slot, snap: snap, layout: layout, typo: typo, palette: palette)
        case "translation_preview":
            if let tr = snap.translation_preview {
                translationPreviewBar(slot: slot, tr: tr, snap: snap, typo: typo, palette: palette)
            } else if snap.translation_status == "disabled" {
                translationPlaceholderBar(slot: slot, typo: typo)
            } else {
                translationStatusHintBar(slot: slot, snap: snap, typo: typo, palette: palette)
            }
        case "learning_card":
            if let tr = snap.translation_preview {
                learningDetailCard(slot: slot, tr: tr, snap: snap, typo: typo, palette: palette)
            }
        case "status_footer":
            statusFooter(snap: snap, typo: typo, palette: palette)
        default:
            EmptyView()
        }
    }

    private func preeditBar(
        slot: LayoutSlotDTO,
        snap: UiSnapshotDTO,
        typo: ThemeTypographyDTO,
        palette: ColorPaletteDTO
    ) -> some View {
        let displayed = snap.display_preedit.isEmpty ? snap.preedit : snap.display_preedit
        let editingMidPinyin = snap.preedit_cursor < snap.preedit.count

        return HStack(spacing: 8) {
            if editingMidPinyin {
                let idx = min(max(0, snap.display_preedit_cursor), displayed.count)
                let splitIdx = displayed.index(displayed.startIndex, offsetBy: idx)
                let leftPart = String(displayed[..<splitIdx])
                let rightPart = String(displayed[splitIdx...])
                HStack(spacing: 0) {
                    Text(leftPart)
                        .font(.system(size: typo.preedit_size, weight: .semibold))
                        .foregroundColor(Color(hex: palette.text_primary))
                    Rectangle()
                        .fill(Color(hex: palette.accent))
                        .frame(width: 1.8, height: typo.preedit_size + 2)
                        .padding(.horizontal, 0.5)
                    Text(rightPart)
                        .font(.system(size: typo.preedit_size, weight: .medium))
                        .foregroundColor(Color(hex: palette.text_secondary))
                }
            } else {
                Text(displayed)
                    .font(.system(size: typo.preedit_size, weight: .medium))
                    .foregroundColor(Color(hex: palette.text_secondary))
            }

            if slot.show_mode_badge {
                let isUStroke = snap.input_mode == "chinese" && (
                    ((snap.pinyin_scheme == "full_pinyin" || snap.pinyin_scheme == "zhineng_abc") && snap.preedit.hasPrefix("u"))
                    || snap.preedit.hasPrefix("uu")
                    || snap.preedit.hasPrefix("u'")
                )
                if snap.input_mode == "english" {
                    badge(
                        text: "EN",
                        bg: palette.highlight_bg,
                        fg: palette.highlight_text,
                        size: typo.index_size
                    )
                } else if isUStroke {
                    badge(
                        text: "笔画/拆字",
                        bg: palette.highlight_bg,
                        fg: palette.highlight_text,
                        size: typo.index_size
                    )
                } else if snap.pinyin_scheme != "full_pinyin" {
                    let spLabel: String = {
                        switch snap.pinyin_scheme {
                        case "xiaohe": return "小鹤"
                        case "microsoft": return "微软"
                        case "ziranma": return "自然码"
                        case "sogou": return "搜狗"
                        case "zhineng_abc": return "ABC双拼"
                        default: return "双拼"
                        }
                    }()
                    badge(
                        text: spLabel,
                        bg: palette.highlight_bg,
                        fg: palette.highlight_text,
                        size: typo.index_size
                    )
                }
                if snap.target_language_focused {
                    badge(
                        text: shortLangCode(snap.learning_target_lang, englishUI: snap.input_mode == "english"),
                        bg: palette.target_badge_bg,
                        fg: palette.target_badge_text,
                        size: typo.index_size
                    )
                }
                if snap.translation_mode == "ai" {
                    badge(
                        text: "AI",
                        bg: palette.ai_badge_bg,
                        fg: palette.ai_badge_text,
                        size: typo.index_size
                    )
                }
                if !snap.network_enabled {
                    badge(
                        text: snap.input_mode == "english" ? "Offline" : "离线",
                        bg: palette.divider,
                        fg: palette.text_secondary,
                        size: typo.index_size
                    )
                }
            }

            Spacer(minLength: 8)

            if snap.total_pages > 1 {
                Text("\(snap.page + 1)/\(snap.total_pages)")
                    .font(.system(size: typo.index_size))
                    .foregroundColor(Color(hex: palette.text_muted))
            }
        }
    }

    @ViewBuilder
    private func candidatesSection(
        slot: LayoutSlotDTO,
        snap: UiSnapshotDTO,
        layout: ThemeLayoutDTO,
        typo: ThemeTypographyDTO,
        palette: ColorPaletteDTO
    ) -> some View {
        if snap.expanded {
            // Apple macOS-style Expanded Multi-Row Candidate Grid:
            // Only the focused row displays 1..N (N <= 9) index numbers and receives digit-key selection.
            // Reserve monospaced index width on inactive rows and pad multi-page final pages to `maxRows`
            // so switching rows/pages NEVER shifts candidate text horizontally or bounces card height!
            let cols = min(9, max(3, snap.grid_columns))
            let total = snap.candidates.count
            let rowCount = max(1, (total + cols - 1) / cols)
            let maxGridRows = min(6, max(2, layout.expanded_grid_max_rows))
            let displayRowCount = snap.total_pages > 1 ? max(rowCount, maxGridRows) : rowCount
            let activeRow = snap.selected_index / cols
            let activeRowStart = activeRow * cols
            let activeRowLen = max(1, min(cols, total - activeRowStart))
            VStack(alignment: .leading, spacing: 4) {
                ForEach(0..<displayRowCount, id: \.self) { rowIdx in
                    let rowStart = rowIdx * cols
                    let rowEnd = min(rowStart + cols, total)
                    let isRowActive = (rowIdx == activeRow)
                    if rowStart < rowEnd {
                        HStack(alignment: .center, spacing: layout.candidate_spacing) {
                            ForEach(rowStart..<rowEnd, id: \.self) { idx in
                                let cand = snap.candidates[idx]
                                candidatePill(
                                    cand: cand,
                                    isSelected: idx == snap.selected_index,
                                    showIndex: slot.show_index,
                                    reserveIndexSpace: true,
                                    typo: typo,
                                    palette: palette,
                                    onTap: { onSelectCandidate?(snap.page * max(1, snap.page_size) + idx) }
                                )
                                .frame(minWidth: 52, alignment: .leading)
                            }
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 4)
                        .padding(.vertical, 2)
                        .background(
                            RoundedRectangle(cornerRadius: 7, style: .continuous)
                                .fill(isRowActive ? Color(hex: palette.highlight_bg).opacity(0.28) : Color.clear)
                        )
                    } else {
                        // Invisible height-matched placeholder row on the trailing page of a multi-page grid
                        HStack(alignment: .center, spacing: layout.candidate_spacing) {
                            Text("　")
                                .font(.system(size: typo.candidate_size))
                                .padding(.horizontal, 6)
                                .padding(.vertical, 3)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 4)
                        .padding(.vertical, 2)
                        .opacity(0)
                        .allowsHitTesting(false)
                    }
                }

                if slot.show_expand_button {
                    HStack(spacing: 8) {
                        Text(
                            snap.input_mode == "english"
                                ? "↑↓ Row · 1-\(activeRowLen) Pick"
                                : "↑↓ 换行 · 1-\(activeRowLen) 选当前行"
                        )
                        .font(.system(size: max(10, typo.index_size - 0.5)))
                        .foregroundColor(Color(hex: palette.text_muted))

                        Spacer()

                        Label(snap.input_mode == "english" ? "Collapse" : "收起", systemImage: "chevron.up")
                            .font(.system(size: typo.index_size))
                            .foregroundColor(Color(hex: palette.text_secondary))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .contentShape(Rectangle())
                            .overlay(FirstMouseClickOverlay { onToggleExpand?() })
                    }
                    .padding(.top, 2)
                }
            }
        } else if snap.orientation == "vertical" {
            VStack(alignment: .leading, spacing: layout.candidate_spacing) {
                ForEach(Array(snap.candidates.enumerated()), id: \.offset) { idx, cand in
                    candidatePill(
                        cand: cand,
                        isSelected: idx == snap.selected_index,
                        showIndex: slot.show_index,
                        typo: typo,
                        palette: palette,
                        onTap: { onSelectCandidate?(snap.page * max(1, snap.page_size) + idx) }
                    )
                }
                if slot.show_expand_button && snap.all_candidate_count > snap.candidates.count {
                    Label(
                        snap.input_mode == "english"
                            ? "More (\(snap.all_candidate_count))"
                            : "展开更多 (\(snap.all_candidate_count))",
                        systemImage: "chevron.down"
                    )
                    .font(.system(size: typo.index_size))
                    .foregroundColor(Color(hex: palette.text_secondary))
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .contentShape(Rectangle())
                    .overlay(FirstMouseClickOverlay { onToggleExpand?() })
                }
            }
        } else {
            VStack(alignment: .leading, spacing: 3) {
                HStack(alignment: .center, spacing: layout.candidate_spacing) {
                    ForEach(Array(snap.candidates.enumerated()), id: \.offset) { idx, cand in
                        candidatePill(
                            cand: cand,
                            isSelected: idx == snap.selected_index,
                            showIndex: slot.show_index,
                            typo: typo,
                            palette: palette,
                            onTap: { onSelectCandidate?(snap.page * max(1, snap.page_size) + idx) }
                        )
                    }
                    if slot.show_expand_button && snap.all_candidate_count > snap.candidates.count {
                        Image(systemName: "chevron.down")
                            .font(.system(size: typo.index_size, weight: .semibold))
                            .foregroundColor(Color(hex: palette.text_secondary))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 4)
                            .contentShape(Rectangle())
                            .overlay(FirstMouseClickOverlay { onToggleExpand?() })
                            .help(snap.input_mode == "english" ? "Show more candidates" : "展开更多候选词")
                    }
                }
                if snap.input_mode == "english" && snap.translation_status == "disabled" {
                    Text("Enter Confirm · Space Insert Space")
                        .font(.system(size: max(10, typo.index_size - 0.5)))
                        .foregroundColor(Color(hex: palette.text_muted))
                        .padding(.top, 1)
                }
            }
        }
    }

    private func candidatePill(
        cand: UiCandidateDTO,
        isSelected: Bool,
        showIndex: Bool,
        reserveIndexSpace: Bool = false,
        typo: ThemeTypographyDTO,
        palette: ColorPaletteDTO,
        onTap: @escaping () -> Void
    ) -> some View {
        HStack(spacing: 4) {
            if showIndex && (cand.index > 0 || reserveIndexSpace) {
                Text(cand.index > 0 ? "\(cand.index)." : "8.")
                    .font(.system(size: typo.index_size, weight: .medium).monospacedDigit())
                    .foregroundColor(
                        isSelected ? Color(hex: palette.highlight_text) : Color(hex: palette.text_muted)
                    )
                    .opacity(cand.index > 0 ? 1 : 0)
            }
            Text(cand.text)
                .font(.system(size: typo.candidate_size, weight: isSelected ? .semibold : .regular))
                .foregroundColor(
                    isSelected ? Color(hex: palette.highlight_text) : Color(hex: palette.text_primary)
                )
            if !cand.annotation.isEmpty {
                Text(cand.annotation)
                    .font(.system(size: typo.index_size, design: cand.annotation.hasPrefix("/") ? .monospaced : .default))
                    .foregroundColor(Color(hex: palette.text_muted))
                    .lineLimit(1)
            }
            if cand.is_in_vocab {
                Text("★")
                    .font(.system(size: typo.index_size))
                    .foregroundColor(Color(hex: palette.vocab_star_active))
            }
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 3)
        .background(
            RoundedRectangle(cornerRadius: 6, style: .continuous)
                .fill(isSelected ? Color(hex: palette.highlight_bg) : Color.clear)
        )
        .contentShape(Rectangle())
        .overlay(FirstMouseClickOverlay(onClick: onTap))
    }

    private func translationPreviewBar(
        slot: LayoutSlotDTO,
        tr: UiTranslationPreviewDTO,
        snap: UiSnapshotDTO,
        typo: ThemeTypographyDTO,
        palette: ColorPaletteDTO
    ) -> some View {
        let isEn = (snap.input_mode == "english")
        let backLabel = isEn ? "← EN" : "← 中文"
        let targetLabel = "→ \(shortLangCode(snap.learning_target_lang, englishUI: isEn))"

        return VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 6) {
                Text(snap.target_language_focused ? backLabel : targetLabel)
                    .font(.system(size: typo.index_size, weight: .semibold))
                    .foregroundColor(Color(hex: palette.target_badge_text))
                    .padding(.horizontal, 5)
                    .padding(.vertical, 2)
                    .background(
                        RoundedRectangle(cornerRadius: 4, style: .continuous)
                            .fill(Color(hex: palette.target_badge_bg))
                    )

                Text(tr.all_translations.prefix(3).joined(separator: " / "))
                    .font(.system(size: typo.translation_size, weight: .medium))
                    .foregroundColor(Color(hex: palette.text_primary))
                    .lineLimit(1)

                if !tr.ipa.isEmpty {
                    Text(tr.ipa)
                        .font(.system(size: typo.ipa_size, design: tr.ipa.hasPrefix("/") ? .monospaced : .default))
                        .foregroundColor(Color(hex: palette.text_secondary))
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                }

                if slot.show_vocab_star {
                    Text(snap.is_current_in_vocab ? "★" : "☆")
                        .font(.system(size: typo.translation_size))
                        .foregroundColor(
                            snap.is_current_in_vocab
                                ? Color(hex: palette.vocab_star_active)
                                : Color(hex: palette.text_muted)
                        )
                }
            }

            if slot.show_shortcut_hint {
                let hintLabel: String = {
                    if isEn {
                        if snap.target_language_focused {
                            return "Enter / Space Confirm · \(snap.tab_shortcut_label) Back · \(snap.vocab_shortcut_label) Save"
                        } else {
                            return "Enter Confirm · Space Insert Space · \(snap.tab_shortcut_label) Switch · \(snap.vocab_shortcut_label) Save"
                        }
                    } else {
                        return "\(snap.tab_shortcut_label) 切换 · \(snap.vocab_shortcut_label) 生词"
                    }
                }()
                Text(hintLabel)
                    .font(.system(size: max(10, typo.index_size - 0.5)))
                    .foregroundColor(Color(hex: palette.text_muted))
            }
        }
        .padding(.top, 2)
    }

    private func translationPlaceholderBar(
        slot: LayoutSlotDTO,
        typo: ThemeTypographyDTO
    ) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 6) {
                Text("→ EN")
                    .font(.system(size: typo.index_size, weight: .semibold))
                    .padding(.horizontal, 5)
                    .padding(.vertical, 2)
                Text("placeholder")
                    .font(.system(size: typo.translation_size, weight: .medium))
            }
            if slot.show_shortcut_hint {
                Text("Tab")
                    .font(.system(size: max(10, typo.index_size - 0.5)))
            }
        }
        .padding(.top, 2)
        .opacity(0)
        .allowsHitTesting(false)
    }

    private func translationStatusHintBar(
        slot: LayoutSlotDTO,
        snap: UiSnapshotDTO,
        typo: ThemeTypographyDTO,
        palette: ColorPaletteDTO
    ) -> some View {
        let isEn = (snap.input_mode == "english")
        let hintText: String
        switch snap.translation_status {
        case "loading":
            hintText = isEn ? "Translating..." : "正在查询翻译..."
        case "offline_not_found":
            hintText = isEn ? "Not in local dictionary (Offline)" : "本地词典未收录（离线模式）"
        default:
            hintText = isEn ? "No translation found" : "未找到该词翻译"
        }

        return VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 6) {
                Text("→ \(shortLangCode(snap.learning_target_lang, englishUI: isEn))")
                    .font(.system(size: typo.index_size, weight: .semibold))
                    .foregroundColor(Color(hex: palette.text_secondary))
                    .padding(.horizontal, 5)
                    .padding(.vertical, 2)
                    .background(
                        RoundedRectangle(cornerRadius: 4, style: .continuous)
                            .fill(Color(hex: palette.divider))
                    )
                Text(hintText)
                    .font(.system(size: typo.translation_size))
                    .foregroundColor(Color(hex: palette.text_muted))
                    .lineLimit(1)
            }
            if slot.show_shortcut_hint {
                if isEn {
                    Text("Enter Confirm · Space Insert Space")
                        .font(.system(size: max(10, typo.index_size - 0.5)))
                        .foregroundColor(Color(hex: palette.text_muted))
                } else {
                    Text("\(snap.tab_shortcut_label) 切换 · \(snap.vocab_shortcut_label) 生词")
                        .font(.system(size: max(10, typo.index_size - 0.5)))
                        .foregroundColor(Color(hex: palette.text_muted).opacity(0.55))
                }
            }
        }
        .padding(.top, 2)
    }

    private func learningDetailCard(
        slot: LayoutSlotDTO,
        tr: UiTranslationPreviewDTO,
        snap: UiSnapshotDTO,
        typo: ThemeTypographyDTO,
        palette: ColorPaletteDTO
    ) -> some View {
        let isEn = (snap.input_mode == "english")
        return VStack(alignment: .leading, spacing: 3) {
            Rectangle()
                .fill(Color(hex: palette.divider))
                .frame(height: 1)
                .padding(.bottom, 2)

            HStack(spacing: 6) {
                if slot.show_pos && !tr.pos.isEmpty {
                    Text(tr.pos)
                        .font(.system(size: typo.index_size, weight: .semibold))
                        .foregroundColor(Color(hex: palette.accent))
                }
                if slot.show_ipa && !tr.ipa.isEmpty {
                    Text(tr.ipa)
                        .font(.system(size: typo.ipa_size, design: tr.ipa.hasPrefix("/") ? .monospaced : .default))
                        .foregroundColor(Color(hex: palette.text_secondary))
                }
                if slot.show_meaning && !tr.meaning.isEmpty {
                    Text(tr.meaning)
                        .font(.system(size: typo.detail_size))
                        .foregroundColor(Color(hex: palette.text_primary))
                        .lineLimit(1)
                }
            }

            if slot.show_example && !tr.example.isEmpty {
                Text("“\(tr.example)”")
                    .font(.system(size: typo.index_size).italic())
                    .foregroundColor(Color(hex: palette.text_secondary))
                    .lineLimit(2)
            }

            if let polished = tr.polished, !polished.isEmpty {
                Text("\(isEn ? "AI Polish:" : "AI 润色：") \(polished)")
                    .font(.system(size: typo.detail_size, weight: .medium))
                    .foregroundColor(Color(hex: palette.ai_badge_text))
            }
            if let note = tr.grammar_note, !note.isEmpty {
                Text("\(isEn ? "Grammar:" : "语法提示：") \(note)")
                    .font(.system(size: typo.index_size))
                    .foregroundColor(Color(hex: palette.text_secondary))
            }
        }
        .frame(maxWidth: 440, alignment: .leading)
    }

    private func statusFooter(
        snap: UiSnapshotDTO,
        typo: ThemeTypographyDTO,
        palette: ColorPaletteDTO
    ) -> some View {
        let isEn = (snap.input_mode == "english")
        return HStack(spacing: 8) {
            Text(isEn ? "EN" : "中")
            Text("·")
            Text(snap.translation_mode == "ai" ? "AI" : (isEn ? "Standard" : "传统"))
            if let tr = snap.translation_preview {
                Text("·")
                Text(tr.provider_id)
            }
        }
        .font(.system(size: max(10, typo.index_size - 1)))
        .foregroundColor(Color(hex: palette.text_muted))
    }

    private func shortLangCode(_ code: String, englishUI: Bool = false) -> String {
        switch code.lowercased() {
        case "zh-cn", "zh-hans": return englishUI ? "ZH" : "中文"
        case "zh-tw", "zh-hant": return englishUI ? "ZH-TW" : "繁中"
        case "en": return "EN"
        case "ja": return englishUI ? "JA" : "日语"
        case "ko": return englishUI ? "KO" : "韩语"
        case "fr": return englishUI ? "FR" : "法语"
        case "de": return englishUI ? "DE" : "德语"
        case "es": return englishUI ? "ES" : "西语"
        case "ru": return englishUI ? "RU" : "俄语"
        default: return code.uppercased()
        }
    }

    private func badge(text: String, bg: String, fg: String, size: Double) -> some View {
        Text(text)
            .font(.system(size: size, weight: .semibold))
            .foregroundColor(Color(hex: fg))
            .padding(.horizontal, 5)
            .padding(.vertical, 1.5)
            .background(
                RoundedRectangle(cornerRadius: 4, style: .continuous)
                    .fill(Color(hex: bg))
            )
    }
}

/// AppKit-native transparent click overlay that guarantees first-mouse clicks work inside
/// a `LSBackgroundOnly` non-activating `NSPanel` (where SwiftUI `.onTapGesture` / `Button`
/// ignore clicks because `NSApp.isActive == false` and `window.isKeyWindow == false`).
struct FirstMouseClickOverlay: NSViewRepresentable {
    let onClick: () -> Void

    func makeNSView(context: Context) -> FirstMouseClickNSView {
        let view = FirstMouseClickNSView()
        view.setContentHuggingPriority(.defaultLow, for: .horizontal)
        view.setContentHuggingPriority(.defaultLow, for: .vertical)
        view.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        view.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
        view.onClick = onClick
        return view
    }

    func updateNSView(_ nsView: FirstMouseClickNSView, context: Context) {
        nsView.onClick = onClick
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: FirstMouseClickNSView, context: Context) -> CGSize? {
        proposal.replacingUnspecifiedDimensions(by: .zero)
    }
}

final class FirstMouseClickNSView: NSView {
    var onClick: (() -> Void)?

    override var intrinsicContentSize: NSSize {
        NSSize(width: NSView.noIntrinsicMetric, height: NSView.noIntrinsicMetric)
    }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    override func mouseDown(with event: NSEvent) {
        onClick?()
    }

    override func resetCursorRects() {
        super.resetCursorRects()
        addCursorRect(bounds, cursor: .pointingHand)
    }
}
