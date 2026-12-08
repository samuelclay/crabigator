import SwiftUI
import FlowRender

struct FlowGlyph: Sendable {
    var x: CGFloat
    var y: CGFloat
    var color: UInt32
    var character: Character
}

struct FlowFrame: @unchecked Sendable {
    var image: CGImage?
    var glyphs: [FlowGlyph] = []
    var columns = 0
    var rows = 0
}

private final class FlowSceneBox: @unchecked Sendable {
    var scene: OpaquePointer?
    var key = ""
    var pixels: [UInt32] = []
    deinit {
        if let scene { flow_free(scene) }
    }
}

#if targetEnvironment(macCatalyst)
@MainActor final class LiveWindowResize: ObservableObject {
    static let shared = LiveWindowResize()
    @Published private(set) var active = false
    private var count = 0
    private init() {
        let center = NotificationCenter.default
        center.addObserver(forName: NSNotification.Name("NSWindowWillStartLiveResizeNotification"), object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                self.count += 1
                if !self.active { self.active = true }
            }
        }
        center.addObserver(forName: NSNotification.Name("NSWindowDidEndLiveResizeNotification"), object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                self.count = max(0, self.count - 1)
                if self.count == 0 && self.active { self.active = false }
            }
        }
    }
}
#endif

/// A session's flow scene, run on the device with the desktop's own scene code
/// (crates/flow-render), following the dials the desktop sends in "flow" events:
/// the same scene in the same colours, moving with the same work.
///
/// Stepping and bitmap rasterization run off the main thread so resizing or
/// opening a board with dozens of scenes never stalls layout.
final class FlowPlayer: @unchecked Sendable {
    private static let pool = DispatchQueue(label: "com.newsblur.crabigator.flow", qos: .userInitiated, attributes: .concurrent)
    private let worker = DispatchQueue(label: "com.newsblur.crabigator.flow.player", qos: .userInitiated, target: pool)
    private let box = FlowSceneBox()
    private let lock = NSLock()
    private var hasScene = false
    private var sceneKey = ""
    private var generation = 0
    private var current = FlowFrame()
    private var columns = 0, rows = 0
    private var next = Date.distantPast
    private var pending = (0, 0), pendingSince = Date.distantPast
    private var inFlight = false
    /// A new size starts the scene over, and fire takes a couple of seconds to
    /// fill in, so a resized scene runs this many frames ahead.
    private static let warmUp = 30
    var onInitialFrame: (@MainActor @Sendable () -> Void)?

    deinit {
        let box = self.box
        worker.async {
            if let scene = box.scene {
                flow_free(scene)
                box.scene = nil
            }
        }
    }

    /// Make the scene `flow` names, or set the dials of the one already running.
    func apply(_ flow: SessionFlow?) {
        let tint: UInt32
        let key: String
        if let flow {
            let hue = flow.hue ?? .nan
            key = "\(flow.scene)|\(flow.seed)|\(hue)"
            tint = ["smoke": 1, "blue": 2][flow.tint] ?? 0
        } else {
            key = ""
            tint = 0
        }
        lock.lock()
        let reset = key != sceneKey
        sceneKey = key
        hasScene = flow != nil
        if flow == nil {
            generation += 1
            current = FlowFrame()
            columns = 0; rows = 0
            pending = (0, 0); pendingSince = .distantPast
            next = .distantPast
            inFlight = false
        } else if reset {
            generation += 1
            columns = 0; rows = 0
            pending = (0, 0); pendingSince = .distantPast
            next = .distantPast
            inFlight = false
        }
        lock.unlock()

        let box = self.box
        worker.async {
            guard let flow else {
                if let scene = box.scene {
                    flow_free(scene)
                    box.scene = nil
                }
                box.key = ""
                return
            }
            if key != box.key {
                if let scene = box.scene { flow_free(scene) }
                let hue = flow.hue ?? .nan
                box.scene = Array(flow.scene.utf8).withUnsafeBufferPointer { flow_new($0.baseAddress, $0.count, flow.seed, hue) }
                box.key = key
            }
            if let scene = box.scene {
                flow_set(scene, flow.level, flow.waiting, flow.night, tint, flow.boost)
            }
        }
    }

    func apply(_ event: JSON) { apply(SessionFlow(event)) }

