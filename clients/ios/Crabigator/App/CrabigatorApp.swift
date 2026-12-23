import SwiftUI
import UserNotifications

@main struct CrabigatorApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var model = SessionModel()
    @Environment(\.scenePhase) private var phase
    var body: some Scene {
        WindowGroup {
            content.preferredColorScheme(.dark).tint(Crab.orange)
                .onAppear {
                    #if DEBUG
                    if ProcessInfo.processInfo.environment["CRABIGATOR_OPEN_TOPLINE"] == "1" {
                        model.navigation.conductor = false
                        model.navigation.topline = true
                        model.navigation.expanded = true
                    }
                    #endif
                    delegate.model = model; model.start()
                }
                .onChange(of: phase, initial: true) { _, phase in
                    if phase == .active { Task { await NotificationContent.removeCompletions() } }
                    #if targetEnvironment(macCatalyst)
                    if phase == .background { model.stop() } else { model.start() }
                    #else
                    if phase == .active { model.start() } else { model.stop() }
                    #endif
                }
                .onOpenURL { url in
                    if url.scheme == "crabigator", url.host == "session", let id = url.pathComponents.dropFirst().first { Task { await model.open(id) } }
                    if url.scheme == "crabigator", url.host == "pair", let token = API.pairingToken(from: url) { Task { await model.pair(code: token, origin: model.origin) } }
                }
        }
    }
    private var rootView: some View {
        let connection = Credentials.shared.connection()
        let pairedAndActive = model.paired && phase == .active
        // A new account gets new view state, including Conductor's conversation and draft.
        return RootView(model: model).id(model.paired ? connection.origin + "|" + connection.token : "unpaired")
            .task(id: pairedAndActive) {
                if pairedAndActive { await Notifications.shared.requestPermissionIfNeeded() }
            }
    }
    @ViewBuilder private var content: some View {
        #if DEBUG
        if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_LAYOUT"] == "1" {
            AdaptiveLayoutFixture(model: model)
        } else if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_DEMO"] == "1" {
            DemoView()
        } else if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_QUESTIONS"] == "1" {
            QuestionTransitionFixture()
        } else if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_CONDUCTOR"] == "1" {
            ConductorFixture(model: model)
        } else if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_VOICE"] == "1" {
            VoiceComposerFixture()
        } else if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_LINKS"] == "1" {
            TerminalLinksFixture()
        } else if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_MOMENTUM"] == "1" {
            TerminalMomentumFixture()
        } else if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_MODULES"] == "1" {
            SessionModulesFixture()
        } else { rootView }
        #else
        rootView
        #endif
    }
}
final class AppDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    weak var model: SessionModel? {
        didSet { if let model, let id = pendingOpen { pendingOpen = nil; Task { await model.open(id) } } }
    }
    /// A notification tapped while the app launched, before its window had a model.
    private var pendingOpen: String?
    func application(_ application: UIApplication, didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        UNUserNotificationCenter.current().delegate = self
        Task { @MainActor in
            await Notifications.shared.installCategories(); UIApplication.shared.registerForRemoteNotifications()
            #if targetEnvironment(macCatalyst)
            Notifications.shared.startStream()
            #endif
            #if DEBUG
            // Posts a prompt notification from a snapshot, or from a live session's
            // current one, through the service extension's code, for device checks.
            let env = ProcessInfo.processInfo.environment
            var snapshot = env["CRABIGATOR_TEST_NOTIFICATION"].flatMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? JSON }
            if let id = env["CRABIGATOR_TEST_NOTIFICATION_SESSION"] { snapshot = try? await API.shared.snapshot(id); snapshot?["id"] = id }
            if let snapshot {
                let id = snapshot.text("id", "fixture"), content = NotificationContent.content(snapshot, id: id)
                await NotificationContent.register()
                try? await UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: id, content: content, trigger: UNTimeIntervalNotificationTrigger(timeInterval: 3, repeats: false)))
            }
            #endif
        }
        return true
    }
    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        Credentials.defaults.set(deviceToken.map { String(format: "%02x", $0) }.joined(), forKey: "apnsToken")
        Task { await Notifications.shared.register() }
    }
    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) { Credentials.defaults.set(error.localizedDescription, forKey: "pushError") }
    func application(_ application: UIApplication, didReceiveRemoteNotification userInfo: [AnyHashable: Any], fetchCompletionHandler completionHandler: @escaping (UIBackgroundFetchResult) -> Void) {
        Task { @MainActor in
            let removed = await NotificationContent.removeResolved(by: userInfo)
            // iOS can retain only the latest background push while we are suspended.
            // Clean up any other delivered notifications within a tight budget so
            // slow networks never penalize future silent push deliveries.
            let remaining = await UNUserNotificationCenter.current().deliveredNotifications()
            if !remaining.isEmpty {
                await Notifications.shared.reconcileBackground(timeout: .seconds(5))
            } else {
                await Notifications.shared.refreshWatchActivity()
            }
            completionHandler(removed > 0 || !remaining.isEmpty ? .newData : .noData)
        }
    }
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification, withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        Task { @MainActor in
            let info = notification.request.content.userInfo
            if let id = info[NotificationContent.completedSessionKey] as? String {
                let viewing = model?.selectionID == id && model?.navigation.expanded == false && model?.navigation.conductor == false
                completionHandler(viewing || notification.request.content.interruptionLevel == .passive ? [] : [.banner, .sound])
                return
            }
            if let id = info["session_id"] as? String, let snap = try? await API.shared.snapshot(id), !NotificationContent.answerable(snap) {
                await NotificationContent.remove(id: id)
                await Notifications.shared.refreshWatchActivity()
                completionHandler([]); return
            }
            await Notifications.shared.refreshWatchActivity(expectingDelivery: true)
            if notification.request.content.interruptionLevel == .passive && notification.request.content.sound == nil {
                completionHandler([.list]); return
            }
            completionHandler(notification.request.content.sound != nil ? [.banner, .list, .sound] : [.banner, .list])
        }
    }
    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler completionHandler: @escaping () -> Void) {
        Task { @MainActor in
            defer { completionHandler() }
            guard let id = NotificationContent.targetSession(response.notification.request.content.userInfo) else { return }
            if [UNNotificationDefaultActionIdentifier, NotificationContent.open].contains(response.actionIdentifier) {
                if let model { await model.open(id) } else { pendingOpen = id }
                return
            }
            if response.actionIdentifier == UNNotificationDismissActionIdentifier { return }
            await Notifications.shared.respond(response, id: id)
        }
    }
}
struct RootView: View {
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    @Environment(\.self) private var environmentValues
    @StateObject private var conductor: ConductorModel
    @ObservedObject var model: SessionModel
    @State private var outgoing: SessionStream?
    @State private var pageOffset: CGFloat = 0
    @State private var outgoingOffset: CGFloat = 0
    @State private var navigation = 0
    @State private var searching = false
    @AppStorage("sessionSplit.flat") private var flatSplit = 0.0
    @AppStorage("sessionSplit.book") private var bookSplit = 0.0
    @GestureState private var dividerDrag: CGFloat?
    @State private var lastDividerTouch: Date?
    init(model: SessionModel, conductor: ConductorModel? = nil) {
        self.model = model
        _conductor = StateObject(wrappedValue: conductor ?? ConductorModel())
    }
    private var hideSessionStatusBar: Bool {
        #if targetEnvironment(macCatalyst)
        return false
        #else
        var hasVerticalTrailingRail = false
        if #available(iOS 27.1, *) {
            hasVerticalTrailingRail = environmentValues.toolbarVerticalEdge == .trailing
        }
        return SessionDetailLayout.hidesStatusBar(
            hasSystemVerticalTrailingRail: hasVerticalTrailingRail,
            wide: horizontalSizeClass == .regular,
            showingSession: model.paired && model.selectionID != nil && !model.navigation.expanded,
            conductor: model.navigation.conductor
        )
        #endif
    }
    var body: some View {
        mainContent
            .statusBarHidden(hideSessionStatusBar)
            #if targetEnvironment(macCatalyst)
            .background {
                MacWindowToolbar {
                    HStack(spacing: 0) {
                        if model.paired && !model.navigation.conductor {
                            BoardToolbarActions(model: model, expanded: $model.navigation.expanded, searching: $searching,
                                               canExpand: horizontalSizeClass == .regular && model.selectionID != nil)
                        }
                    }
                    // Catalyst sizes the native toolbar item before the saved session finishes loading.
                    .frame(width: 4 * 44 + 3 * 4, alignment: .trailing)
                }
            }
            #endif
    }
    private var mainContent: some View {
        VStack(spacing: 0) {
            if let error = model.error { HStack { Text(error).font(.caption); Spacer(); Button("Dismiss") { model.error = nil } }.padding(10).background(Crab.red.opacity(0.25)) }
            if !model.paired {
                OnboardingView(model: model)
            } else {
                GeometryReader { safe in
                    if horizontalSizeClass != .regular {
                        PhoneNavigation(model: model, listMode: $model.navigation.listMode, expanded: $model.navigation.expanded, searching: $searching)
                            .ignoresSafeArea(.container, edges: [.leading, .trailing])
                    } else {
                        GeometryReader { geometry in
                            splitView(in: geometry, safe: safe.safeAreaInsets)
                        }
                        .ignoresSafeArea(.container, edges: model.navigation.expanded ? [] : .horizontal)
                    }
                }
            }
        }.background(Crab.ink).foregroundStyle(Color(uiColor: TerminalText.rgb(0xE9EEF4)))
            .opacity(model.paired && model.navigation.conductor ? 0 : 1)
            .allowsHitTesting(!(model.paired && model.navigation.conductor))
            .accessibilityHidden(model.paired && model.navigation.conductor)
            .overlay { if model.paired && model.navigation.conductor { ConductorView(model: model, conductor: conductor) } }
    }
    private func bookFold(in geometry: GeometryProxy) -> CGRect? {
        #if DEBUG
        if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_BOOK"] == "1" {
            return CGRect(x: geometry.size.width / 2 - 12, y: 0, width: 24, height: geometry.size.height)
        }
        #endif
        if #available(iOS 27.1, *) {
            return geometry.reservedRegions(kind: .division).first {
                $0.frame.height > $0.frame.width && $0.frame.minX > 0 && $0.frame.maxX < geometry.size.width
            }?.frame
        }
        return nil
    }
    private func splitView(in geometry: GeometryProxy, safe: EdgeInsets) -> some View {
        let fold = bookFold(in: geometry)
        let split = fold == nil ? $flatSplit : $bookSplit
        let right = model.preferences.sidebarRight
        let expanded = model.navigation.expanded
        let boardInset = expanded ? 0 : (right ? safe.trailing : safe.leading)
        let columns = SessionColumns(width: geometry.size.width, sidebarRight: right, division: fold,
                                     fraction: split.wrappedValue, boardInset: boardInset)
        let sidebar = columns.dragged(by: dividerDrag ?? 0)
        let detailWidth = columns.available - sidebar
        return ZStack(alignment: right ? .trailing : .leading) {
            detail(headerInset: right ? safe.leading : safe.trailing)
                .frame(width: detailWidth)
                .padding(right ? .trailing : .leading, sidebar + columns.gap)
            BoardView(model: model, listMode: $model.navigation.listMode, expanded: $model.navigation.expanded,
                      wide: true, searching: $searching, headerInset: boardInset) { session, order in
                select(session, order: order, width: detailWidth)
            }
            .frame(width: expanded ? geometry.size.width : sidebar)
            .clipped()
            .animation(.easeInOut(duration: 0.36), value: expanded)
            if !expanded && columns.canResize {
                divider(columns, split: split, sidebar: sidebar)
                    .id(fold != nil)
                    .offset(x: (right ? -1 : 1) * (sidebar + columns.gap / 2 - 22))
            }
        }.clipped()
    }
    private func divider(_ columns: SessionColumns, split: Binding<Double>, sidebar: CGFloat) -> some View {
        let dragging = dividerDrag != nil
        let visible = dragging || lastDividerTouch != nil
        return ZStack {
            Crab.line.frame(width: columns.gap).allowsHitTesting(false)
            // Keep the full line tappable without covering controls along the pane edges.
            Color.clear.frame(width: 16).contentShape(Rectangle())
            Capsule()
                .fill(dragging ? Crab.orange : Crab.dim)
                .frame(width: dragging ? 6 : 5, height: 44)
                .background(Capsule().fill(Crab.ink).padding(-3))
                .opacity(visible ? 1 : 0)
                .animation(.easeOut(duration: 0.15), value: visible)
                .frame(width: 44, height: 88)
                .contentShape(Rectangle())
        }
        .gesture(DragGesture(minimumDistance: 2, coordinateSpace: .global)
            .updating($dividerDrag) { value, delta, _ in delta = value.translation.width }
            .onEnded { value in
                split.wrappedValue = columns.dragged(by: value.translation.width) / columns.available
                lastDividerTouch = .now
            })
        .onTapGesture(count: 2) { split.wrappedValue = 0; lastDividerTouch = .now }
        .onTapGesture { lastDividerTouch = .now }
        .task(id: lastDividerTouch) {
            guard lastDividerTouch != nil else { return }
            try? await Task.sleep(for: .seconds(2))
            if !Task.isCancelled { lastDividerTouch = nil }
        }
        .onDisappear { lastDividerTouch = nil }
        .accessibilityElement()
        .accessibilityLabel("Session width")
        .accessibilityIdentifier(visible ? "Session width handle" : "Session divider")
        .accessibilityValue(Text(Double(1 - sidebar / columns.available), format: .percent.precision(.fractionLength(0))))
        .accessibilityAdjustableAction { direction in
            let delta = direction == .increment ? -0.05 : 0.05
            split.wrappedValue = columns.clamped(sidebar + delta * columns.available) / columns.available
        }
        .accessibilityAction(named: "Reset session width") { split.wrappedValue = 0 }
    }
    @ViewBuilder private func detail(headerInset: CGFloat) -> some View {
        ZStack {
            if model.selectionID == nil && outgoing == nil {
                if !model.navigation.expanded {
                    VStack(spacing: 12) { Image(systemName: "terminal").font(.system(size: 40)).opacity(0.4); Text("Select a session").font(.system(size: 14)) }.foregroundStyle(Crab.muted).frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            } else {
                if model.selectionID != nil {
                    SessionDetail(model: model, stream: model.stream, wide: true, active: !model.navigation.expanded, close: close, headerInset: headerInset).offset(x: pageOffset)
                }
                if let outgoing { SessionDetail(model: model, stream: outgoing, wide: true, active: false, close: {}, headerInset: headerInset).allowsHitTesting(false).accessibilityHidden(true).offset(x: outgoingOffset) }
            }
        }.background(Crab.ink).clipped().accessibilityHidden(model.navigation.expanded)
    }
    func close() {
        navigation += 1; let epoch = navigation
        if let old = model.stream.selected {
            let frozen = SessionStream(); frozen.selected = old; frozen.history = model.stream.history; frozen.screen = model.stream.screen; frozen.historyLoaded = true; frozen.screenLoaded = true; frozen.details = model.stream.details
            outgoing = frozen; outgoingOffset = 0
        }
        withAnimation(.easeInOut(duration: 0.36)) { model.close(); pageOffset = 0 }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.38) { if navigation == epoch { outgoing = nil } }
    }
    func select(_ session: Session, order: [Session], width: CGFloat) {
        navigation += 1; let epoch = navigation
        if let old = model.stream.selected, old.id != session.id {
            let frozen = SessionStream(); frozen.selected = old; frozen.history = model.stream.history; frozen.screen = model.stream.screen; frozen.historyLoaded = true; frozen.screenLoaded = true; frozen.details = model.stream.details
            outgoing = frozen
        }
        model.select(session, order: order)
        if outgoing != nil {
            let distance = CGFloat(model.pageDirection) * width
            outgoingOffset = 0; pageOffset = distance
            DispatchQueue.main.async {
                withAnimation(.easeInOut(duration: 0.36)) { outgoingOffset = -distance; pageOffset = 0; model.navigation.expanded = false }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.38) { if navigation == epoch { outgoing = nil } }
            }
        } else { withAnimation(.easeInOut(duration: 0.36)) { model.navigation.expanded = false } }
    }
}

