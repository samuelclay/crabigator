import SwiftUI

enum Crab {
    static let ink = Color(uiColor: TerminalText.rgb(0x101419)), panel = Color(uiColor: TerminalText.rgb(0x1B2129))
    static func color(_ n: Int) -> Color { Color(uiColor: TerminalText.palette(n)) }
    static let muted = color(245), orange = color(179), deepOrange = color(208), mint = color(83), blue = color(39), title = color(75), purple = color(141), cyan = color(45), red = color(203), yellow = color(220)
    static let recap = color(69)
    static let branch = hex("7ee787"), pink = color(212)
    /// The drawn pickers' greys, the same on Android and the dashboard.
    static let text = hex("E6EDF3"), soft = hex("C4CDD8"), dim = hex("9AA3AD"), box = hex("6B7684"), track = hex("3A4450"), line = hex("303A46"), tile = hex("151B22"), well = hex("0B0F14")
    // Keep this name hash and palette in sync with Android, web and the terminal board.
    static func computer(_ name: String) -> Color { color(computerPalette(name)) }
    static func computerPalette(_ name: String) -> Int {
        var normalized = name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased().replacingOccurrences(of: " ", with: "-")
        if normalized.hasSuffix(".local") { normalized.removeLast(6) }
        let hash = normalized.utf8.reduce(UInt32(2166136261)) { ($0 ^ UInt32($1)) &* 16777619 }
        return [69, 208, 83, 141, 45, 220, 203, 115, 213, 179, 75, 147][Int(hash % 12)]
    }
    static func hex(_ value: String) -> Color { Color(uiColor: TerminalText.rgb(UInt32(value.trimmingCharacters(in: CharacterSet(charactersIn: "#")), radix: 16) ?? 0xFFAA77)) }
}
enum DeviceIdentity {
    static let displayName: String = {
        #if targetEnvironment(macCatalyst)
        var host = ProcessInfo.processInfo.hostName.trimmingCharacters(in: .whitespacesAndNewlines)
        if host.hasSuffix(".local") { host.removeLast(6) }
        return host.isEmpty ? "Mac" : host
        #else
        return UIDevice.current.name
        #endif
    }()
}
struct IconButton: View {
    var icon: String, label: String
    var selected = false, enabled = true
    var action: () -> Void
    var body: some View {
        Button(action: action) {
            Image(systemName: icon).font(.system(size: 17, weight: .medium)).frame(width: 44, height: 44)
                .foregroundStyle(selected ? Crab.orange : Crab.muted)
                .background(selected ? Crab.orange.opacity(0.13) : .clear, in: RoundedRectangle(cornerRadius: 10))
                .contentShape(RoundedRectangle(cornerRadius: 10))
        }
            .buttonStyle(.plain).disabled(!enabled).opacity(enabled ? 1 : 0.4)
            .help(label).accessibilityLabel(label).accessibilityIdentifier(label)
    }
}
struct IdentityChip: View {
    var session: Session
    @Environment(\.boardTextSize) private var size
    var body: some View { Text(session.glyph).font(.system(size: 13 * size / 14, design: .monospaced)).lineLimit(1).frame(width: 38, height: max(16, 25 * size / 14)).foregroundStyle(Crab.hex(session.color)).background(Crab.hex(session.background), in: RoundedRectangle(cornerRadius: 5)).accessibilityHidden(true) }
}
/// Keep the assistant visible even when a branch already has a pull request.
struct SessionHeadline: View {
    var session: Session
    var text: String
    var prefix: Text = Text("")
    var body: some View {
        if session.isNew {
            HStack(spacing: 5) {
                prefix
                Text("New").boardFont(11, weight: .semibold)
                    .foregroundStyle(Crab.mint).padding(.horizontal, 7).padding(.vertical, 2)
                    .background(Crab.mint.opacity(0.14), in: Capsule()).fixedSize()
                Text("\(Session.assistantName(session.platform)) session")
            }.accessibilityElement(children: .ignore).accessibilityLabel(session.title)
        } else {
            prefix + Text(text)
        }
    }
}
struct SessionStatus: View {
    var session: Session
    var showTaskLabel = false
    var body: some View {
        if session.waitingOnTasks {
            HStack(spacing: 4) {
                Image(systemName: "square.3.layers.3d").font(.system(size: 14)).frame(width: 14, height: 21)
                if showTaskLabel { Text(session.statusLabel).boardFont(11).fixedSize() }
            }
            .foregroundStyle(Crab.cyan)
            .accessibilityElement(children: .ignore).accessibilityLabel(session.statusLabel)
            .help(session.statusLabel)
        } else if session.active && session.state == "thinking" {
            TimelineView(.animation(minimumInterval: 0.1)) { timeline in
                let frames: [Int] = [0x0b, 0x19, 0x39, 0x38, 0x3c, 0x34, 0x26, 0x27, 0x07, 0x0f]
                let bits = frames[Int(timeline.date.timeIntervalSince1970 * 10) % frames.count]
                Canvas { context, size in
                    for col in 0..<2 { for row in 0..<3 where bits & (1 << (col * 3 + row)) != 0 {
                        let rect = CGRect(x: CGFloat(col) * 6 + 2, y: CGFloat(row) * 5 + 3, width: 3, height: 3)
                        context.fill(Path(ellipseIn: rect), with: .color(Crab.mint))
                    } }
                }.frame(width: 14, height: 21)
            }.accessibilityLabel(session.statusLabel)
        } else {
            let state = session.active ? session.state : "ended"
            let symbol = ["permission": "!", "question": "?", "complete": "✓", "interrupted": "⊘"][state] ?? "○"
            let color = state == "question" ? Crab.deepOrange : state == "permission" ? Crab.yellow : state == "complete" ? Crab.purple : state == "interrupted" ? Crab.red : Crab.muted
            Text(symbol).font(.system(size: 14, weight: session.attention ? .bold : .regular, design: .monospaced)).frame(width: 14, height: 21).foregroundStyle(session.attention ? Crab.ink : color).background(session.attention ? color : .clear, in: RoundedRectangle(cornerRadius: 3)).accessibilityLabel(session.statusLabel)
        }
    }
}
struct SessionTiming: View {
    var session: Session, shown: Set<String>
    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { timeline in
            let now = Int(timeline.date.timeIntervalSince1970)
            ViewThatFits(in: .horizontal) {
                timing(now, compact: false, duration: true)
                timing(now, compact: true, duration: true)
                timing(now, compact: true, duration: false)
            }.boardFont(11).monospacedDigit().lineLimit(1)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(([session.statusLabel] + [("sessionTime", "session time \(durationText(session.duration(now)))"), ("thinkingTime", "thinking time \(durationText(session.thinkingSeconds))"), ("promptRecency", "last prompt \(ageText(session.promptAt, now: now))"), ("completionRecency", "last completion \(ageText(session.completionAt, now: now))")].filter { shown.contains($0.0) }.map(\.1)).joined(separator: ", "))
        }
    }
    func timing(_ now: Int, compact: Bool, duration: Bool) -> some View {
        HStack(spacing: 7) {
            if duration {
                if shown.contains("sessionTime") { Text("◉ " + short(durationText(session.duration(now)), compact)).foregroundStyle(Crab.blue).fixedSize() }
                if shown.contains("thinkingTime") { Text("◐ " + short(durationText(session.thinkingSeconds), compact)).foregroundStyle(Crab.mint).fixedSize() }
            }
            Spacer(minLength: 4)
            SessionStatus(session: session, showTaskLabel: !compact)
            RecencyColumns(session: session, now: now, showPrompt: shown.contains("promptRecency"), showCompletion: shown.contains("completionRecency"))
        }
    }
    func short(_ text: String, _ compact: Bool) -> String { compact ? String(text.split(separator: " ").first ?? "—") : text }
}