    /// Returns the latest rasterized frame immediately and schedules the next step
    /// off the main thread when due. While resizing, the cached image stretches cleanly.
    func snapshot(at now: Date, size: CGSize, paused: Bool) -> FlowFrame {
        lock.lock()
        let frame = current
        guard hasScene, size.width > 0, size.height > 0 else {
            lock.unlock()
            return frame
        }
        // Even when paused (e.g. reduce motion), still compute one initial frame.
        let needInitial = frame.image == nil
        guard !paused || needInitial else {
            lock.unlock()
            return frame
        }
        // Cells about 7.5pt tall, shaped like a terminal's (0.6 wide to 1.45 tall).
        let targetRows = max(3, Int((size.height / 7.5).rounded()))
        let targetColumns = max(6, Int((size.width / (size.height / CGFloat(targetRows) * 0.6 / 1.45)).rounded()))
        var warm = 0
        if targetColumns != columns || targetRows != rows {
            if columns == 0 || (!paused && pending == (targetColumns, targetRows) && now.timeIntervalSince(pendingSince) > 0.35) {
                columns = targetColumns; rows = targetRows
                pending = (targetColumns, targetRows)
                warm = Self.warmUp; next = .distantPast
            } else if pending != (targetColumns, targetRows) {
                pending = (targetColumns, targetRows); pendingSince = now
            }
        }
        guard !inFlight, columns > 0, rows > 0, needInitial || now >= next else {
            lock.unlock()
            return frame
        }
        inFlight = true
        let stepColumns = columns, stepRows = rows, stepWarm = warm, stepGen = generation
        let notify = needInitial ? onInitialFrame : nil
        lock.unlock()

        let box = self.box
        worker.async { [weak self] in
            guard let self, let scene = box.scene else {
                self?.clearInFlight(generation: stepGen)
                return
            }
            for _ in 0..<stepWarm { _ = flow_frame(scene, UInt32(stepColumns), UInt32(stepRows)) }
            let words = flow_frame(scene, UInt32(stepColumns), UInt32(stepRows))
            let raster = FlowCells.rasterize(words, columns: stepColumns, rows: stepRows, pixels: &box.pixels)
            let pace = Double(flow_pace(scene)) / 1000
            self.lock.lock()
            if self.generation == stepGen {
                self.current = raster
                self.next = Date().addingTimeInterval(pace)
                self.inFlight = false
            }
            self.lock.unlock()
            if let notify { Task { @MainActor in notify() } }
        }
        return frame
    }

    private func clearInFlight(generation stepGen: Int) {
        lock.lock()
        if generation == stepGen { inFlight = false }
        lock.unlock()
    }
}

struct FlowView: View {
    var flow: SessionFlow?
    var paused = false
    @State private var player = FlowPlayer()
    @State private var initialTick = 0
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scenePhase
    #if targetEnvironment(macCatalyst)
    @ObservedObject private var liveResize = LiveWindowResize.shared
    #endif

    init(flow: SessionFlow, paused: Bool = false) {
        self.flow = flow; self.paused = paused
    }
    init(event: JSON, paused: Bool = false) {
        self.flow = SessionFlow(event); self.paused = paused
    }

    private var isPaused: Bool {
        #if targetEnvironment(macCatalyst)
        reduceMotion || paused || scenePhase == .background || liveResize.active
        #else
        reduceMotion || paused || scenePhase != .active
        #endif
    }

    var body: some View {
        let shouldPause = isPaused
        let tick = initialTick
        TimelineView(.animation(minimumInterval: 1.0 / 15, paused: shouldPause)) { timeline in
            Canvas { context, size in
                _ = tick
                let frame = player.snapshot(at: timeline.date, size: size, paused: shouldPause)
                FlowCells.draw(frame, in: &context, size: size)
            }
        }
        .background(Color(uiColor: TerminalText.rgb(0x0B0F14)))
        .onAppear {
            player.onInitialFrame = { initialTick &+= 1 }
        }
        .onChange(of: flow, initial: true) {
            player.apply(flow)
            initialTick &+= 1
        }
        .accessibilityHidden(true)
    }
}