/// The fold locates the default grip. Its margins don't take space from either pane.
struct SessionColumns {
    let sidebar: CGFloat, gap: CGFloat, available: CGFloat
    private let sidebarRight: Bool
    private let limits: ClosedRange<CGFloat>
    var detail: CGFloat { available - sidebar }
    var canResize: Bool { limits.lowerBound < limits.upperBound }
    init(width: CGFloat, sidebarRight: Bool, division: CGRect? = nil, fraction: Double = 0, boardInset: CGFloat = 0) {
        self.sidebarRight = sidebarRight
        gap = min(1, max(0, width))
        available = max(0, width - gap)
        let minimum = min(max(260, 212 + boardInset), available * 0.46)
        limits = minimum...max(minimum, available - 320)
        var desired = min(360, available * 0.42)
        if let division, division.minX > 0, division.maxX < width {
            desired = (sidebarRight ? width - division.midX : division.midX) - gap / 2
        }
        if fraction > 0 && fraction < 1 { desired = available * fraction }
        sidebar = min(limits.upperBound, max(limits.lowerBound, desired))
    }
    func clamped(_ width: CGFloat) -> CGFloat { min(limits.upperBound, max(limits.lowerBound, width)) }
    func dragged(by delta: CGFloat) -> CGFloat { clamped(sidebar + (sidebarRight ? -delta : delta)) }
}

