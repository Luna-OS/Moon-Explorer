import AppKit
import UniformTypeIdentifiers

/// Moon Explorer's own file and folder icons (crates/rf-app/assets/file-icons, drawn by
/// tools/make_file_icons.py, the same the Windows and Linux app shows), or the system's when
/// Appearance › File icons says so. A program, a disk, and whatever was given an icon of its own
/// keep theirs.
@MainActor
enum FileIcons {
    static var on: Bool { AppSettings.fileIcons == "moon" }

    private static let dir = Bundle.main.resourceURL?.appendingPathComponent("file-icons")
    private static var images: [String: NSImage] = [:]

    /// The pixel sizes an icon is kept in: a list redraws many at once while it scrolls, and
    /// drawing the SVG each time is far slower than a bitmap.
    private static let sizes = [16, 20, 24, 28, 32, 40, 48, 56, 64, 96, 128, 192, 256]

    /// The icon called `name` in the set.
    static func named(_ name: String) -> NSImage? {
        if let hit = images[name] { return hit }
        guard let url = dir?.appendingPathComponent(name + ".svg"), let svg = NSImage(contentsOf: url) else { return nil }
        let side = NSSize(width: 64, height: 64)
        let image = NSImage(size: side)
        for px in sizes {
            guard let rep = NSBitmapImageRep(
                bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)
            else { continue }
            // (drawn while the rep still measures its pixels; as wide as the image after that)
            rep.size = NSSize(width: px, height: px)
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
            NSGraphicsContext.current?.imageInterpolation = .high
            svg.draw(in: NSRect(x: 0, y: 0, width: px, height: px), from: .zero, operation: .sourceOver, fraction: 1)
            NSGraphicsContext.restoreGraphicsState()
            rep.size = side
            image.addRepresentation(rep)
        }
        images[name] = image
        return image
    }

    /// Extension to icon, from types.txt (`icon: ext ext ...`).
    private static let types: [String: String] = {
        var out: [String: String] = [:]
        guard let url = dir?.appendingPathComponent("types.txt"), let text = try? String(contentsOf: url, encoding: .utf8) else { return out }
        for line in text.split(separator: "\n") where !line.hasPrefix("#") {
            let parts = line.split(separator: ":", maxSplits: 1)
            guard parts.count == 2 else { continue }
            for ext in parts[1].split(separator: " ") { out[String(ext)] = String(parts[0]) }
        }
        return out
    }()

    private static let kinds: [(UTType, String)] = [
        (.pdf, "pdf"), (.image, "image"), (.movie, "video"), (.audio, "audio"), (.spreadsheet, "spreadsheet"), (.presentation, "presentation"),
        (.diskImage, "disk-image"), (.archive, "archive"), (.font, "font"), (.database, "database"), (.shellScript, "script"),
        (.sourceCode, "code"), (.text, "text"),
    ]

    /// The icon of a file with the extension `ext`. Nil: a type only some program knows, whose
    /// icon from that program says more than a blank sheet.
    static func file(_ ext: String) -> NSImage? {
        let ext = ext.lowercased()
        if let name = types[ext] { return named(name) }
        guard !ext.isEmpty, let type = UTType(filenameExtension: ext) else { return named("file") }
        if let kind = kinds.first(where: { type.conforms(to: $0.0) }) { return named(kind.1) }
        return type.isDynamic ? named("file") : nil
    }

    private static let places: [String: String] = {
        let fm = FileManager.default
        var out = [fm.homeDirectoryForCurrentUser.standardizedFileURL.path: "folder-home"]
        let all: [(FileManager.SearchPathDirectory, String)] = [
            (.desktopDirectory, "folder-desktop"), (.downloadsDirectory, "folder-downloads"), (.documentDirectory, "folder-documents"),
            (.picturesDirectory, "folder-pictures"), (.musicDirectory, "folder-music"), (.moviesDirectory, "folder-videos"),
        ]
        for (dir, name) in all {
            if let u = fm.urls(for: dir, in: .userDomainMask).first { out[u.standardizedFileURL.path] = name }
        }
        return out
    }()

    /// The icon of the folder at `path`: Downloads, Pictures and the like have their mark.
    static func folder(_ path: String) -> NSImage? { named(places[path] ?? "folder") }

    /// The icon of whatever is at `url`, for a view that has only the path.
    static func icon(for url: URL) -> NSImage {
        let system = { NSWorkspace.shared.icon(forFile: url.path) }
        guard on, let v = try? url.resourceValues(forKeys: [.isDirectoryKey, .isPackageKey, .isVolumeKey]), v.isPackage != true, v.isVolume != true,
            !ItemDisplay.wasGivenIcon(url.path)
        else { return system() }
        return (v.isDirectory == true ? folder(url.path) : file(url.pathExtension)) ?? system()
    }

    /// The names the sidebar, the tabs and Home use for places, in this set.
    private static let marks: [String: String] = [
        "folder": "folder", "house": "folder-home", "place-home": "folder-home", "place-desktop": "folder-desktop", "place-downloads": "folder-downloads",
        "place-documents": "folder-documents", "place-pictures": "folder-pictures", "place-music": "folder-music", "place-movies": "folder-videos",
        "cloud": "folder-cloud", "hard-drive": "drive", "usb": "drive-usb", "server": "server", "network": "folder-network", "trash": "trash",
    ]

    /// Draws a place's icon: in colour from this set, else the outline in `color`.
    static func drawPlace(_ name: String, in box: NSRect, size: CGFloat, color: NSColor) {
        guard on, let mark = marks[name], let image = named(mark) else { return Draw.icon(name, in: box, size: size, color: color) }
        // (a filled icon has less air round it than an outline: a little larger, it weighs the same)
        let side = size + 2
        let r = NSRect(x: box.midX - side / 2, y: box.midY - side / 2, width: side, height: side).integral
        image.draw(in: r, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
    }
}
