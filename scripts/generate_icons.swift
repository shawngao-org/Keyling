#!/usr/bin/env swift
import Cocoa
import CoreText

let fm = FileManager.default
let resourcesDir = URL(fileURLWithPath: "macos/Resources", isDirectory: true)
try fm.createDirectory(at: resourcesDir, withIntermediateDirectories: true)

// 1. Render full-color squircle AppIcon PNG at arbitrary pixel dimension
func renderAppIcon(px: Int) -> Data {
    let size = NSSize(width: px, height: px)
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil,
        pixelsWide: px,
        pixelsHigh: px,
        bitsPerSample: 8,
        samplesPerPixel: 4,
        hasAlpha: true,
        isPlanar: false,
        colorSpaceName: .deviceRGB,
        bytesPerRow: 0,
        bitsPerPixel: 0
    )!
    rep.size = size

    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let ctx = NSGraphicsContext.current!.cgContext

    let s = CGFloat(px)
    let inset = s * 0.08
    let rect = NSRect(x: inset, y: inset, width: s - inset * 2, height: s - inset * 2)
    let radius = rect.width * 0.225
    let path = NSBezierPath(roundedRect: rect, xRadius: radius, yRadius: radius)

    // Indigo -> Teal gradient background
    ctx.saveGState()
    path.addClip()
    let colors = [
        NSColor(calibratedRed: 0.22, green: 0.36, blue: 0.98, alpha: 1.0).cgColor,
        NSColor(calibratedRed: 0.08, green: 0.72, blue: 0.65, alpha: 1.0).cgColor,
    ] as CFArray
    let grad = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(), colors: colors, locations: [0.0, 1.0])!
    ctx.drawLinearGradient(
        grad,
        start: CGPoint(x: rect.minX, y: rect.maxY),
        end: CGPoint(x: rect.maxX, y: rect.minY),
        options: []
    )

    // Subtle glass sheen at top
    let sheenRect = NSRect(x: rect.minX, y: rect.midY, width: rect.width, height: rect.height * 0.5)
    NSColor(white: 1.0, alpha: 0.08).setFill()
    NSBezierPath(ovalIn: sheenRect.insetBy(dx: -rect.width * 0.15, dy: -rect.height * 0.1)).fill()
    ctx.restoreGState()

    // Crisp subtle border
    NSColor(white: 1.0, alpha: 0.25).setStroke()
    path.lineWidth = max(1.0, s * 0.015)
    path.stroke()

    // Primary glyph: bold geometric "K" for Keyling
    let mainFont = NSFont.systemFont(ofSize: s * 0.54, weight: .bold)
    let mainStr = NSAttributedString(
        string: "K",
        attributes: [
            .font: mainFont,
            .foregroundColor: NSColor.white,
        ]
    )
    let mainSize = mainStr.size()
    mainStr.draw(at: NSPoint(
        x: (s - mainSize.width) / 2.0 - s * 0.05,
        y: (s - mainSize.height) / 2.0 + s * 0.01
    ))

    // Bilingual corner badge: "文"
    if px >= 32 {
        let badgeSize = s * 0.28
        let badgeRect = NSRect(
            x: rect.maxX - badgeSize - s * 0.06,
            y: rect.minY + s * 0.06,
            width: badgeSize,
            height: badgeSize
        )
        let badgePath = NSBezierPath(roundedRect: badgeRect, xRadius: badgeSize * 0.28, yRadius: badgeSize * 0.28)
        NSColor(white: 1.0, alpha: 0.94).setFill()
        badgePath.fill()

        let aFont = NSFont(name: "PingFangSC-Semibold", size: badgeSize * 0.62)
            ?? NSFont.systemFont(ofSize: badgeSize * 0.62, weight: .bold)
        let aStr = NSAttributedString(
            string: "文",
            attributes: [
                .font: aFont,
                .foregroundColor: NSColor(calibratedRed: 0.14, green: 0.45, blue: 0.82, alpha: 1.0),
            ]
        )
        let aSize = aStr.size()
        aStr.draw(at: NSPoint(
            x: badgeRect.midX - aSize.width / 2.0,
            y: badgeRect.midY - aSize.height / 2.0
        ))
    }

    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

// 2. Build .iconset and convert to AppIcon.icns
let iconsetURL = resourcesDir.appendingPathComponent("AppIcon.iconset", isDirectory: true)
try? fm.removeItem(at: iconsetURL)
try fm.createDirectory(at: iconsetURL, withIntermediateDirectories: true)

let iconSpecs: [(String, Int)] = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
]

for (filename, px) in iconSpecs {
    let data = renderAppIcon(px: px)
    try data.write(to: iconsetURL.appendingPathComponent(filename))
}

let icnsPath = resourcesDir.appendingPathComponent("AppIcon.icns").path
let proc = Process()
proc.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
proc.arguments = ["-c", "icns", iconsetURL.path, "-o", icnsPath]
try proc.run()
proc.waitUntilExit()
guard proc.terminationStatus == 0 else {
    fputs("iconutil failed with status \(proc.terminationStatus)\n", stderr)
    exit(1)
}
try? fm.removeItem(at: iconsetURL)

