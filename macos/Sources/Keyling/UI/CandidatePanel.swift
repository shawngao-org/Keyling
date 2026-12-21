import Cocoa
import InputMethodKit
import SwiftUI

/// Non-activating floating NSPanel that never steals focus from the active application.
final class NonActivatingCandidatePanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}

/// NSHostingView subclass that accepts first-mouse clicks inside a non-activating LSBackgroundOnly panel
/// and notifies its owner whenever SwiftUI finishes a layout pass whose fitting size changed.
final class FirstMouseHostingView<Content: View>: NSHostingView<Content> {
    var onLayoutFittingSizeChange: ((NSSize) -> Void)?
    private var lastReportedSize: NSSize = .zero

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    override func layout() {
        super.layout()
        guard let callback = onLayoutFittingSizeChange else { return }
        let fit = fittingSize
        guard fit.width.isFinite && fit.height.isFinite && fit.width > 1 && fit.height > 1 else { return }
        let rounded = NSSize(width: ceil(fit.width), height: ceil(fit.height))
        if abs(rounded.width - lastReportedSize.width) >= 1 || abs(rounded.height - lastReportedSize.height) >= 1 {
            lastReportedSize = rounded
            DispatchQueue.main.async {
                callback(rounded)
            }
        }
    }

    func resetReportedSize() {
        lastReportedSize = .zero
    }
}

final class CandidateWindowManager {
    static let shared = CandidateWindowManager()