/// The optional lines under a row's title: times (PR board), counts, git status and changes.
/// A line with nothing to say is left out, so a stat never stands alone as a dash.
struct SessionExtras: View {
    var session: Session, shown: Set<String>
    /// The List shows its times beside the status instead.
    var times: Bool
    var body: some View {
        if times && (shown.contains("sessionTime") || shown.contains("thinkingTime")) {
            TimelineView(.periodic(from: .now, by: 1)) { timeline in
                stats([("sessionTime", "◉", "Session time", session.duration(Int(timeline.date.timeIntervalSince1970)).map { durationText($0) }, Crab.blue),
                       ("thinkingTime", "◐", "Thinking time", session.thinkingSeconds.map { durationText($0) }, Crab.mint)])
            }
        }
        stats([("tools", "⚒", "Tools", session.tools.map(String.init), Crab.orange), ("compactions", "⊜", "Compactions", session.compactions.map(String.init), Crab.orange)],
              context: shown.contains("context") ? session.context : nil)
        if shown.contains("git") && (!session.branch.isEmpty || session.uncommitted > 0) {
            HStack(spacing: 8) {
                if !session.branch.isEmpty { Text("⎇ " + session.branch).foregroundStyle(Crab.branch).lineLimit(1).truncationMode(.middle).accessibilityLabel("Branch " + session.branch) }
                if session.uncommitted > 0 { Text("\(session.uncommitted) file\(session.uncommitted == 1 ? "" : "s") not committed").foregroundStyle(Crab.muted).lineLimit(1).layoutPriority(1) }
            }.boardFont(11)
        }
        if shown.contains("changes") && (session.additions > 0 || session.deletions > 0) {
            HStack(spacing: 8) { Text("Δ").foregroundStyle(Crab.pink); Text("+\(session.additions)").foregroundStyle(Crab.mint); Text("−\(session.deletions)").foregroundStyle(Crab.red) }
                .boardFont(11).monospacedDigit().lineLimit(1).accessibilityElement(children: .ignore).accessibilityLabel("Changes: \(session.additions) added, \(session.deletions) removed")
        }
    }
    @ViewBuilder private func stats(_ all: [(key: String, symbol: String, label: String, value: String?, color: Color)], context: ContextUsage? = nil) -> some View {
        let items = all.filter { shown.contains($0.key) }
        if context != nil || items.contains(where: { $0.value != nil }) {
            HStack(spacing: 10) {
                ForEach(items, id: \.key) { item in Text(item.symbol + " " + (item.value ?? "—")).foregroundStyle(item.color).accessibilityLabel(item.label + ": " + (item.value ?? "unknown")) }
                if let context { Text("◔ " + context.label).foregroundStyle(Crab.color(context.palette)).accessibilityLabel("Context: " + context.label) }
            }.boardFont(11).monospacedDigit().lineLimit(1).minimumScaleFactor(0.75)
        }
    }
}