// 3. Render crisp transparent-background VECTOR PDF template icons for macOS Menu Bar
//    - MenuIcon.pdf   (20x16pt): Parent bundle icon (Keyling capsule "K")
//    - MenuIconZh.pdf (20x16pt): Chinese mode — solid capsule pill with negative-space cutout "文"
//    - MenuIconEn.pdf (20x16pt): English mode — crisp hollow capsule pill with bold "EN"
//    Distinctive rounded-capsule silhouette + solid/hollow contrast makes ZH vs EN unmistakable at a glance
//    and visually distinct from macOS's built-in square 拼 / A icons.

func generateMenuBarCapsulePDF(filename: String, glyph: String, font: NSFont, filled: Bool, yNudge: CGFloat = 0) {
    let pdfURL = resourcesDir.appendingPathComponent(filename)
    let w: CGFloat = 20.0
    let h: CGFloat = 16.0
    var mediaBox = CGRect(x: 0, y: 0, width: w, height: h)
    guard let pdfCtx = CGContext(pdfURL as CFURL, mediaBox: &mediaBox, nil) else {
        fputs("failed to create \(filename) context\n", stderr)
        exit(1)
    }
    pdfCtx.beginPDFPage(nil)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: pdfCtx, flipped: false)

    let pillRect = NSRect(x: 1.0, y: 1.2, width: w - 2.0, height: h - 2.4)
    let pillPath = NSBezierPath(roundedRect: pillRect, xRadius: 5.2, yRadius: 5.2)

    let attrStr = NSAttributedString(
        string: glyph,
        attributes: [
            .font: font,
            .foregroundColor: NSColor.black,
        ]
    )
    let gSize = attrStr.size()
    let drawPoint = NSPoint(
        x: (w - gSize.width) / 2.0,
        y: (h - gSize.height) / 2.0 + yNudge
    )

    if filled {
        // Solid capsule with PURE VECTOR even-odd negative-space cutout via CoreText glyph paths
        // Expand by half the stroke width (0.65pt) so filled and stroked capsules match exact visual outer bounds!
        let filledRect = pillRect.insetBy(dx: -0.65, dy: -0.65)
        let combined = CGMutablePath()
        combined.addPath(CGPath(roundedRect: filledRect, cornerWidth: 5.85, cornerHeight: 5.85, transform: nil))

        let line = CTLineCreateWithAttributedString(attrStr)
        let runs = CTLineGetGlyphRuns(line) as! [CTRun]
        let glyphBounds = CTLineGetImageBounds(line, pdfCtx)
        let tx = (w - glyphBounds.width) / 2.0 - glyphBounds.minX
        let ty = (h - glyphBounds.height) / 2.0 - glyphBounds.minY + yNudge

        for run in runs {
            let runAttrs = CTRunGetAttributes(run) as NSDictionary
            let ctFont = runAttrs[kCTFontAttributeName as NSString] as! CTFont
            let count = CTRunGetGlyphCount(run)
            var glyphs = [CGGlyph](repeating: 0, count: count)
            var positions = [CGPoint](repeating: .zero, count: count)
            CTRunGetGlyphs(run, CFRangeMake(0, count), &glyphs)
            CTRunGetPositions(run, CFRangeMake(0, count), &positions)
            for i in 0..<count {
                if let gPath = CTFontCreatePathForGlyph(ctFont, glyphs[i], nil) {
                    var transform = CGAffineTransform(translationX: tx + positions[i].x, y: ty + positions[i].y)
                    if let moved = gPath.copy(using: &transform) {
                        combined.addPath(moved)
                    }
                }
            }
        }
        pdfCtx.addPath(combined)
        pdfCtx.setFillColor(NSColor.black.cgColor)
        pdfCtx.fillPath(using: .evenOdd)
    } else {
        // Hollow capsule outline with solid bold glyph
        pillPath.lineWidth = 1.35
        NSColor.black.setStroke()
        pillPath.stroke()
        attrStr.draw(at: drawPoint)
    }

    NSGraphicsContext.restoreGraphicsState()
    pdfCtx.endPDFPage()
    pdfCtx.closePDF()
}

let parentFont = NSFont.systemFont(ofSize: 10.2, weight: .bold)
let zhFont = NSFont(name: "PingFangSC-Semibold", size: 10.2)
    ?? NSFont.systemFont(ofSize: 10.2, weight: .bold)
let enFont = NSFont.systemFont(ofSize: 8.6, weight: .heavy)

generateMenuBarCapsulePDF(filename: "MenuIcon.pdf", glyph: "K", font: parentFont, filled: false, yNudge: -0.2)
generateMenuBarCapsulePDF(filename: "MenuIconZh.pdf", glyph: "文", font: zhFont, filled: true, yNudge: -0.2)
generateMenuBarCapsulePDF(filename: "MenuIconEn.pdf", glyph: "EN", font: enFont, filled: false, yNudge: -0.1)

print("✅ Generated macos/Resources/MenuIcon.pdf, MenuIconZh.pdf, MenuIconEn.pdf (20x16pt vector templates)")
