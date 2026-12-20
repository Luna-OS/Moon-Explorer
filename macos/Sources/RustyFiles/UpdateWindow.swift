import AppKit

/// Moon Explorer's update window, as Luma's (Moon Browser) shows its updates: the night sky, a moon that waxes while the
/// update goes in, "Moon Explorer", what happens, the versions and a bar. Shown on "Restart to update" until the app quits
/// for Velopack to put the new version in place, and at the first start of a new version ("Updated", a full moon) for a few
/// seconds, with the release notes a click away. The Windows app shows the same in its update splash (update_splash.rs).
@MainActor
final class UpdateWindow: NSPanel {
    enum Stage { case updating, updated }

    private static var current: UpdateWindow?
    private let sky: UpdateSkyView
    private var closeTimer: Timer?

    private init(stage: Stage, from: String, to: String) {
        sky = UpdateSkyView(stage: stage, from: from, to: to)
        super.init(
            contentRect: NSRect(x: 0, y: 0, width: 420, height: 400),
            styleMask: [.titled, .closable, .fullSizeContentView], backing: .buffered, defer: false)
        titlebarAppearsTransparent = true
        titleVisibility = .hidden
        title = String(localized: "Moon Explorer Update")
        isMovableByWindowBackground = true
        isReleasedWhenClosed = false
        hidesOnDeactivate = false
        level = .floating
        appearance = NSAppearance(named: .darkAqua)
        backgroundColor = Palette.hex(0x0B0920)
        contentView = sky
        if stage == .updated {
            sky.addButtons(
                whatsNew: { [weak self] in
                    NSWorkspace.shared.open(UpdateWindow.releaseURL(to))
                    self?.close()
                },
                done: { [weak self] in self?.close() })
        }
        center()
    }

    /// The release notes of a version on GitHub.
    static func releaseURL(_ version: String) -> URL {
        URL(string: "https://github.com/Luna-OS/Moon-Explorer/releases/tag/v\(version)") ?? Support.releases
    }

    /// Shows the window (one at a time). `updated` closes by itself after a while.
    static func show(_ stage: Stage, from: String, to: String) {
        current?.close()
        let w = UpdateWindow(stage: stage, from: from, to: to)
        current = w
        w.makeKeyAndOrderFront(nil)
        w.sky.start()
        if stage == .updated {
            w.closeTimer = Timer.scheduledTimer(withTimeInterval: 9, repeats: false) { [weak w] _ in
                MainActor.assumeIsolated { w?.close() }
            }
        }
    }

    static func closeAll() { current?.close() }

    override func close() {
        closeTimer?.invalidate()
        sky.stop()
        super.close()
        if UpdateWindow.current === self { UpdateWindow.current = nil }
    }

    // MARK: - After an update

    private static let lastRunKey = "lastRunVersion"

    /// At start: "Updated" when this is the first start of a newer version than the one that ran before (not after the first
    /// install, nor for a copy that does not update itself).
    static func showIfUpdated() {
        let env = ProcessInfo.processInfo.environment
        guard env["RF_SNAPSHOT"] == nil, env["RF_SELFTEST"] == nil else { return }
        let now = Updater.version
        let before = UserDefaults.standard.string(forKey: lastRunKey)
        UserDefaults.standard.set(now, forKey: lastRunKey)
        guard let before, before != now, installedVersion() != nil, newer(now, than: before) else { return }
        // a moment after the first window, so that it shows over it
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { show(.updated, from: before, to: now) }
    }

    /// "0.6.10" > "0.6.9"; a pre-release ("0.7.0-beta.1") counts by its numbers.
    static func newer(_ a: String, than b: String) -> Bool {
        func parts(_ s: String) -> [Int] {
            s.split(whereSeparator: { $0 == "." || $0 == "-" }).map { Int($0) ?? 0 }
        }
        let x = parts(a), y = parts(b)
        for i in 0..<max(x.count, y.count) {
            let l = i < x.count ? x[i] : 0, r = i < y.count ? y[i] : 0
            if l != r { return l > r }
        }
        return false
    }
}

