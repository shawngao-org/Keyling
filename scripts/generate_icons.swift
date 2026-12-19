#!/usr/bin/env swift
import Cocoa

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

// 3. Render crisp transparent-background VECTOR PDF template icon (MenuIcon.pdf, 18x16pt)
// Follows Squirrel/Rime's `rime.pdf` standard: transparent background + thin rounded border + solid "学" glyph,
// so macOS Top Menu Bar, System Settings, AND CursorUIViewService's blue pill ALL render crisp monochrome white/black glyphs!
let pdfURL = resourcesDir.appendingPathComponent("MenuIcon.pdf")
var mediaBox = CGRect(x: 0, y: 0, width: 18, height: 16)
guard let pdfCtx = CGContext(pdfURL as CFURL, mediaBox: &mediaBox, nil) else {
    fputs("failed to create MenuIcon.pdf context\n", stderr)
    exit(1)
}
pdfCtx.beginPDFPage(nil)
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(cgContext: pdfCtx, flipped: false)

let frameRect = NSRect(x: 1.2, y: 1.0, width: 15.6, height: 14.0)
let framePath = NSBezierPath(roundedRect: frameRect, xRadius: 3.2, yRadius: 3.2)
framePath.lineWidth = 1.25
NSColor.black.setStroke()
framePath.stroke()

let pdfFont = NSFont.systemFont(ofSize: 10.5, weight: .bold)
let pdfGlyph = NSAttributedString(
    string: "K",
    attributes: [
        .font: pdfFont,
        .foregroundColor: NSColor.black,
    ]
)
let pgSize = pdfGlyph.size()
pdfGlyph.draw(at: NSPoint(
    x: (18.0 - pgSize.width) / 2.0,
    y: (16.0 - pgSize.height) / 2.0
))

NSGraphicsContext.restoreGraphicsState()
pdfCtx.endPDFPage()
pdfCtx.closePDF()

print("✅ Generated macos/Resources/MenuIcon.pdf (18x16pt transparent vector template)")
