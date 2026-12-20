import Cocoa
import InputMethodKit
import SwiftUI

/// Non-activating floating NSPanel that never steals focus from the active application.
final class NonActivatingCandidatePanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}

/// NSHostingView subclass that accepts first-mouse clicks inside a non-activating LSBackgroundOnly panel.
final class FirstMouseHostingView<Content: View>: NSHostingView<Content> {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }
}

final class CandidateWindowManager {
    static let shared = CandidateWindowManager()

    private let panel: NonActivatingCandidatePanel
    private let viewModel = CandidateViewModel()
    private let hostingView: FirstMouseHostingView<FlexibleCandidateView>
    private var lastAnchorRect: NSRect = .zero
    private var lockedAboveCursor: Bool?
    private var toastHideWorkItem: DispatchWorkItem?

    var onSelectCandidate: ((Int) -> Void)? {
        didSet { viewModel.onSelectCandidate = onSelectCandidate }
    }
    var onToggleExpand: (() -> Void)? {
        didSet { viewModel.onToggleExpand = onToggleExpand }
    }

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
        // Use native macOS window compositor shadow (zero rectangular clipping around rounded corners!)
        panel.hasShadow = true
        panel.isFloatingPanel = true
        panel.becomesKeyOnlyIfNeeded = true
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        panel.ignoresMouseEvents = false

        hostingView = FirstMouseHostingView(rootView: FlexibleCandidateView(model: viewModel))
        hostingView.wantsLayer = true
        hostingView.layer?.backgroundColor = NSColor.clear.cgColor
        hostingView.sizingOptions = .intrinsicContentSize
        panel.contentView = hostingView
    }

    func update(snapshot: UiSnapshotDTO, theme: ThemeDefinitionDTO, client: Any?) {
        toastHideWorkItem?.cancel()
        toastHideWorkItem = nil

        viewModel.theme = theme
        viewModel.snapshot = snapshot

        guard snapshot.visible else {
            hide()
            return
        }

        if let textInput = client as? IMKTextInput {
            var lineHeightRect = NSRect.zero
            _ = textInput.attributes(forCharacterIndex: 0, lineHeightRectangle: &lineHeightRect)
            if lineHeightRect == .zero {
                // Fallback for Qt (WeChat), Electron, and custom text clients where attributes(forCharacterIndex:0) returns .zero
                var actual = NSRange(location: 0, length: 0)
                let rect0 = textInput.firstRect(forCharacterRange: NSRange(location: 0, length: 0), actualRange: &actual)
                if rect0 != .zero {
                    lineHeightRect = rect0
                } else {
                    let sel = textInput.selectedRange()
                    if sel.location != NSNotFound {
                        let rectSel = textInput.firstRect(forCharacterRange: NSRange(location: sel.location, length: 0), actualRange: &actual)
                        if rectSel != .zero {
                            lineHeightRect = rectSel
                        }
                    }
                }
            }
            if lineHeightRect != .zero {
                lastAnchorRect = lineHeightRect
            } else if lastAnchorRect == .zero {
                let mouse = NSEvent.mouseLocation
                lastAnchorRect = NSRect(x: mouse.x, y: mouse.y, width: 1, height: 18)
            }
        }

        let hasDecorations = !theme.decorations.isEmpty && !snapshot.preedit.isEmpty
        relayoutAndPosition(cornerRadius: theme.layout.corner_radius, hasDecorations: hasDecorations)
        panel.orderFrontRegardless()

        // Auto-dismiss standalone toast notifications (e.g. 中文 / EN switch badge) after 0.9s
        if snapshot.preedit.isEmpty && snapshot.status_toast != nil {
            let work = DispatchWorkItem { [weak self] in
                guard let self = self else { return }
                if self.viewModel.snapshot?.preedit.isEmpty == true {
                    self.hide()
                }
            }
            toastHideWorkItem = work
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.9, execute: work)
        }
    }

    func updateAsync(snapshot: UiSnapshotDTO, theme: ThemeDefinitionDTO) {
        viewModel.theme = theme
        viewModel.snapshot = snapshot
        if !snapshot.visible {
            hide()
            return
        }
        let hasDecorations = !theme.decorations.isEmpty && !snapshot.preedit.isEmpty
        relayoutAndPosition(cornerRadius: theme.layout.corner_radius, hasDecorations: hasDecorations)
    }

    func hide() {
        toastHideWorkItem?.cancel()
        toastHideWorkItem = nil
        lockedAboveCursor = nil
        panel.orderOut(nil)
    }

    private func relayoutAndPosition(cornerRadius: Double, hasDecorations: Bool) {
        hostingView.invalidateIntrinsicContentSize()
        hostingView.layoutSubtreeIfNeeded()
        let fitting = hostingView.fittingSize
        let size = NSSize(width: max(60, ceil(fitting.width)), height: max(28, ceil(fitting.height)))

        let origin = computeClampedOrigin(anchor: lastAnchorRect, panelSize: size)
        panel.setFrame(NSRect(origin: origin, size: size), display: true)
        if hasDecorations {
            panel.contentView?.layer?.cornerRadius = 0
            panel.contentView?.layer?.masksToBounds = false
        } else {
            panel.contentView?.layer?.cornerRadius = CGFloat(cornerRadius)
            panel.contentView?.layer?.masksToBounds = true
        }
        panel.invalidateShadow()
    }

    private func computeClampedOrigin(anchor: NSRect, panelSize: NSSize) -> NSPoint {
        let screen = NSScreen.screens.first(where: { $0.frame.contains(anchor.origin) }) ?? NSScreen.main
        let visibleFrame = screen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)

        // Lock above/below side for the duration of a composition session to prevent vertical jumping
        let placeAbove: Bool
        if let locked = lockedAboveCursor {
            placeAbove = locked
        } else {
            let spaceBelow = anchor.origin.y - visibleFrame.minY
            placeAbove = spaceBelow < max(130, panelSize.height + 16)
            lockedAboveCursor = placeAbove
        }

        var x = anchor.origin.x
        var y = placeAbove ? (anchor.maxY + 6) : (anchor.origin.y - panelSize.height - 6)

        if y < visibleFrame.minY + 6 {
            y = anchor.maxY + 6
        }
        if y + panelSize.height > visibleFrame.maxY - 6 {
            y = visibleFrame.maxY - panelSize.height - 6
        }
        if x + panelSize.width > visibleFrame.maxX - 8 {
            x = visibleFrame.maxX - panelSize.width - 8
        }
        if x < visibleFrame.minX + 8 {
            x = visibleFrame.minX + 8
        }
        return NSPoint(x: floor(x), y: floor(y))
    }
}