#if targetEnvironment(macCatalyst)
/// Keeps the traffic lights, app mark and board controls in the window's native drag region.
private struct MacWindowToolbar<Controls: View>: UIViewControllerRepresentable {
    @ViewBuilder var controls: Controls
    private var configuration: some UIContentConfiguration {
        UIHostingConfiguration { controls.fixedSize().tint(Crab.orange) }.margins(.all, 0)
    }
    func makeUIViewController(context: Context) -> Controller { Controller(configuration.makeContentView()) }
    func updateUIViewController(_ controller: Controller, context: Context) { controller.controlsView.configuration = configuration }

    final class Controller: UIViewController, NSToolbarDelegate {
        let controlsView: UIView & UIContentView
        private let toolbar = NSToolbar(identifier: "CrabigatorBoard")
        private var windowGeometry: NSKeyValueObservation?
        private let sizeKey = "macWindowSize"
        private let logoID = NSToolbarItem.Identifier("CrabigatorLogo")
        private let controlsID = NSToolbarItem.Identifier("BoardControls")

        init(_ controlsView: UIView & UIContentView) {
            self.controlsView = controlsView
            super.init(nibName: nil, bundle: nil)
            toolbar.displayMode = .iconOnly
            toolbar.delegate = self
        }
        required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

        override func viewIsAppearing(_ animated: Bool) {
            super.viewIsAppearing(animated)
            guard let scene = view.window?.windowScene, let titlebar = scene.titlebar else { return }
            if windowGeometry == nil { restoreWindowSize(in: scene) }
            titlebar.titleVisibility = .hidden
            titlebar.toolbarStyle = .unified
            titlebar.toolbar = toolbar
        }
        private func restoreWindowSize(in scene: UIWindowScene) {
            let defaults = UserDefaults.standard
            let frame = scene.effectiveGeometry.systemFrame
            let stored = defaults.dictionary(forKey: sizeKey)
            let size: CGSize
            if let width = stored?["width"] as? Double, let height = stored?["height"] as? Double,
               width > 0, height > 0 {
                size = CGSize(width: width, height: height)
            } else {
                size = CGSize(width: max(frame.width, 1440), height: max(frame.height, 900))
            }
            // Observe only changes. The system first offers its default frame on each new scene.
            windowGeometry = scene.observe(\.effectiveGeometry, options: [.old, .new]) { [sizeKey] scene, change in
                guard let newSize = change.newValue?.systemFrame.size, change.oldValue?.systemFrame.size != newSize,
                      newSize.width > 0, newSize.height > 0, !scene.isFullScreen else { return }
                defaults.set(["width": newSize.width, "height": newSize.height], forKey: sizeKey)
            }
            if !scene.isFullScreen && frame.size != size {
                scene.requestGeometryUpdate(.Mac(systemFrame: CGRect(origin: frame.origin, size: size)))
            }
        }

        func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
            [logoID, .flexibleSpace, controlsID]
        }
        func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
            toolbarDefaultItemIdentifiers(toolbar)
        }
        func toolbar(_ toolbar: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier,
                     willBeInsertedIntoToolbar flag: Bool) -> NSToolbarItem? {
            if id == logoID {
                let item = NSToolbarItem(itemIdentifier: id)
                item.label = "Crabigator"
                item.image = UIImage(named: "Crabigator")?.withRenderingMode(.alwaysOriginal)
                item.isBordered = false
                return item
            }
            guard id == controlsID else { return nil }
            let item = NSUIViewToolbarItem(itemIdentifier: id, uiView: controlsView)
            item.isBordered = false
            return item
        }
    }
}
#endif