    private let panel: NonActivatingCandidatePanel
    private let hostingView: FirstMouseHostingView<FlexibleCandidateView>
    private var currentSnapshot: UiSnapshotDTO?
    private var currentTheme: ThemeDefinitionDTO?
    private var lastAnchorRect: NSRect = .zero
    private var lockedAboveCursor: Bool?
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
        panel.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.popUpMenuWindow)) + 2)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        // Use native macOS window compositor shadow (zero rectangular clipping around rounded corners)
        panel.hasShadow = true
        panel.isFloatingPanel = true
        panel.becomesKeyOnlyIfNeeded = true
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        panel.ignoresMouseEvents = false

        hostingView = FirstMouseHostingView(
            rootView: FlexibleCandidateView(
                snapshot: nil,
                theme: nil,
                onSelectCandidate: nil,
                onToggleExpand: nil
            )
        )
        hostingView.wantsLayer = true
        hostingView.layer?.backgroundColor = NSColor.clear.cgColor
        // IMPORTANT: Do NOT set `.intrinsicContentSize` here — on macOS 13-15 (especially M1 Pro / Retina)
        // Auto Layout window-size constraints fight manual `panel.setFrame(...)` and clip overflowing views!
        hostingView.sizingOptions = []
        hostingView.translatesAutoresizingMaskIntoConstraints = true
        hostingView.autoresizingMask = [.width, .height]
        panel.contentView = hostingView

        hostingView.onLayoutFittingSizeChange = { [weak self] newSize in
            guard let self = self,
                  !self.isAdjustingFrame,
                  let snap = self.currentSnapshot,
                  let theme = self.currentTheme,
                  snap.visible else { return }
            let hasDecorations = !theme.decorations.isEmpty && !snap.preedit.isEmpty
            self.applyFrame(
                fittingSize: newSize,
                cornerRadius: theme.layout.corner_radius,
                hasDecorations: hasDecorations
            )
        }
    }

    func update(snapshot: UiSnapshotDTO, theme: ThemeDefinitionDTO, client: Any?) {
        toastHideWorkItem?.cancel()
        toastHideWorkItem = nil

        currentTheme = theme
        currentSnapshot = snapshot

        guard snapshot.visible else {
            hide()
            return
        }

        if let resolved = Self.resolveValidAnchorRect(from: client) {
            lastAnchorRect = resolved
        } else if !Self.isValidAnchorRect(lastAnchorRect) {
            let mouse = NSEvent.mouseLocation
            lastAnchorRect = NSRect(x: mouse.x, y: mouse.y, width: 1, height: 18)
        }

        syncRootViewAndLayout(snapshot: snapshot, theme: theme)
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
        currentTheme = theme
        currentSnapshot = snapshot
        if !snapshot.visible {
            hide()
            return
        }
        syncRootViewAndLayout(snapshot: snapshot, theme: theme)
    }

    func hide() {
        toastHideWorkItem?.cancel()
        toastHideWorkItem = nil
        lockedAboveCursor = nil
        currentSnapshot = nil
        hostingView.resetReportedSize()
        panel.orderOut(nil)
    }

    private func syncRootViewAndLayout(snapshot: UiSnapshotDTO, theme: ThemeDefinitionDTO) {
        let selectCb = onSelectCandidate
        let expandCb = onToggleExpand
        // Direct value-typed rootView assignment forces SwiftUI to evaluate the new layout synchronously
        // so `hostingView.fittingSize` never returns the stale size of the previous snapshot/toast!
        hostingView.rootView = FlexibleCandidateView(
            snapshot: snapshot,
            theme: theme,
            onSelectCandidate: selectCb,
            onToggleExpand: expandCb
        )
        hostingView.invalidateIntrinsicContentSize()
        hostingView.layoutSubtreeIfNeeded()

        let hasDecorations = !theme.decorations.isEmpty && !snapshot.preedit.isEmpty
        let fit = hostingView.fittingSize
        applyFrame(
            fittingSize: fit,
            cornerRadius: theme.layout.corner_radius,
            hasDecorations: hasDecorations
        )
    }

    private func applyFrame(fittingSize: NSSize, cornerRadius: Double, hasDecorations: Bool) {
        guard fittingSize.width.isFinite && fittingSize.height.isFinite else { return }
        let screen = Self.screenFor(anchor: lastAnchorRect)
        let visibleFrame = screen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let maxW = max(240, visibleFrame.width - 16)
        let maxH = max(120, visibleFrame.height - 16)
        let size = NSSize(
            width: min(maxW, max(64, ceil(fittingSize.width))),
            height: min(maxH, max(28, ceil(fittingSize.height)))
        )

        let origin = computeClampedOrigin(anchor: lastAnchorRect, panelSize: size, visibleFrame: visibleFrame)

        isAdjustingFrame = true
        defer { isAdjustingFrame = false }

        let targetFrame = NSRect(origin: origin, size: size)
        if panel.frame != targetFrame {
            panel.setFrame(targetFrame, display: true)
        }
        let targetBounds = NSRect(origin: .zero, size: size)
        if hostingView.frame != targetBounds {
            hostingView.frame = targetBounds
        }
        hostingView.layoutSubtreeIfNeeded()

        if hasDecorations {
            panel.contentView?.layer?.cornerRadius = 0
            panel.contentView?.layer?.masksToBounds = false
        } else {
            panel.contentView?.layer?.cornerRadius = CGFloat(cornerRadius)
            panel.contentView?.layer?.masksToBounds = true
        }
        panel.invalidateShadow()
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

    // MARK: - Shared Caret Anchor & Multi-Display Resolution

    static func resolveValidAnchorRect(from client: Any?) -> NSRect? {
        guard let textInput = client as? IMKTextInput else { return nil }

        var rect = NSRect.zero
        _ = textInput.attributes(forCharacterIndex: 0, lineHeightRectangle: &rect)
        if isValidAnchorRect(rect) {
            return normalizeAnchorRect(rect)
        }

        var actual = NSRange(location: 0, length: 0)
        let rect0 = textInput.firstRect(forCharacterRange: NSRange(location: 0, length: 0), actualRange: &actual)
        if isValidAnchorRect(rect0) {
            return normalizeAnchorRect(rect0)
        }

        let sel = textInput.selectedRange()
        if sel.location != NSNotFound {
            let rectSel = textInput.firstRect(forCharacterRange: NSRange(location: sel.location, length: 0), actualRange: &actual)
            if isValidAnchorRect(rectSel) {
                return normalizeAnchorRect(rectSel)
            }
        }

        return nil
    }

    static func isValidAnchorRect(_ rect: NSRect) -> Bool {
        guard rect.origin.x.isFinite && rect.origin.y.isFinite
                && rect.size.width.isFinite && rect.size.height.isFinite else {
            return false
        }
        // Reject uninitialized `(0, 0, *, *)` returned by Electron/Qt before caret metrics are ready
        if rect.origin.x == 0 && rect.origin.y == 0 {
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
            height: rect.height > 0 ? min(rect.height, 64) : 18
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