/// The window's content: drawn, not built from controls (only the two buttons of "Updated" are controls).
final class UpdateSkyView: NSView {
    private let stage: UpdateWindow.Stage
    private let from: String
    private let to: String
    /// How full the moon is (0 new, 1 full); the bar shows the same.
    private var phase: CGFloat
    private var started = Date()
    private var timer: Timer?
    private var stars: [(CGPoint, CGFloat, CGFloat)] = []

    init(stage: UpdateWindow.Stage, from: String, to: String) {
        self.stage = stage
        self.from = from
        self.to = to
        phase = stage == .updating ? 0.04 : 0.55
        super.init(frame: NSRect(x: 0, y: 0, width: 420, height: 400))
        // the same stars each time: a fixed seed
        var seed: UInt64 = 0x6D6F6F6E
        func next() -> CGFloat {
            seed = seed &* 6364136223846793005 &+ 1442695040888963407
            return CGFloat((seed >> 33) % 10_000) / 10_000
        }
        for _ in 0..<70 { stars.append((CGPoint(x: next(), y: next()), 0.5 + next() * 1.1, 0.25 + next() * 0.6)) }
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override var isFlipped: Bool { true }
    override var mouseDownCanMoveWindow: Bool { true }

    func start() {
        started = Date()
        timer = Timer.scheduledTimer(withTimeInterval: 1.0 / 60, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.tick() }
        }
    }

    func stop() {
        timer?.invalidate()
        timer = nil
    }

    private func tick() {
        let t = CGFloat(Date().timeIntervalSince(started))
        switch stage {
        case .updating:
            // waxes towards full while Velopack works, never quite full: full is "done"
            phase = 0.04 + 0.88 * (1 - exp(-t / 1.4))
        case .updated:
            phase = min(1, 0.55 + 0.45 * min(1, t / 0.9))
            if phase >= 1 && t > 1.2 { stop() }
        }
        needsDisplay = true
    }

    func addButtons(whatsNew: @escaping () -> Void, done: @escaping () -> Void) {
        let more = ClosureButton(title: String(localized: "What’s new"), action: whatsNew)
        let ok = ClosureButton(title: String(localized: "Continue"), action: done)
        ok.keyEquivalent = "\r"
        let row = NSStackView(views: [more, ok])
        row.spacing = 10
        row.translatesAutoresizingMaskIntoConstraints = false
        addSubview(row)
        NSLayoutConstraint.activate([
            row.centerXAnchor.constraint(equalTo: centerXAnchor),
            row.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -26),
        ])
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let cg = NSGraphicsContext.current?.cgContext else { return }
        let b = bounds
        // the night sky, lighter at the top
        let sky = NSGradient(colors: [Palette.hex(0x2A1F5C), Palette.hex(0x141030), Palette.hex(0x0B0920)], atLocations: [0, 0.55, 1], colorSpace: .sRGB)
        sky?.draw(in: b, angle: 90)
        for (p, r, a) in stars {
            Palette.hex(0xFBF7F0, a).setFill()
            NSBezierPath(ovalIn: NSRect(x: p.x * b.width - r / 2, y: p.y * b.height - r / 2, width: r, height: r)).fill()
        }

