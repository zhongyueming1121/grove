// Check the composed icon returned by the system, including its background.
// A transparent PNG check alone cannot detect the extra light plate.
import AppKit

guard CommandLine.arguments.count == 2 else {
    fputs("usage: swift tests/mac-icon.swift /path/to/Grove.app\n", stderr)
    exit(2)
}
let bundle = URL(fileURLWithPath: CommandLine.arguments[1]).standardizedFileURL
guard let iconFile = Bundle(url: bundle)?.object(forInfoDictionaryKey: "CFBundleIconFile") as? String,
      FileManager.default.fileExists(atPath: bundle.appendingPathComponent("Contents/Resources/\(iconFile)").path) else {
    fputs("Missing application icon\n", stderr)
    exit(1)
}
func sample(_ side: Int) -> (opaque: Int, neutral: Int, purple: Int) {
    let icon = NSWorkspace.shared.icon(forFile: bundle.path)
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: side, pixelsHigh: side,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    let graphics = NSGraphicsContext(bitmapImageRep: rep)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = graphics
    icon.draw(in: NSRect(x: 0, y: 0, width: side, height: side), from: .zero, operation: .copy, fraction: 1)
    graphics.cgContext.flush()
    NSGraphicsContext.restoreGraphicsState()
    // Obtain a fully rendered bitmap, even when AppKit lazily draws large representations.
    let rendered = NSBitmapImageRep(data: rep.representation(using: .png, properties: [:])!)!
    var opaque = 0, neutral = 0, purple = 0
    for y in stride(from: 0, to: side, by: max(1, side / 128)) {
        for x in stride(from: 0, to: side, by: max(1, side / 128)) {
            guard let c = rendered.colorAt(x: x, y: y)?.usingColorSpace(.sRGB), c.alphaComponent > 0.90 else { continue }
            let (r, g, b) = (c.redComponent, c.greenComponent, c.blueComponent)
            opaque += 1
            if min(r, g, b) > 0.63 && max(r, g, b) - min(r, g, b) < 0.09 { neutral += 1 }
            if b - g > 0.07 && b > r { purple += 1 }
        }
    }
    return (opaque, neutral, purple)
}

var failed = false
for side in [16, 20, 22, 24, 28, 32, 36, 40, 48, 56, 64, 80, 96, 128, 192, 256, 384, 512, 1024] {
    var (opaque, neutral, purple) = sample(side)
    // IconServices may still be populating a new bundle's large representation.
    // Never retry a visible icon, even if it fails the color checks.
    for delay in [0.15, 0.35, 0.75] {
        guard opaque == 0 else { break }
        RunLoop.current.run(until: Date(timeIntervalSinceNow: delay))
        (opaque, neutral, purple) = sample(side)
    }
    let ok = opaque > 0 && neutral * 20 < opaque && purple * 4 > opaque * 3
    print("\(side) px: \(opaque) opaque, \(neutral) light neutral, \(purple) purple — \(ok ? "OK" : "FAIL")")
    failed = failed || !ok
}
exit(failed ? 1 : 0)
