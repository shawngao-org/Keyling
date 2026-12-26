import Cocoa
import InputMethodKit
import SwiftUI

/// Non-activating floating NSPanel that never steals focus from the active application.
final class NonActivatingCandidatePanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}

/// Plain AppKit container view that accepts first-mouse clicks and gives us 100% deterministic
/// geometry control without AppKit/Auto Layout fighting manual `panel.setFrame(...)` on macOS 13–15.
final class FirstMouseContainerView: NSView {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }
}

/// NSHostingView subclass that accepts first-mouse clicks inside a non-activating LSBackgroundOnly panel.
/// Retained for fixed-size panels such as `ClipboardPanelManager`.
final class FirstMouseHostingView<Content: View>: NSHostingView<Content> {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }
}

final class CandidateWindowManager {
    static let shared = CandidateWindowManager()

    private let panel: NonActivatingCandidatePanel
    private let containerView: FirstMouseContainerView
    /// Use `NSHostingController` (with `sizingOptions = []`, NOT bound to `panel.contentViewController`)
    /// so `sizeThatFits(in:)` evaluates SwiftUI's `ViewGraph` layout **synchronously** on macOS 13, 14, 15, AND 26!
    /// (`NSHostingView.fittingSize` returns stale/wrong cached Auto Layout sizes on macOS 13–15 when `sizingOptions = []`.)
    private let hostingController: NSHostingController<FlexibleCandidateView>
    private var currentSnapshot: UiSnapshotDTO?
    private var currentTheme: ThemeDefinitionDTO?
    private var lastAnchorRect: NSRect = .zero
    private var hasSessionAnchor: Bool = false
    private var lastAppliedSize: NSSize = .zero
    private var lastAppliedCornerRadius: Double = -1
    private var lastAppliedHasDecorations: Bool?
    private var lockedAboveCursor: Bool?
    /// Dedicated sticky above/below lock for expanded multi-row candidate mode so taller expanded grids
    /// decide their side ONCE upon expanding and NEVER flip-flop above/below the cursor across rows or pages.
    private var expandedLockedAboveCursor: Bool?
    /// Stabilized card size floor while navigating inside expanded mode for the current `preedit`,
    /// preventing async translations or partial rows from shrinking/bouncing the floating panel frame.
    private var expandedStabilizedSize: NSSize = .zero
    private var expandedPreeditKey: String = ""
    private var sessionUsedTranslationSlot: Bool = false
    private var activeClientIsHighOverlay: Bool = false
    private var toastHideWorkItem: DispatchWorkItem?
    private var isAdjustingFrame = false