struct RecencyColumns: View {
    var session: Session, now: Int
    var showPrompt = true, showCompletion = true
    var fontSize: CGFloat = 11
    var columnWidth: CGFloat = 66
    var body: some View {
        HStack(spacing: 8) {
            if showPrompt { column("⟩", timestamp: session.promptAt, label: "Last prompt", color: Crab.orange) }
            if showCompletion { column("⋖", timestamp: session.completionAt, label: "Last completion", color: Crab.deepOrange) }
        }.boardFont(fontSize).monospacedDigit().lineLimit(1)
    }
    func column(_ symbol: String, timestamp: Int, label: String, color: Color) -> some View {
        Text(symbol + " " + ageText(timestamp, now: now)).foregroundStyle(color)
            .minimumScaleFactor(0.65).frame(width: columnWidth, alignment: .leading)
            .accessibilityLabel(label + ": " + ageText(timestamp, now: now))
    }
}

private struct BoardTextSizeKey: EnvironmentKey {
    static let defaultValue: CGFloat = 14
}
extension EnvironmentValues {
    var boardTextSize: CGFloat {
        get { self[BoardTextSizeKey.self] }
        set { self[BoardTextSizeKey.self] = newValue }
    }
}
private struct BoardFont: ViewModifier {
    @Environment(\.boardTextSize) var size
    var base: CGFloat
    var weight: Font.Weight
    func body(content: Content) -> some View {
        content.font(.system(size: base * size / 14, weight: weight))
    }
}
extension View {
    func boardFont(_ size: CGFloat, weight: Font.Weight = .regular) -> some View {
        modifier(BoardFont(base: size, weight: weight))
    }
}

// The saved density also controls PR rows; terminal spacing stays independent.
struct BoardSpacing {
    var density: String = "comfortable"
    var tight: Bool { density == "compact" }
    func gap(_ normal: CGFloat) -> CGFloat { normal * (tight ? 0.45 : density == "relaxed" ? 1.5 : 1) }
}
private struct BoardSpacingKey: EnvironmentKey {
    static let defaultValue = BoardSpacing()
}
extension EnvironmentValues {
    var boardSpacing: BoardSpacing {
        get { self[BoardSpacingKey.self] }
        set { self[BoardSpacingKey.self] = newValue }
    }
}

