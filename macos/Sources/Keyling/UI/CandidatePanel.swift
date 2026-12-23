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
    private var activeClientIsHighOverlay: Bool = false
    private var toastHideWorkItem: DispatchWorkItem?
    private var isAdjustingFrame = false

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
        // so it MUST be set BEFORE assigning our high overlay `panel.level`!
        panel.isFloatingPanel = true
        panel.becomesKeyOnlyIfNeeded = true
        panel.hidesOnDeactivate = false
        panel.level = NSWindow.Level(rawValue: Int(CGShieldingWindowLevel()) + 1)
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle, .stationary]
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

        let wasComposing = !(currentSnapshot?.preedit.isEmpty ?? true)
        let wasVisible = panel.isVisible

        currentTheme = theme
        currentSnapshot = snapshot

        guard snapshot.visible else {
            hide()
            return
        }

        // During a continuous composition session, characterIndex 0 (start of marked text) stays anchored,
        // so reuse `lastAnchorRect` and skip synchronous cross-process IMK XPC caret RPCs (2-8ms each in Electron/Qt!).
        // Re-query immediately when a partial commit moved the caret forward (`anchorMoved == true`).
        let isContinuingComposition = !anchorMoved && hasSessionAnchor && wasVisible && wasComposing && !snapshot.preedit.isEmpty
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
        if !panel.isVisible || !isContinuingComposition || activeClientIsHighOverlay {
            panel.orderFrontRegardless()
        }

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
        syncRootViewAndLayout(snapshot: snapshot, theme: theme, wasVisible: wasVisible)
    }

    func hide() {
        toastHideWorkItem?.cancel()
        toastHideWorkItem = nil
        lockedAboveCursor = nil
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
        hostingController.rootView = FlexibleCandidateView(
            snapshot: snapshot,
            theme: theme,
            onSelectCandidate: selectCb,
            onToggleExpand: expandCb,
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

        let hasDecorations = !theme.decorations.isEmpty && !snapshot.preedit.isEmpty
        applyFrame(
            fittingSize: fit,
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
              measured.width > 1 && measured.height > 1 else { return }
        let clamped = clampedPanelSize(for: measured)
        guard abs(clamped.width - lastAppliedSize.width) >= 1
                || abs(clamped.height - lastAppliedSize.height) >= 1 else { return }
        DispatchQueue.main.async { [weak self] in
            guard let self = self,
                  !self.isAdjustingFrame,
                  let snap = self.currentSnapshot,
                  let theme = self.currentTheme,
                  snap.visible else { return }
            let latestClamped = self.clampedPanelSize(for: measured)
            guard abs(latestClamped.width - self.lastAppliedSize.width) >= 1
                    || abs(latestClamped.height - self.lastAppliedSize.height) >= 1 else { return }
            let hasDecorations = !theme.decorations.isEmpty && !snap.preedit.isEmpty
            self.applyFrame(
                fittingSize: latestClamped,
                cornerRadius: theme.layout.corner_radius,
                hasDecorations: hasDecorations,
                forceShadowRefresh: true
            )
        }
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
        cornerRadius: Double,
        hasDecorations: Bool,
        forceShadowRefresh: Bool = false
    ) {
        guard fittingSize.width.isFinite && fittingSize.height.isFinite else { return }
        let screen = Self.screenFor(anchor: lastAnchorRect)
        let visibleFrame = layoutBounds(for: screen)
        let size = clampedPanelSize(for: fittingSize)

        let origin = computeClampedOrigin(anchor: lastAnchorRect, panelSize: size, visibleFrame: visibleFrame)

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

    private func computeClampedOrigin(anchor: NSRect, panelSize: NSSize, visibleFrame: NSRect) -> NSPoint {
        let effectiveHeight = max(anchor.height, 18)
        let anchorBottomY = anchor.origin.y
        let anchorTopY = anchor.origin.y + effectiveHeight

        // Lock above/below side for the duration of a composition session to prevent vertical jumping
        let placeAbove: Bool
        if let locked = lockedAboveCursor {
            placeAbove = locked
        } else {
            let spaceBelow = anchorBottomY - visibleFrame.minY
            placeAbove = spaceBelow < max(130, panelSize.height + 16)
            lockedAboveCursor = placeAbove
        }

        var x = anchor.origin.x
        var y = placeAbove ? (anchorTopY + 6) : (anchorBottomY - panelSize.height - 6)

        if y < visibleFrame.minY + 6 {
            y = anchorTopY + 6
        }
        if y + panelSize.height > visibleFrame.maxY - 6 {
            let belowY = anchorBottomY - panelSize.height - 6
            if belowY >= visibleFrame.minY + 6 {
                y = belowY
            } else {
                y = visibleFrame.maxY - panelSize.height - 6
            }
        }
        if x + panelSize.width > visibleFrame.maxX - 8 {
            x = visibleFrame.maxX - panelSize.width - 8
        }
        if x < visibleFrame.minX + 8 {
            x = visibleFrame.minX + 8
        }
        return NSPoint(x: floor(x), y: floor(y))
    }

    // MARK: - Window Level Resolution (Above Screenshot Overlays & Full-Screen Windows)

    /// Computes a safe `NSWindow.Level` guaranteed to float above QQ/WeChat screenshot overlays
    /// (`screenSaver` = 1000+), Spotlight/Raycast popups, modal sheets, and shielded full-screen windows,
    /// while staying below the hardware cursor layer unless the client itself sits at `maximumWindow`.
    static func resolveWindowLevel(for client: Any?) -> (level: NSWindow.Level, isHighOverlay: Bool) {
        let shieldFloor = Int64(CGShieldingWindowLevel()) + 1
        let maxAllowed = Int64(CGWindowLevelForKey(.maximumWindow))
        let screenSaverThreshold = Int64(CGWindowLevelForKey(.screenSaverWindow))

        var clientLevel: Int64 = 0
        if let textInput = client as? IMKTextInput {
            clientLevel = Int64(textInput.windowLevel())
        }
        let target = min(maxAllowed, max(shieldFloor, clientLevel + 2))
        return (
            level: NSWindow.Level(rawValue: Int(target)),
            isHighOverlay: clientLevel >= screenSaverThreshold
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
        // Ensure point lies within or reasonably near at least one connected screen
        for s in NSScreen.screens {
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