        // the moon
        let r: CGFloat = 50
        let c = CGPoint(x: b.midX, y: 108)
        let disk = NSRect(x: c.x - r, y: c.y - r, width: 2 * r, height: 2 * r)
        cg.saveGState()
        cg.setShadow(offset: .zero, blur: 16 + 26 * phase, color: Palette.hex(0xB9AEFB, 0.25 + 0.45 * phase).cgColor)
        Palette.hex(0x1E1844).setFill()
        NSBezierPath(ovalIn: disk).fill()
        cg.restoreGState()
        cg.saveGState()
        NSBezierPath(ovalIn: disk).addClip()
        let lit = NSGradient(colors: [Palette.hex(0xFBF7F0), Palette.hex(0xD6CFFD)], atLocations: [0, 1], colorSpace: .sRGB)
        lit?.draw(in: NSBezierPath(ovalIn: disk), angle: -60)
        // the dark side: a disk of the night that slides off to the left as the moon fills
        let shift = 2 * r * phase
        Palette.hex(0x1E1844, 0.96).setFill()
        NSBezierPath(ovalIn: disk.offsetBy(dx: -shift, dy: 0)).fill()
        cg.restoreGState()
        // a few craters on the lit part
        // (inside the disk and outside the dark side: the even-odd area of both, clipped to the disk)
        cg.saveGState()
        let litArea = NSBezierPath(ovalIn: disk)
        litArea.append(NSBezierPath(ovalIn: disk.offsetBy(dx: -shift, dy: 0)))
        litArea.windingRule = .evenOdd
        NSBezierPath(ovalIn: disk).addClip()
        litArea.addClip()
        Palette.hex(0xB9AEFB, 0.28).setFill()
        for (dx, dy, cr) in [(18.0, -14.0, 7.0), (26.0, 14.0, 5.0), (6.0, 22.0, 4.0), (-4.0, -4.0, 5.5)] as [(CGFloat, CGFloat, CGFloat)] {
            NSBezierPath(ovalIn: NSRect(x: c.x + dx - cr, y: c.y + dy - cr, width: 2 * cr, height: 2 * cr)).fill()
        }
        cg.restoreGState()

        // "Moon Explorer"
        let title = NSMutableAttributedString(string: "Moon ", attributes: [.font: NSFont.systemFont(ofSize: 32, weight: .bold), .foregroundColor: Palette.hex(0xFBF7F0)])
        title.append(NSAttributedString(string: "Explorer", attributes: [.font: NSFont.systemFont(ofSize: 32, weight: .bold), .foregroundColor: Palette.hex(0xB9AEFB)]))
        centered(title, y: 184)

        let line: String
        switch stage {
        case .updating: line = String(localized: "Updating…") + "  ·  \(Int((phase * 100).rounded())) %"
        case .updated: line = String(localized: "Updated")
        }
        centered(NSAttributedString(string: line, attributes: [.font: NSFont.systemFont(ofSize: 14, weight: .medium), .foregroundColor: Palette.hex(0xFBF7F0, 0.9)]), y: 230)
        if !from.isEmpty || !to.isEmpty {
            let v = [from, to].filter { !$0.isEmpty }.joined(separator: "  »  ")
            centered(NSAttributedString(string: v, attributes: [.font: NSFont.monospacedDigitSystemFont(ofSize: 12, weight: .regular), .foregroundColor: Palette.hex(0xFBF7F0, 0.55)]), y: 254)
        }

        // the bar: lavender while it fills, mint when it is in
        let track = NSRect(x: b.midX - 140, y: 290, width: 280, height: 5)
        Palette.hex(0xFFFFFF, 0.08).setFill()
        NSBezierPath(roundedRect: track, xRadius: 2.5, yRadius: 2.5).fill()
        var fill = track
        fill.size.width = max(5, track.width * phase)
        (stage == .updated && phase >= 1 ? Palette.hex(0x6EE7C3) : Palette.hex(0xB9AEFB)).setFill()
        NSBezierPath(roundedRect: fill, xRadius: 2.5, yRadius: 2.5).fill()

        if stage == .updating {
            centered(NSAttributedString(string: String(localized: "Moon Explorer opens again by itself in a moment."), attributes: [.font: NSFont.systemFont(ofSize: 12), .foregroundColor: Palette.hex(0xFBF7F0, 0.5)]), y: 320)
        }
    }

    private func centered(_ s: NSAttributedString, y: CGFloat) {
        let size = s.size()
        s.draw(at: NSPoint(x: bounds.midX - size.width / 2, y: y))
    }
}

/// A push button that runs a closure.
private final class ClosureButton: NSButton {
    private var run: () -> Void = {}

    convenience init(title: String, action: @escaping () -> Void) {
        self.init(frame: .zero)
        self.title = title
        bezelStyle = .push
        controlSize = .large
        run = action
        target = self
        self.action = #selector(fire)
    }

    @objc private func fire() { run() }
}