// Propagate the first title line's center through the row's nested stacks.
private enum SessionTitleCenter: AlignmentID {
    static func defaultValue(in context: ViewDimensions) -> CGFloat { context[VerticalAlignment.center] }
}
extension VerticalAlignment {
    static let sessionTitleCenter = VerticalAlignment(SessionTitleCenter.self)
}
private struct SessionTitleAlignment: ViewModifier {
    @Environment(\.boardTextSize) var size
    func body(content: Content) -> some View {
        let font = UIFont.systemFont(ofSize: size, weight: .medium)
        content.alignmentGuide(.sessionTitleCenter) { $0[.firstTextBaseline] - font.ascender + font.lineHeight / 2 }
    }
}
extension View {
    func sessionTitleAlignment() -> some View { modifier(SessionTitleAlignment()) }
}

/// The crab above the pixel wordmark, as in the brand lockup. Each wordmark cell is
/// a whole number of device pixels, and each crab cell is twice that, so both stay sharp.
struct BrandHeader: View {
    @Environment(\.displayScale) private var scale
    var body: some View {
        ViewThatFits(in: .horizontal) { lockup(pixels: 4); lockup(pixels: 3); lockup(pixels: 2); lockup(pixels: 1) }
            .accessibilityElement(children: .ignore).accessibilityLabel("Crabigator").accessibilityAddTraits(.isHeader)
    }
    private func lockup(pixels: CGFloat) -> some View {
        let cell = pixels / scale
        return VStack(alignment: .leading, spacing: 12 * cell) {
            Image("Crabigator").interpolation(.none).resizable().frame(width: 48 * cell, height: 48 * cell)
            Image("Wordmark").interpolation(.none).resizable().frame(width: 220 * cell, height: 23 * cell)
        }
    }
}

extension View {
    /// Focus can arrive before the keyboard shrinks the question panel. Recheck
    /// after that resize and when the answer wraps, without following every keystroke.
    func revealWriteIn(whenFocused focused: Bool, in proxy: ScrollViewProxy?) -> some View {
        let target = "write-in-answer"
        return id(target)
            .onChange(of: focused) { _, editing in
                if editing { proxy?.scrollTo(target, anchor: .center) }
            }
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardDidShowNotification)) { _ in
                if focused { proxy?.scrollTo(target, anchor: .center) }
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { _ in
                if focused { proxy?.scrollTo(target, anchor: .center) }
            }
    }
}

