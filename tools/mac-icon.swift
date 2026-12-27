// Compile the approved Grove C artwork into the macOS app icon family.
// Optional artwork rebuild with a separately supplied source PNG.
// Invoke with: swift tools/mac-icon.swift /path/to/Grove-C.png assets/Grove.icns
import AppKit
import SwiftUI

let arguments = CommandLine.arguments
guard arguments.count == 3, let source = NSImage(contentsOfFile: arguments[1]),
      let pixels = source.representations.first,
      pixels.pixelsWide == 1254, pixels.pixelsHigh == 1254 else {
    fputs("Expected the original 1254 x 1254 Grove-C.png and the destination .icns path.\n", stderr)
    exit(1)
}

let fm = FileManager.default
let folder = fm.temporaryDirectory.appendingPathComponent("Grove-\(UUID().uuidString).iconset")
try fm.createDirectory(at: folder, withIntermediateDirectories: false)
defer { try? fm.removeItem(at: folder) }

// The source tile has a 1091 px width and a slight offset within its transparent
// canvas. Center its visible bounds on the standard 824 pt tile. A small bleed
// keeps the original purple background under the full continuous corner mask.
let tile = CGRect(x: 100, y: 100, width: 824, height: 824)
let inkScale = (tile.width + 12) / 1091
let artwork = CGRect(x: 512 - 620.5 * inkScale, y: 512 - 621.5 * inkScale,
                     width: 1254 * inkScale, height: 1254 * inkScale)
// macOS adds a second light plate to the legacy 16/32 px representations.
// Supply the 64 px Retina rendition as the smallest source and let AppKit
// resolve smaller display sizes from it.
for (points, scale) in [(32, 2), (128, 1), (128, 2), (256, 1), (256, 2), (512, 1), (512, 2)] {
    let size = points * scale
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    let graphics = NSGraphicsContext(bitmapImageRep: rep)!
    let factor = CGFloat(size) / 1024
    let transform = CGAffineTransform(scaleX: factor, y: factor)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = graphics
    graphics.imageInterpolation = .high
    let mask = RoundedRectangle(cornerRadius: 185 * factor, style: .continuous)
    graphics.cgContext.addPath(mask.path(in: tile.applying(transform)).cgPath)
    graphics.cgContext.clip()
    NSColor(srgbRed: 0.076, green: 0.013, blue: 0.152, alpha: 1).setFill()
    NSRect(x: 0, y: 0, width: size, height: size).fill()
    source.draw(in: artwork.applying(transform), from: .zero, operation: .sourceOver, fraction: 1)
    NSGraphicsContext.restoreGraphicsState()
    let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
    try rep.representation(using: .png, properties: [:])!.write(to: folder.appendingPathComponent(name))
}
let compiler = Process()
compiler.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
compiler.arguments = ["--convert", "icns", "--output", arguments[2], folder.path]
try compiler.run()
compiler.waitUntilExit()
if compiler.terminationStatus != 0 {
    throw NSError(domain: "iconutil", code: Int(compiler.terminationStatus))
}