/// Draws a frame's cells with flow's 2x4 masks, as its desktop renderer does.
enum FlowCells {
    private static let clear: UInt32 = 0x0100_0000
    private static let colorSpace = CGColorSpaceCreateDeviceRGB()
    private static let bitmapInfo = CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue)

    /// The lit sub-blocks of a glyph (bit x + 2y), or nil when it isn't a block.
    static func mask(_ cp: UInt32) -> Int? {
        switch cp {
        case 0x20, 0xA0: return 0
        case 0x2598: return 5
        case 0x259D: return 10
        case 0x2580: return 15
        case 0x2596: return 80
        case 0x258C: return 85
        case 0x259E: return 90
        case 0x259B: return 95
        case 0x2597: return 160
        case 0x259A: return 165
        case 0x2590: return 170
        case 0x259C: return 175
        case 0x2584: return 240
        case 0x2599: return 245
        case 0x259F: return 250
        case 0x2588: return 255
        case 0x2581...0x2587:
            return (0xFF << ((4 - Int((Double(cp - 0x2580) / 2 + 0.5).rounded(.down))) * 2)) & 0xFF
        case 0x2589...0x258F:
            let c = Int((Double(0x2590 - cp) / 4 + 0.5).rounded(.down))
            return c >= 2 ? 0xFF : c == 1 ? 0x55 : 0
        case 0x2800...0x28FF:
            let b = Int(cp - 0x2800)
            return ((b & 0x01) != 0 ? 0x01 : 0)
                | ((b & 0x08) != 0 ? 0x02 : 0)
                | ((b & 0x02) != 0 ? 0x04 : 0)
                | ((b & 0x10) != 0 ? 0x08 : 0)
                | ((b & 0x04) != 0 ? 0x10 : 0)
                | ((b & 0x20) != 0 ? 0x20 : 0)
                | ((b & 0x40) != 0 ? 0x40 : 0)
                | ((b & 0x80) != 0 ? 0x80 : 0)
        default:
            return nil
        }
    }

    private static func shadeWeight(_ cp: UInt32) -> Double? {
        switch cp {
        case 0x2591: return 0.3
        case 0x2592: return 0.55
        case 0x2593: return 0.8
        default: return nil
        }
    }

    @inline(__always)
    private static func rgba(_ color: Int64) -> UInt32 {
        color < 0 ? 0 : ((UInt32(color) << 8) | 0xFF).bigEndian
    }

    static func rasterize(_ cells: UnsafePointer<UInt32>?, columns: Int, rows: Int, pixels: inout [UInt32]) -> FlowFrame {
        guard let cells, columns > 0, rows > 0 else { return FlowFrame() }
        let subColumns = columns * 2, subRows = rows * 4
        let total = subColumns * subRows
        if pixels.count != total { pixels = [UInt32](repeating: 0, count: total) }
        var glyphs: [FlowGlyph] = []
        let count = columns * rows
        pixels.withUnsafeMutableBufferPointer { buf in
            let base = buf.baseAddress!
            for i in 0..<count {
                let offset = i * 3
                let cp = cells[offset], fg = cells[offset + 1], bg = cells[offset + 2]
                let cx = (i % columns) * 2, cy = (i / columns) * 4
                let back: Int64 = bg == clear ? -1 : Int64(bg)
                let front: Int64 = fg == clear ? -1 : Int64(fg)
                let row0 = cy * subColumns + cx
                if let k = shadeWeight(cp) {
                    let color = front < 0 ? back : Int64(mix(back < 0 ? 0x0B0F14 : UInt32(back), UInt32(front), k))
                    let px = rgba(color)
                    for y in 0..<4 {
                        let p = row0 + y * subColumns
                        base[p] = px; base[p + 1] = px
                    }
                } else if let m = mask(cp) {
                    let backPx = rgba(back)
                    let frontPx = front < 0 ? backPx : rgba(front)
                    for y in 0..<4 {
                        let p = row0 + y * subColumns
                        let bit = y * 2
                        base[p] = (m & (1 << bit)) != 0 ? frontPx : backPx
                        base[p + 1] = (m & (1 << (bit + 1))) != 0 ? frontPx : backPx
                    }
                } else {
                    let backPx = rgba(back)
                    for y in 0..<4 {
                        let p = row0 + y * subColumns
                        base[p] = backPx; base[p + 1] = backPx
                    }
                    if front >= 0, let scalar = Unicode.Scalar(cp), !Character(scalar).isWhitespace {
                        glyphs.append(FlowGlyph(
                            x: CGFloat(cx + 1) / CGFloat(subColumns),
                            y: CGFloat(cy + 2) / CGFloat(subRows),
                            color: UInt32(front),
                            character: Character(scalar)
                        ))
                    }
                }
            }
        }
        let data = pixels.withUnsafeBytes { Data($0) }
        guard let provider = CGDataProvider(data: data as CFData),
              let image = CGImage(
                width: subColumns, height: subRows,
                bitsPerComponent: 8, bitsPerPixel: 32,
                bytesPerRow: subColumns * 4,
                space: colorSpace, bitmapInfo: bitmapInfo,
                provider: provider, decode: nil,
                shouldInterpolate: false, intent: .defaultIntent
              ) else {
            return FlowFrame(image: nil, glyphs: glyphs, columns: columns, rows: rows)
        }
        return FlowFrame(image: image, glyphs: glyphs, columns: columns, rows: rows)
    }

    static func draw(_ frame: FlowFrame, in context: inout GraphicsContext, size: CGSize) {
        if let image = frame.image {
            context.draw(Image(decorative: image, scale: 1).interpolation(.none), in: CGRect(origin: .zero, size: size))
        }
        guard !frame.glyphs.isEmpty, frame.rows > 0 else { return }
        let sy = size.height / CGFloat(frame.rows * 4)
        for glyph in frame.glyphs {
            context.draw(
                Text(String(glyph.character)).font(.system(size: sy * 3.1, design: .monospaced))
                    .foregroundColor(Color(uiColor: TerminalText.rgb(glyph.color))),
                at: CGPoint(x: glyph.x * size.width, y: glyph.y * size.height)
            )
        }
    }

    private static func mix(_ a: UInt32, _ b: UInt32, _ k: Double) -> UInt32 {
        func channel(_ shift: UInt32) -> UInt32 {
            let from = Double((a >> shift) & 255), to = Double((b >> shift) & 255)
            return UInt32((from + (to - from) * k).rounded())
        }
        return (channel(16) << 16) | (channel(8) << 8) | channel(0)
    }
}