    static var defaultNormalPanelLevel: NSWindow.Level {
        NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.popUpMenuWindow)) + 3)
    }

    var onSelectCandidate: ((Int) -> Void)?
    var onToggleExpand: (() -> Void)?

    private init() {
        panel = NonActivatingCandidatePanel(
            contentRect: NSRect(x: 0, y: 0, width: 220, height: 52),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        panel.isOpaque = false
        panel.backgroundColor = .clear
        // Use native macOS window compositor shadow (zero rectangular clipping around rounded corners)
        panel.hasShadow = true
        // IMPORTANT: `isFloatingPanel = true` resets `panel.level` to `.floating` (3) in AppKit,
        // so it MUST be set BEFORE assigning `panel.level`!
        panel.isFloatingPanel = true
        panel.becomesKeyOnlyIfNeeded = true
        panel.hidesOnDeactivate = false
        // Default to `.popUpMenuWindow + 3` (104) for normal windows — rock-solid across all macOS Spaces,
        // Full-Screen apps, and Screen Lock / Unlock, and dynamically elevated to 1005+ ONLY when the active
        // client itself sits on a screenshot/popup overlay (`resolveWindowLevel`).
        panel.level = Self.defaultNormalPanelLevel
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        panel.ignoresMouseEvents = false

        containerView = FirstMouseContainerView(frame: NSRect(x: 0, y: 0, width: 220, height: 52))
        containerView.wantsLayer = true
        containerView.layer?.backgroundColor = NSColor.clear.cgColor
        containerView.translatesAutoresizingMaskIntoConstraints = true
        containerView.autoresizingMask = [.width, .height]

        hostingController = NSHostingController(
            rootView: FlexibleCandidateView(
                snapshot: nil,
                theme: nil,
                onSelectCandidate: nil,
                onToggleExpand: nil,
                onMeasuredSize: nil
            )
        )
        // CRITICAL for macOS 13–15: disable automatic AppKit window-sizing constraints so SwiftUI
        // never fights `panel.setFrame(...)`, while `sizeThatFits(in:)` still queries ViewGraph synchronously.
        hostingController.sizingOptions = []
        let hostedView = hostingController.view
        hostedView.wantsLayer = true
        hostedView.layer?.backgroundColor = NSColor.clear.cgColor
        hostedView.translatesAutoresizingMaskIntoConstraints = true
        hostedView.autoresizingMask = []
        hostedView.frame = containerView.bounds

        containerView.addSubview(hostedView)
        panel.contentView = containerView
    }

    func update(snapshot: UiSnapshotDTO, theme: ThemeDefinitionDTO, client: Any?, anchorMoved: Bool = false) {
        toastHideWorkItem?.cancel()
        toastHideWorkItem = nil

        let prevPreedit = currentSnapshot?.preedit ?? ""
        let preeditChanged = (prevPreedit != snapshot.preedit)
        let prevShowLearningCard = currentSnapshot?.show_learning_card ?? false
        let wasComposing = !prevPreedit.isEmpty
        let wasVisible = panel.isVisible

        currentTheme = theme
        currentSnapshot = snapshot

        guard snapshot.visible else {
            hide()
            return
        }

        if snapshot.preedit.isEmpty {
            sessionUsedTranslationSlot = false
            expandedLockedAboveCursor = nil
            expandedStabilizedSize = .zero
            expandedPreeditKey = ""
        } else {
            if snapshot.translation_status != "disabled" {
                sessionUsedTranslationSlot = true
            }
            if !snapshot.expanded {
                expandedLockedAboveCursor = nil
                expandedStabilizedSize = .zero
                expandedPreeditKey = ""
            } else if expandedPreeditKey != snapshot.preedit || prevShowLearningCard != snapshot.show_learning_card {
                expandedStabilizedSize = .zero
                expandedPreeditKey = snapshot.preedit
            }
        }

        // Reuse `lastAnchorRect` throughout candidate navigation (`↑`/`↓`/`←`/`→`/expand/collapse where `!preeditChanged`)
        // and after the 2nd typed character (`snapshot.preedit.count > 2`).
        // Only re-query XPC caret bounds at session start, after partial commit (`anchorMoved`), or when typing
        // the 2nd character (`preeditChanged && snapshot.preedit.count <= 2`) so Chromium/Electron/JetBrains
        // async renderer bounds settle accurately without ever jumping during expanded row selection!
        let needsEarlyCaretRefresh = preeditChanged && snapshot.preedit.count <= 2
        let isContinuingComposition = !anchorMoved
            && !needsEarlyCaretRefresh
            && hasSessionAnchor
            && wasVisible
            && wasComposing
            && !snapshot.preedit.isEmpty
        if !isContinuingComposition {
            let levelInfo = Self.resolveWindowLevel(for: client)
            activeClientIsHighOverlay = levelInfo.isHighOverlay
            if panel.level != levelInfo.level {
                panel.level = levelInfo.level
            }

            if let client = client, let resolved = Self.resolveValidAnchorRect(from: client) {
                lastAnchorRect = resolved
                hasSessionAnchor = !snapshot.preedit.isEmpty
            } else if !hasSessionAnchor || !Self.isValidAnchorRect(lastAnchorRect) {
                let mouse = NSEvent.mouseLocation
                lastAnchorRect = NSRect(x: mouse.x, y: mouse.y, width: 1, height: 18)
                hasSessionAnchor = false
            }
        }

        syncRootViewAndLayout(snapshot: snapshot, theme: theme, wasVisible: wasVisible)
        panel.orderFrontRegardless()

        // Auto-dismiss standalone toast notifications (e.g. 中文 / EN switch badge) after 0.9s
        if snapshot.preedit.isEmpty && snapshot.status_toast != nil {
            let work = DispatchWorkItem { [weak self] in
                guard let self = self else { return }
                if self.currentSnapshot?.preedit.isEmpty == true {
                    self.hide()
                }
            }
            toastHideWorkItem = work
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.9, execute: work)
        }
    }

    func updateAsync(snapshot: UiSnapshotDTO, theme: ThemeDefinitionDTO) {
        let wasVisible = panel.isVisible
        currentTheme = theme
        currentSnapshot = snapshot
        if !snapshot.visible {
            hide()
            return
        }
        if snapshot.translation_status != "disabled" {
            sessionUsedTranslationSlot = true
        }
        syncRootViewAndLayout(snapshot: snapshot, theme: theme, wasVisible: wasVisible)
        if !panel.isVisible {
            panel.orderFrontRegardless()
        }
    }

    func resetAfterWakeOrUnlock() {
        hide()
        if panel.level != Self.defaultNormalPanelLevel {
            panel.level = Self.defaultNormalPanelLevel
        }
    }

    func hide() {
        toastHideWorkItem?.cancel()
        toastHideWorkItem = nil
        lockedAboveCursor = nil
        expandedLockedAboveCursor = nil
        expandedStabilizedSize = .zero
        expandedPreeditKey = ""
        sessionUsedTranslationSlot = false
        hasSessionAnchor = false
        lastAnchorRect = .zero
        activeClientIsHighOverlay = false
        lastAppliedSize = .zero
        currentSnapshot = nil
        panel.orderOut(nil)
    }

    private func layoutBounds(for screen: NSScreen?) -> NSRect {
        guard let screen = screen else {
            return NSRect(x: 0, y: 0, width: 1440, height: 900)
        }
        // Full-screen screenshot overlays (QQ / WeChat / Snipaste) cover the menu bar and Dock;
        // use the full screen frame so annotations near screen edges stay anchored to the caret.
        if activeClientIsHighOverlay {
            return screen.frame.insetBy(dx: 6, dy: 6)
        }
        return screen.visibleFrame
    }

    private func syncRootViewAndLayout(snapshot: UiSnapshotDTO, theme: ThemeDefinitionDTO, wasVisible: Bool) {
        let selectCb = onSelectCandidate
        let expandCb = onToggleExpand
        let activeMinCardSize: CGSize = (snapshot.expanded && !snapshot.preedit.isEmpty)
            ? CGSize(width: expandedStabilizedSize.width, height: expandedStabilizedSize.height)
            : .zero
        hostingController.rootView = FlexibleCandidateView(
            snapshot: snapshot,
            theme: theme,
            onSelectCandidate: selectCb,
            onToggleExpand: expandCb,
            reserveTranslationSlot: sessionUsedTranslationSlot,
            minCardSize: activeMinCardSize,
            onMeasuredSize: { [weak self] measured in
                self?.handleMeasuredContentSize(measured)
            }
        )

        let screen = Self.screenFor(anchor: lastAnchorRect)
        let visibleFrame = layoutBounds(for: screen)
        let maxW = max(240, visibleFrame.width - 16)
        let maxH = max(120, visibleFrame.height - 16)

        // Synchronous SwiftUI ViewGraph measurement — works identically on macOS 13, 14, 15, and 26!
        var fit = hostingController.sizeThatFits(in: CGSize(width: maxW, height: maxH))
        if !fit.width.isFinite || !fit.height.isFinite || fit.width < 8 || fit.height < 8 {
            hostingController.view.layoutSubtreeIfNeeded()
            fit = hostingController.view.fittingSize
        }

        let stabilizedFit = stabilizedSizeForCurrentMode(rawFittingSize: fit, snapshot: snapshot)
        // If `expandedStabilizedSize` just grew to a new high-water mark, push `minCardSize` into `rootView`
        // so the frosted card background itself always fills `stabilizedFit` from `.topLeading` with zero centering shift!
        if snapshot.expanded && !snapshot.preedit.isEmpty &&
            (stabilizedFit.width > activeMinCardSize.width || stabilizedFit.height > activeMinCardSize.height) {
            hostingController.rootView = FlexibleCandidateView(
                snapshot: snapshot,
                theme: theme,
                onSelectCandidate: selectCb,
                onToggleExpand: expandCb,
                reserveTranslationSlot: sessionUsedTranslationSlot,
                minCardSize: CGSize(width: stabilizedFit.width, height: stabilizedFit.height),
                onMeasuredSize: { [weak self] measured in
                    self?.handleMeasuredContentSize(measured)
                }
            )
        }
        let hasDecorations = !theme.decorations.isEmpty && !snapshot.preedit.isEmpty
        applyFrame(
            fittingSize: stabilizedFit,
            isExpanded: snapshot.expanded,
            expectedExpandedHeight: Self.estimateFullExpandedHeight(snapshot: snapshot, theme: theme, currentFitHeight: stabilizedFit.height),
            cornerRadius: theme.layout.corner_radius,
            hasDecorations: hasDecorations,
            forceShadowRefresh: !wasVisible
        )
    }

    /// Secondary safety net for macOS 13–15: if SwiftUI's actual rendered GeometryReader card size
    /// differs from the synchronous `sizeThatFits` estimate (e.g. CJK/IPA font fallback or async image load),
    /// immediately resize the panel to match so content is NEVER clipped on any edge.
    private func handleMeasuredContentSize(_ measured: CGSize) {
        guard !isAdjustingFrame,
              measured.width.isFinite && measured.height.isFinite,
              measured.width > 1 && measured.height > 1,
              let curSnap = currentSnapshot else { return }
        let stabilized = stabilizedSizeForCurrentMode(rawFittingSize: measured, snapshot: curSnap)
        guard abs(stabilized.width - lastAppliedSize.width) >= 1
                || abs(stabilized.height - lastAppliedSize.height) >= 1 else { return }
        DispatchQueue.main.async { [weak self] in
            guard let self = self,
                  !self.isAdjustingFrame,
                  let snap = self.currentSnapshot,
                  let theme = self.currentTheme,
                  snap.visible else { return }
            let latestStabilized = self.stabilizedSizeForCurrentMode(rawFittingSize: measured, snapshot: snap)
            guard abs(latestStabilized.width - self.lastAppliedSize.width) >= 1
                    || abs(latestStabilized.height - self.lastAppliedSize.height) >= 1 else { return }
            let hasDecorations = !theme.decorations.isEmpty && !snap.preedit.isEmpty
            self.applyFrame(
                fittingSize: latestStabilized,
                isExpanded: snap.expanded,
                expectedExpandedHeight: Self.estimateFullExpandedHeight(snapshot: snap, theme: theme, currentFitHeight: latestStabilized.height),
                cornerRadius: theme.layout.corner_radius,
                hasDecorations: hasDecorations,
                forceShadowRefresh: true
            )
        }
    }

    /// Prevents the expanded candidate grid from shrinking or oscillating horizontally/vertically while
    /// browsing across rows or pages of the same composition.
    private func stabilizedSizeForCurrentMode(rawFittingSize: CGSize, snapshot: UiSnapshotDTO) -> NSSize {
        let clamped = clampedPanelSize(for: rawFittingSize)
        guard snapshot.expanded, !snapshot.preedit.isEmpty else {
            return clamped
        }
        let merged = NSSize(
            width: max(clamped.width, expandedStabilizedSize.width),
            height: max(clamped.height, expandedStabilizedSize.height)
        )
        expandedStabilizedSize = merged
        return merged
    }

    private static func estimateFullExpandedHeight(
        snapshot: UiSnapshotDTO,
        theme: ThemeDefinitionDTO,
        currentFitHeight: CGFloat
    ) -> CGFloat {
        let maxRows = CGFloat(min(6, max(2, theme.layout.expanded_grid_max_rows)))
        let rowHeightEstimate = CGFloat(theme.typography.candidate_size + 14)
        let chromeEstimate = CGFloat(
            theme.layout.padding.top
                + theme.layout.padding.bottom
                + theme.typography.preedit_size
                + (snapshot.translation_status != "disabled" ? (theme.typography.translation_size + theme.typography.index_size + 26) : 12)
                + 36
        )
        return max(currentFitHeight, ceil(maxRows * rowHeightEstimate + chromeEstimate))
    }

    private func clampedPanelSize(for fittingSize: CGSize) -> NSSize {
        let screen = Self.screenFor(anchor: lastAnchorRect)
        let visibleFrame = layoutBounds(for: screen)
        let maxW = max(240, visibleFrame.width - 16)
        let maxH = max(120, visibleFrame.height - 16)
        return NSSize(
            width: min(maxW, max(64, ceil(fittingSize.width))),
            height: min(maxH, max(28, ceil(fittingSize.height)))
        )
    }

    private func applyFrame(
        fittingSize: NSSize,
        isExpanded: Bool,
        expectedExpandedHeight: CGFloat,
        cornerRadius: Double,
        hasDecorations: Bool,
        forceShadowRefresh: Bool = false
    ) {
        guard fittingSize.width.isFinite && fittingSize.height.isFinite else { return }
        let screen = Self.screenFor(anchor: lastAnchorRect)
        let visibleFrame = layoutBounds(for: screen)
        let size = clampedPanelSize(for: fittingSize)

        let origin = computeClampedOrigin(
            anchor: lastAnchorRect,
            panelSize: size,
            visibleFrame: visibleFrame,
            isExpanded: isExpanded,
            expectedExpandedHeight: expectedExpandedHeight
        )

        isAdjustingFrame = true
        defer { isAdjustingFrame = false }

        let sizeChanged = abs(size.width - lastAppliedSize.width) >= 1
            || abs(size.height - lastAppliedSize.height) >= 1
        let targetFrame = NSRect(origin: origin, size: size)
        if panel.frame != targetFrame {
            panel.setFrame(targetFrame, display: true)
        }
        let targetBounds = NSRect(origin: .zero, size: size)
        if containerView.frame != targetBounds {
            containerView.frame = targetBounds
        }
        let hostedView = hostingController.view
        if hostedView.frame != targetBounds {
            hostedView.frame = targetBounds
        }
        hostedView.layoutSubtreeIfNeeded()

        if lastAppliedHasDecorations != hasDecorations || lastAppliedCornerRadius != cornerRadius {
            if hasDecorations {
                containerView.layer?.cornerRadius = 0
                containerView.layer?.masksToBounds = false
            } else {
                containerView.layer?.cornerRadius = CGFloat(cornerRadius)
                containerView.layer?.masksToBounds = true
            }
            lastAppliedHasDecorations = hasDecorations
            lastAppliedCornerRadius = cornerRadius
        }
        // Only invalidate WindowServer offscreen shadow when geometry or visibility actually changed
        if sizeChanged || forceShadowRefresh {
            lastAppliedSize = size
            panel.invalidateShadow()
        }
    }

    private func computeClampedOrigin(
        anchor: NSRect,
        panelSize: NSSize,
        visibleFrame: NSRect,
        isExpanded: Bool,
        expectedExpandedHeight: CGFloat
    ) -> NSPoint {
        let result = Self.resolveStickyOrigin(
            anchor: anchor,
            panelSize: panelSize,
            visibleFrame: visibleFrame,
            isExpanded: isExpanded,
            expectedExpandedHeight: expectedExpandedHeight,
            collapsedLockedAbove: lockedAboveCursor,
            expandedLockedAbove: expandedLockedAboveCursor
        )
        lockedAboveCursor = result.collapsedLockedAbove
        expandedLockedAboveCursor = result.expandedLockedAbove
        return result.origin
    }

    /// Pure deterministic placement solver with separate collapsed & expanded sticky side locks.
    /// Guarantees that once expanded mode chooses above-caret or below-caret placement, navigating across
    /// rows, pages, or async translation updates can NEVER flip-flop the candidate box across the caret.
    static func resolveStickyOrigin(
        anchor: NSRect,
        panelSize: NSSize,
        visibleFrame: NSRect,
        isExpanded: Bool,
        expectedExpandedHeight: CGFloat,
        collapsedLockedAbove: Bool?,
        expandedLockedAbove: Bool?
    ) -> (origin: NSPoint, collapsedLockedAbove: Bool?, expandedLockedAbove: Bool?) {
        let effectiveHeight = max(anchor.height, 18)
        let anchorBottomY = anchor.origin.y
        let anchorTopY = anchor.origin.y + effectiveHeight
        let minY = visibleFrame.minY + 6
        let maxY = visibleFrame.maxY - 6

        // Exact vertical clearance available strictly below (`anchorBottomY - 6`) vs strictly above (`anchorTopY + 6`)
        let availBelow = (anchorBottomY - 6) - minY
        let availAbove = maxY - (anchorTopY + 6)

        var nextCollapsedLock = collapsedLockedAbove
        var nextExpandedLock = expandedLockedAbove

        let placeAbove: Bool
        if isExpanded {
            let reqH = max(panelSize.height, expectedExpandedHeight)
            if nextExpandedLock == nil {
                let preferredAbove = nextCollapsedLock ?? false
                if !preferredAbove {
                    if reqH <= availBelow {
                        nextExpandedLock = false
                    } else if availAbove > availBelow {
                        nextExpandedLock = true
                    } else {
                        nextExpandedLock = false
                    }
                } else {
                    if reqH <= availAbove {
                        nextExpandedLock = true
                    } else if availBelow > availAbove {
                        nextExpandedLock = false
                    } else {
                        nextExpandedLock = true
                    }
                }
            }

            // One-way overflow latch: if an expanded card grows (e.g. learning detail card) and no longer fits
            // on the initial side while the opposite side clearly has more room, latch permanently to that side
            // so shorter subsequent rows NEVER flip back!
            if nextExpandedLock == false && panelSize.height > availBelow && availAbove > availBelow {
                nextExpandedLock = true
            } else if nextExpandedLock == true && panelSize.height > availAbove && availBelow > availAbove {
                nextExpandedLock = false
            }
            placeAbove = nextExpandedLock ?? false
        } else {
            nextExpandedLock = nil
            if nextCollapsedLock == nil {
                let initialReq = max(124, panelSize.height)
                nextCollapsedLock = (initialReq > availBelow && availAbove > availBelow)
            }
            if nextCollapsedLock == false && panelSize.height > availBelow && availAbove > availBelow {
                nextCollapsedLock = true
            } else if nextCollapsedLock == true && panelSize.height > availAbove && availBelow > availAbove {
                nextCollapsedLock = false
            }
            placeAbove = nextCollapsedLock ?? false
        }

        // Compute Y strictly on the chosen side of the caret — NEVER cross to the opposite side of the caret!
        let y: CGFloat
        if placeAbove {
            let idealAboveY = anchorTopY + 6
            if idealAboveY + panelSize.height <= maxY {
                y = idealAboveY
            } else {
                y = max(minY, max(anchorTopY + 2, maxY - panelSize.height))
            }
        } else {
            let idealBelowY = anchorBottomY - panelSize.height - 6
            if idealBelowY >= minY {
                y = idealBelowY
            } else {
                y = minY
            }
        }

        var x = anchor.origin.x
        if x + panelSize.width > visibleFrame.maxX - 8 {
            x = visibleFrame.maxX - panelSize.width - 8
        }
        if x < visibleFrame.minX + 8 {
            x = visibleFrame.minX + 8
        }
        return (
            origin: NSPoint(x: floor(x), y: floor(y)),
            collapsedLockedAbove: nextCollapsedLock,
            expandedLockedAbove: nextExpandedLock
        )
    }

    // MARK: - Window Level Resolution (Normal Spaces + Screenshot Overlays)

    /// Adaptive `NSWindow.Level` resolver:
    /// - For normal application windows (`clientLevel < popUpMenuWindow`, i.e. `< 101`), uses `.popUpMenuWindow + 3` (`104`),
    ///   staying completely out of macOS WindowServer's `CGShieldingWindowLevel()` lock-screen shield band so the panel
    ///   NEVER gets suppressed across Full-Screen Spaces, dual monitors, or Screen Lock / Unlock.
    /// - When the host client itself sits at an overlay level (`>= 101`, such as QQ/WeChat screenshot annotation canvas at `101`
    ///   with toolbar at `1000` `.screenSaverWindow`, or Spotlight/Raycast overlays), dynamically elevates above `.screenSaverWindow`
    ///   (`max(1005, clientLevel + 2)`) so inline annotations always see the candidate panel.
    static func resolveWindowLevel(for client: Any?) -> (level: NSWindow.Level, isHighOverlay: Bool) {
        let normalLevel = Int64(CGWindowLevelForKey(.popUpMenuWindow)) + 3
        let popUpThreshold = Int64(CGWindowLevelForKey(.popUpMenuWindow))
        let screenSaverFloor = Int64(CGWindowLevelForKey(.screenSaverWindow)) + 5
        let maxAllowed = Int64(CGWindowLevelForKey(.maximumWindow)) - 2

        var clientLevel: Int64 = 0
        if let textInput = client as? IMKTextInput {
            clientLevel = Int64(textInput.windowLevel())
        }
        if clientLevel >= popUpThreshold {
            let elevated = min(maxAllowed, max(screenSaverFloor, clientLevel + 2))
            return (
                level: NSWindow.Level(rawValue: Int(elevated)),
                isHighOverlay: true
            )
        }
        return (
            level: NSWindow.Level(rawValue: Int(normalLevel)),
            isHighOverlay: false
        )
    }

    // MARK: - Shared Caret Anchor & Multi-Display Resolution

    static func resolveValidAnchorRect(from client: Any?) -> NSRect? {
        guard let textInput = client as? IMKTextInput else { return nil }

        // 1. Primary IMK API: `attributes(forCharacterIndex: 0, lineHeightRectangle:)`
        //    In InputMethodKit, index 0 here is relative to the active marked composition,
        //    whereas `firstRect(forCharacterRange:)` uses absolute document offsets!
        var rectAttr = NSRect.zero
        _ = textInput.attributes(forCharacterIndex: 0, lineHeightRectangle: &rectAttr)
        if isValidAnchorRect(rectAttr) && rectAttr.height <= 240 {
            return normalizeAnchorRect(rectAttr)
        }

        // 2. Fallback using the actual markedRange / selectedRange document offset (NEVER hardcoded 0 first!)
        var actual = NSRange(location: 0, length: 0)
        let marked = textInput.markedRange()
        if marked.location != NSNotFound {
            let rectMarked = textInput.firstRect(
                forCharacterRange: NSRange(location: marked.location, length: 0),
                actualRange: &actual
            )
            if isValidAnchorRect(rectMarked) && rectMarked.height <= 240 {
                return normalizeAnchorRect(rectMarked)
            }
        }

        let sel = textInput.selectedRange()
        if sel.location != NSNotFound {
            let rectSel = textInput.firstRect(
                forCharacterRange: NSRange(location: sel.location, length: 0),
                actualRange: &actual
            )
            if isValidAnchorRect(rectSel) && rectSel.height <= 240 {
                return normalizeAnchorRect(rectSel)
            }
        }

        // 3. Fallback to `attributes` even if reported height was tall, or `firstRect(0, 0)` only as last resort
        if isValidAnchorRect(rectAttr) {
            return normalizeAnchorRect(rectAttr)
        }

        let rect0 = textInput.firstRect(forCharacterRange: NSRange(location: 0, length: 0), actualRange: &actual)
        if isValidAnchorRect(rect0) {
            return normalizeAnchorRect(rect0)
        }

        return nil
    }

    static func isValidAnchorRect(_ rect: NSRect) -> Bool {
        guard rect.origin.x.isFinite && rect.origin.y.isFinite
                && rect.size.width.isFinite && rect.size.height.isFinite else {
            return false
        }
        // Reject uninitialized `(0, 0)` degenerate origin returned by Electron/Qt before caret metrics are ready,
        // while preserving valid negative coordinates on secondary displays positioned left/below the primary display.
        if abs(rect.origin.x) <= 1 && abs(rect.origin.y) <= 1 {
            return false
        }
        let screens = NSScreen.screens
        // On multi-monitor setups, uninitialized widget-local coordinates like `(12, 24)` on a secondary display
        // (`x < 0`) accidentally fall inside the primary display's bottom-left `(0, 0, W, H)` corner, stranding the
        // candidate panel on the wrong monitor! Reject near-zero `(0..36, 0..36)` zero-width rects when the mouse
        // cursor is clearly on a different display.
        if screens.count > 1
            && rect.origin.x >= 0 && rect.origin.x <= 36
            && rect.origin.y >= 0 && rect.origin.y <= 36
            && rect.size.width <= 1 {
            let mouse = NSEvent.mouseLocation
            if let mouseScreen = screens.first(where: { $0.frame.contains(mouse) }),
               !mouseScreen.frame.insetBy(dx: -8, dy: -8).contains(rect.origin) {
                return false
            }
        }
        // Ensure point lies within or reasonably near at least one connected screen
        for s in screens {
            if s.frame.insetBy(dx: -80, dy: -80).contains(rect.origin) {
                return true
            }
        }
        return false
    }

    private static func normalizeAnchorRect(_ rect: NSRect) -> NSRect {
        NSRect(
            x: rect.origin.x,
            y: rect.origin.y,
            width: max(rect.width, 1),
            height: rect.height > 0 ? min(rect.height, 160) : 18
        )
    }

    static func screenFor(anchor: NSRect) -> NSScreen? {
        if let exact = NSScreen.screens.first(where: { $0.frame.insetBy(dx: -2, dy: -2).contains(anchor.origin) }) {
            return exact
        }
        if let intersecting = NSScreen.screens.first(where: { $0.frame.intersects(anchor) }) {
            return intersecting
        }
        // Fallback: pick the screen whose frame center is closest to the anchor
        return NSScreen.screens.min(by: { a, b in
            let da = hypot(a.frame.midX - anchor.origin.x, a.frame.midY - anchor.origin.y)
            let db = hypot(b.frame.midX - anchor.origin.x, b.frame.midY - anchor.origin.y)
            return da < db
        }) ?? NSScreen.main
    }
}
