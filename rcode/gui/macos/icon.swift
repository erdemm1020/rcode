// Draws the icon of rcode: an "r" followed by the caret of the editor.
// usage (macOS): swift icon.swift   -> rcode.icns, next to this file
import AppKit

func color(_ hex: Int, _ alpha: CGFloat = 1) -> CGColor {
    CGColor(
        srgbRed: CGFloat(hex >> 16 & 255) / 255, green: CGFloat(hex >> 8 & 255) / 255,
        blue: CGFloat(hex & 255) / 255, alpha: alpha)
}

/// The icon drawn for a picture of `size` pixels, in a space of 1024.
func picture(_ size: Int) -> Data {
    let context = CGContext(
        data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    let scale = CGFloat(size) / 1024
    // Top left origin, as on screen.
    context.translateBy(x: 0, y: CGFloat(size))
    context.scaleBy(x: scale, y: -scale)

    // The tile follows the grid of macOS icons: 824 in 1024, with its shadow.
    let tile = CGPath(
        roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824),
        cornerWidth: 186, cornerHeight: 186, transform: nil)
    context.saveGState()
    // Shadows are given in pixels, upwards.
    context.setShadow(
        offset: CGSize(width: 0, height: -12 * scale), blur: 28 * scale,
        color: color(0x000000, 0.32))
    context.addPath(tile)
    context.setFillColor(color(0x23262e))
    context.fillPath()
    context.restoreGState()

    context.saveGState()
    context.addPath(tile)
    context.clip()
    let shades = [color(0x343a46), color(0x1d2026)] as CFArray
    let gradient = CGGradient(
        colorsSpace: CGColorSpace(name: CGColorSpace.sRGB)!, colors: shades, locations: [0, 1])!
    context.drawLinearGradient(
        gradient, start: CGPoint(x: 512, y: 100), end: CGPoint(x: 512, y: 924), options: [])
    context.restoreGState()

    // The letter: a stem and its arm, filled with the same colour.
    context.setFillColor(color(0xe8ebf1))
    context.addPath(
        CGPath(
            roundedRect: CGRect(x: 304, y: 358, width: 94, height: 358),
            cornerWidth: 34, cornerHeight: 34, transform: nil))
    context.fillPath()
    let arm = CGMutablePath()
    func curve(_ x: CGFloat, _ y: CGFloat, _ ax: CGFloat, _ ay: CGFloat, _ bx: CGFloat, _ by: CGFloat) {
        arm.addCurve(
            to: CGPoint(x: x, y: y), control1: CGPoint(x: ax, y: ay),
            control2: CGPoint(x: bx, y: by))
    }
    arm.move(to: CGPoint(x: 364, y: 478))
    curve(512, 350, 390, 398, 446, 350)
    curve(576, 361, 536, 350, 557, 354)
    // Its round end.
    curve(548, 449, 630, 382, 604, 470)
    curve(502, 440, 533, 443, 519, 440)
    curve(398, 548, 438, 440, 398, 482)
    arm.addLine(to: CGPoint(x: 364, y: 548))
    arm.closeSubpath()
    context.addPath(arm)
    context.fillPath()

    // The caret, in the blue of the default theme.
    context.addPath(
        CGPath(
            roundedRect: CGRect(x: 654, y: 308, width: 58, height: 408),
            cornerWidth: 29, cornerHeight: 29, transform: nil))
    context.setFillColor(color(0x61afef))
    context.fillPath()

    let image = NSBitmapImageRep(cgImage: context.makeImage()!)
    return image.representation(using: .png, properties: [:])!
}

let here = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
let files = FileManager.default
let set = files.temporaryDirectory.appendingPathComponent("rcode-\(getpid()).iconset")
try files.createDirectory(at: set, withIntermediateDirectories: true)
for points in [16, 32, 128, 256, 512] {
    try picture(points).write(to: set.appendingPathComponent("icon_\(points)x\(points).png"))
    try picture(points * 2).write(
        to: set.appendingPathComponent("icon_\(points)x\(points)@2x.png"))
}
let tool = Process()
tool.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
tool.arguments = ["-c", "icns", set.path, "-o", here.appendingPathComponent("rcode.icns").path]
try tool.run()
tool.waitUntilExit()
if CommandLine.arguments.count > 1 {
    // A large picture to look at.
    try picture(1024).write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
}
try files.removeItem(at: set)
exit(tool.terminationStatus)