/// A growing multi-line text box. Return sends and hardware Shift+Return adds a line.
/// SwiftUI's vertical TextField consumes a hardware Return before `onKeyPress` sees it.
struct MessageField: View {
    var placeholder: String
    var accessibilityName: String? = nil
    @Binding var text: String
    @Binding var focused: Bool
    var maxLines = 6
    var fontSize: CGFloat?
    var allowEmptyReturn = false
    var onTab: (() -> Bool)? = nil
    var onReturn: () -> Void
    var body: some View {
        ReturnTextField(
            placeholder: placeholder,
            accessibilityName: accessibilityName ?? placeholder,
            text: $text,
            focused: $focused,
            maxLines: maxLines,
            fontSize: fontSize,
            allowEmptyReturn: allowEmptyReturn,
            onTab: onTab,
            onReturn: onReturn
        )
            .overlay(alignment: .topLeading) {
                if text.isEmpty {
                    Text(placeholder)
                        .font(fontSize.map { .system(size: $0) } ?? .body)
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .foregroundStyle(Color(uiColor: .placeholderText))
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
            }
    }
}
private struct ReturnTextField: UIViewRepresentable {
    var placeholder: String
    var accessibilityName: String
    @Binding var text: String
    @Binding var focused: Bool
    var maxLines: Int
    var fontSize: CGFloat?
    var allowEmptyReturn: Bool
    var onTab: (() -> Bool)?
    var onReturn: () -> Void
    func makeCoordinator() -> Coordinator { Coordinator(self) }
    func makeUIView(context: Context) -> ReturnTextView {
        let view = ReturnTextView()
        view.delegate = context.coordinator
        view.backgroundColor = .clear; view.textColor = .label
        view.textContainerInset = .zero; view.textContainer.lineFragmentPadding = 0
        view.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        view.accessibilityLabel = accessibilityName; view.accessibilityIdentifier = accessibilityName
        view.enablesReturnKeyAutomatically = !allowEmptyReturn
        return view
    }
    func updateUIView(_ view: ReturnTextView, context: Context) {
        context.coordinator.parent = self
        let font = fontSize.map { UIFont.systemFont(ofSize: $0) } ?? .preferredFont(forTextStyle: .body, compatibleWith: view.traitCollection)
        if view.font != font { view.font = font }
        view.adjustsFontForContentSizeCategory = fontSize == nil
        view.onReturn = onReturn
        view.onTab = onTab
        view.accessibilityHint = placeholder == accessibilityName ? "" : placeholder
        let shouldAutoEnable = !allowEmptyReturn
        if view.enablesReturnKeyAutomatically != shouldAutoEnable {
            view.enablesReturnKeyAutomatically = shouldAutoEnable
            if view.isFirstResponder { view.reloadInputViews() }
        }
        if view.text != text { view.text = text }
        if focused != view.isFirstResponder {
            DispatchQueue.main.async { _ = focused ? view.becomeFirstResponder() : view.resignFirstResponder() }
        }
    }
    func sizeThatFits(_ proposal: ProposedViewSize, uiView view: ReturnTextView, context: Context) -> CGSize? {
        guard let width = proposal.width, width.isFinite, width > 0 else { return nil }
        // Beyond its line limit or the offered height (a landscape keyboard leaves little), it scrolls.
        let line = ceil(view.font?.lineHeight ?? 22), limit = line * CGFloat(maxLines)
        let height = ceil(view.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude)).height)
        return CGSize(width: width, height: max(line, min(height, limit, proposal.height ?? .infinity)))
    }
    final class Coordinator: NSObject, UITextViewDelegate {
        var parent: ReturnTextField
        init(_ parent: ReturnTextField) { self.parent = parent }
        func textViewDidChange(_ view: UITextView) { parent.text = view.text; view.invalidateIntrinsicContentSize() }
        func textViewDidBeginEditing(_ view: UITextView) { if !parent.focused { parent.focused = true } }
        func textViewDidEndEditing(_ view: UITextView) { if parent.focused { parent.focused = false } }
    }
}
final class ReturnTextView: UITextView {
    var onReturn: (() -> Void)?
    var onTab: (() -> Bool)?
    override init(frame: CGRect, textContainer: NSTextContainer?) {
        super.init(frame: frame, textContainer: textContainer)
        returnKeyType = .send
        enablesReturnKeyAutomatically = true
    }
    required init?(coder: NSCoder) { super.init(coder: coder) }
    private var allowLiteralNewline = false
    override func insertText(_ text: String) {
        if !allowLiteralNewline, text == "\n", markedTextRange == nil, let onReturn {
            onReturn()
            return
        }
        super.insertText(text)
    }
    override func paste(_ sender: Any?) {
        allowLiteralNewline = true
        defer { allowLiteralNewline = false }
        super.paste(sender)
    }
    /// The Return or Tab press taken by the composer. Only its own release is withheld:
    /// the text system must see every other press end, or Shift can stay held.
    private var taken: UIPress?
    // Only presses carry the key; a UIKeyCommand for Return never fires in a text view.
    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        if let press = presses.first, presses.count == 1, markedTextRange == nil, let key = press.key {
            if onReturn != nil, [.keyboardReturnOrEnter, .keypadEnter].contains(key.keyCode),
               !key.modifierFlags.contains(.command) {
                taken = press
                if !key.modifierFlags.isDisjoint(with: [.shift, .alternate, .control]) {
                    super.insertText("\n")
                } else {
                    onReturn?()
                }
                return
            }
            if key.keyCode == .keyboardTab,
               key.modifierFlags.isDisjoint(with: [.shift, .alternate, .command, .control]),
               onTab?() == true {
                taken = press
                return
            }
            if !key.modifierFlags.isDisjoint(with: [.control, .alternate]) {
                allowLiteralNewline = true
                defer { allowLiteralNewline = false }
                super.pressesBegan(presses, with: event)
                return
            }
        }
        super.pressesBegan(presses, with: event)
    }
    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let rest = release(presses); if !rest.isEmpty { super.pressesEnded(rest, with: event) }
    }
    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let rest = release(presses); if !rest.isEmpty { super.pressesCancelled(rest, with: event) }
    }
    override func pressesChanged(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let rest = presses.filter { $0 !== taken }; if !rest.isEmpty { super.pressesChanged(rest, with: event) }
    }
    private func release(_ presses: Set<UIPress>) -> Set<UIPress> {
        guard let taken, presses.contains(taken) else { return presses }
        self.taken = nil
        return presses.filter { $0 !== taken }
    }
}
