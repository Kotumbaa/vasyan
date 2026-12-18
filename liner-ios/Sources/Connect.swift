import SwiftUI
import Network

struct WireTrack: Codable {
    let id, title, artist, coverUrl: String
    let durationMs: Double

    init(_ track: Track) {
        id = track.id; title = track.title; artist = track.artist
        coverUrl = track.artwork?.absoluteString ?? ""; durationMs = PeerBeacon.milliseconds((track.durationMs ?? 0) / 1000)
    }

    var song: Track {
        .song(id: id, title: title, artist: artist, length: durationMs, image: coverUrl)
    }
}

struct Packet: Codable {
    var type: String
    var deviceId: String?
    var deviceName: String?
    var platform: String?
    var userId: String?
    var track: WireTrack?
    var isPlaying: Bool?
    var isSlave: Bool?
    var positionMs: Double?
    var durationMs: Double?
    var updatedAt: Double?
    var action: String?
    var volume: Double?
    var queue: [WireTrack]?
    var startIndex: Int?
    var shuffle: Bool?
}

// Pair only after the user selects a private IPv4 host.
@MainActor final class Connect: ObservableObject {
    @Published private(set) var peer: String?
    @Published private(set) var remote: Packet?
    @Published private(set) var pending = false
    @Published var error: String?
    private var socket: URLSessionWebSocketTask?
    private var reader: Task<Void, Never>?
    private var updates: Task<Void, Never>?
    private let id = UUID().uuidString
    private weak var player: Player?
    @Published private var claim = PlaybackClaim()
    func claimPhone() {
        guard peer != nil else { return }
        if !claim.phone && remote?.isPlaying == true { command("pause") }
        claim.set(true)
    }
    var remoteSong: Track? {
        guard peer != nil, claim.remote(playing: remote?.isPlaying == true, slave: remote?.isSlave == true,
                                        busy: player?.playing == true || player?.loading == true) else { return nil }
        return remote?.track?.song
    }

    func disconnect() {
        reader?.cancel(); updates?.cancel()
        player?.volume(1)
        socket?.cancel(with: .goingAway, reason: nil)
        socket = nil; pending = false; peer = nil; remote = nil; claim.set(false)
        player?.publish()
    }

    func last(_ uid: String) -> DesktopPeer? {
        guard let data = UserDefaults.standard.data(forKey: "desktop." + uid) else { return nil }
        return try? JSONDecoder().decode(DesktopPeer.self, from: data)
    }

    func forget(_ uid: String) {
        UserDefaults.standard.removeObject(forKey: "desktop." + uid)
    }

    func connect(_ host: String, player: Player, uid: String, expected: String? = nil) {
        guard uid == player.account?.uid else { return }
        disconnect(); error = nil
        guard let url = PrivateAddress.socket(host) else {
            error = "Укажи локальный IPv4 компьютера, например 192.168.1.12."
            return
        }
        self.player = player
        let ws = Worker.live.http.webSocketTask(with: url)
        socket = ws; pending = true
        ws.resume()
        send(Packet(type: "hello", deviceId: id, deviceName: "iPhone", platform: "ios", userId: uid))
        reader = Task {
            do {
                while socket === ws {
                    let reply = try await ws.receive()
                    guard socket === ws, player.account?.uid == uid else { return }
                    let data: Data
                    switch reply {
                    case .string(let str): data = Data(str.utf8)
                    case .data(let bytes): data = bytes
                    @unknown default: continue
                    }
                    guard let p = try? JSONDecoder().decode(Packet.self, from: data) else { continue }
                    if p.type == "hello" {
                        guard p.userId == uid && p.platform == "desktop" else {
                            throw ServiceError(message: "Войди в тот же аккаунт на компьютере.")
                        }
                        guard pending, let desktop = DesktopPeer.accept(ip: host, name: p.deviceName, id: p.deviceId,
                            expected: expected, platform: p.platform, user: p.userId, account: uid) else {
                            throw ServiceError(message: "Устройство изменилось. Проверь компьютер и повтори поиск.")
                        }
                        UserDefaults.standard.set(try JSONEncoder().encode(desktop), forKey: "desktop." + uid)
                        pending = false; peer = desktop.name
                    } else if peer != nil {
                        if p.type == "state" {
                            remote = p
                            claim.receive(playing: p.isPlaying == true, busy: player.playing || player.loading)
                            player.publish()
                        }
                        if p.type == "command" { apply(p, player) }
                    }
                }
            } catch {
                if socket === ws { disconnect(); self.error = error.localizedDescription }
            }
        }
        updates = Task {
            var attempts = 0
            while socket === ws && !Task.isCancelled {
                if peer != nil {
                    if player.playing && !claim.phone { claimPhone() }
                    let song = player.track.flatMap { $0.local ? nil : WireTrack($0) }
                    send(Packet(type: "state", deviceId: id, deviceName: "iPhone", platform: "ios",
                                track: song, isPlaying: player.playing && song != nil,
                                isSlave: claim.phone && song != nil, positionMs: PeerBeacon.milliseconds(player.time.seconds),
                                durationMs: PeerBeacon.milliseconds(player.duration), updatedAt: PeerBeacon.milliseconds(Date().timeIntervalSince1970),
                                volume: player.level))
                } else {
                    attempts += 1
                    if attempts > 16 { disconnect(); error = "Компьютер не ответил."; return }
                }
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }

    private func send(_ packet: Packet) {
        guard let ws = socket, let bytes = try? JSONEncoder().encode(packet) else { return }
        ws.send(.string(String(decoding: bytes, as: UTF8.self))) { [weak self] failure in
            guard let failure else { return }
            Task { @MainActor in
                if self?.socket === ws { self?.disconnect(); self?.error = failure.localizedDescription }
            }
        }
    }

    func command(_ action: String, seconds: Double? = nil, volume: Double? = nil) {
        guard peer != nil else { return }
        send(Packet(type: "command", positionMs: seconds.map(PeerBeacon.milliseconds), action: action, volume: volume))
    }

    func transfer(toPhone: Bool) {
        guard let player, peer != nil else { return }
        claim.set(toPhone)
        if toPhone, let song = remote?.track?.song {
            player.start([song], seconds: (remote?.positionMs ?? 0) / 1000)
            command("handoff")
        } else if !toPhone, let song = player.track, !song.local {
            player.pause()
            send(Packet(type: "command", track: WireTrack(song), positionMs: PeerBeacon.milliseconds(player.time.seconds),
                        action: "handoff", queue: player.queue.dropFirst(player.index).prefix(50)
                            .filter { !$0.local }.map(WireTrack.init), startIndex: 0))
        }
    }

    func playOnDesktop(_ song: Track) {
        guard peer != nil, !song.local else { return }
        player?.pause()
        claim.set(false)
        send(Packet(type: "command", track: WireTrack(song), action: "play",
                    queue: [WireTrack(song)], startIndex: 0))
    }

    private func apply(_ p: Packet, _ player: Player) {
        switch p.action {
        case "play", "handoff":
            var queue = (p.queue ?? []).prefix(500).map(\.song)
            var i = p.startIndex ?? 0
            if let song = p.track?.song, !queue.indices.contains(i) || queue[i].id != song.id {
                queue = [song]; i = 0
            }
            guard !queue.isEmpty else {
                if p.action == "play" { claimPhone(); player.resume() }
                else { player.pause(); claim.set(false); player.publish() }
                return
            }
            guard !queue.contains(where: \.local) else { return }
            claimPhone()
            player.start(queue, at: queue.indices.contains(i) ? i : 0, seconds: (p.positionMs ?? 0)/1000)
            if p.shuffle == true { player.shuffle() }
        case "pause": player.pause()
        case "toggle": player.toggle()
        case "next": player.next()
        case "prev": player.previous()
        case "seek": player.seek((p.positionMs ?? 0)/1000)
        case "setVolume": player.volume(p.volume ?? 1)
        default: break
        }
    }
}

struct Devices: View {
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    @EnvironmentObject var lan: Connect
    @Environment(\.scenePhase) var phase
    @StateObject private var nearby = Nearby()
    @ViewState private var host = ""
    @ViewState private var previous: DesktopPeer?
    @ViewState private var manual = false

    private func discover() {
        guard phase == .active, let uid = account.uid, lan.peer == nil, !lan.pending else { return }
        previous = lan.last(uid)
        nearby.start(uid: uid, last: previous?.ip ?? "")
    }

    private func device(_ peer: DesktopPeer, uid: String, live: Bool) -> some View {
        Button { lan.connect(peer.ip, player: player, uid: uid, expected: peer.id) } label: {
            HStack(spacing: 13) {
                Image(systemName: "laptopcomputer").font(.title3).foregroundStyle(accent)
                    .frame(width: 42, height: 42).background(accent.opacity(0.12), in: Circle())
                VStack(alignment: .leading, spacing: 4) {
                    Text(peer.name).font(.headline).foregroundStyle(.primary)
                    Text(live ? "В этой сети · \(peer.ip)" : "Прошлое подключение · доступность неизвестна")
                        .font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.secondary)
            }.contentShape(Rectangle())
        }.disabled(lan.pending)
    }
    @ViewState private var drag: Double?
    @ViewState private var level: Double?
    var body: some View {
        Form {
            if let peer = lan.peer {
                Section(peer) {
                    if let remote = lan.remote, let song = remote.track {
                        Text(song.title).font(.headline)
                        Text(song.artist).foregroundStyle(.secondary)
                        let length = max(1, (remote.durationMs ?? 0)/1000)
                        Slider(value: Binding(get: { min(length, max(0, drag ?? (remote.positionMs ?? 0)/1000)) },
                                              set: { drag = $0 }), in: 0...length) { editing in
                            if !editing { lan.command("seek", seconds: drag); drag = nil }
                        }
                        HStack {
                            Button { lan.command("prev") } label: { Image(systemName: "backward.end.fill") }
                            Spacer()
                            Button { lan.command("toggle") } label: {
                                Image(systemName: remote.isPlaying == true ? "pause.fill" : "play.fill")
                            }
                            Spacer()
                            Button { lan.command("next") } label: { Image(systemName: "forward.end.fill") }
                        }.buttonStyle(.borderless).font(.title2).padding()
                        HStack {
                            Image(systemName: "speaker.wave.2")
                            Slider(value: Binding(get: { min(1, max(0, level ?? remote.volume ?? 1)) },
                                                  set: { level = $0 }), in: 0...1) { editing in
                                if !editing { lan.command("setVolume", volume: level); level = nil }
                            }.accessibilityLabel("Громкость компьютера")
                        }
                        Button("Продолжить на iPhone") { lan.transfer(toPhone: true) }
                    } else { Text("Запусти трек на компьютере.") }
                    if player.track?.local == false {
                        Button("Продолжить на компьютере") { lan.transfer(toPhone: false) }
                    }
                }
            } else if let uid = account.uid {
                Section {
                    VStack(spacing: 10) {
                        Image(systemName: "laptopcomputer.and.iphone").font(.system(size: 38, weight: .medium))
                            .foregroundStyle(accent).padding(.bottom, 4)
                        Text("Слушать на компьютере").font(.title3.bold())
                        Text("Открой Vasyan на компьютере в той же сети Wi-Fi и войди в тот же аккаунт.")
                            .font(.subheadline).foregroundStyle(.secondary)
                    }.multilineTextAlignment(.center).frame(maxWidth: .infinity).padding(.vertical, 12)
                }
                Section {
                    ForEach(nearby.hosts.keys.sorted(), id: \.self) { ip in
                        if let peer = nearby.hosts[ip] { device(peer, uid: uid, live: true) }
                    }
                    if let previous, nearby.hosts[previous.ip] == nil,
                       !nearby.hosts.values.contains(where: { $0.id == previous.id }) {
                        device(previous, uid: uid, live: false)
                    }
                    if lan.pending || nearby.searching {
                        HStack(spacing: 12) {
                            ProgressView()
                            Text(lan.pending ? "Подключаемся…" : "Ищем в локальной сети…").foregroundStyle(.secondary)
                        }
                    } else {
                        if nearby.empty {
                            Text("Компьютер не найден. Разреши Vasyan доступ к локальной сети в настройках iPhone или введи адрес вручную.")
                                .font(.footnote).foregroundStyle(.secondary)
                        }
                        Button("Повторить поиск", systemImage: "arrow.clockwise", action: discover)
                    }
                } header: { Text("Компьютеры") } footer: {
                    Text("Подключайся только в доверенной сети. ID аккаунта, сведения о треках и команды передаются без шифрования. Совпадение ID не подтверждает личность устройства.")
                }
                Section {
                    DisclosureGroup("Подключить по IP", isExpanded: $manual) {
                        TextField("192.168.1.12", text: $host).keyboardType(.numbersAndPunctuation)
                        Text("На Mac открой настройки Wi-Fi → Подробнее → TCP/IP.").font(.footnote).foregroundStyle(.secondary)
                        Button("Подключиться") { lan.connect(host, player: player, uid: uid) }
                            .disabled(lan.pending || PrivateAddress.socket(host) == nil)
                    }
                    if previous != nil {
                        Button("Забыть прошлое подключение") { lan.forget(uid); previous = nil; host = "" }
                    }
                }
            } else {
                Section {
                    SignInPrompt()
                } footer: { Text("Для поиска компьютера войди в один аккаунт Vasyan на обоих устройствах.") }
            }
            if lan.peer != nil || lan.pending { Button("Отключиться", role: .cancel) { lan.disconnect() } }
            if let error = lan.error { Text(error).foregroundStyle(.orange) }
        }.navigationTitle("Устройства").navigationBarTitleDisplayMode(.inline)
            .task(id: account.uid) { discover() }
            .onChange(of: lan.peer) { if lan.peer == nil { discover() } }
            .onDisappear { nearby.stop() }
            .onChange(of: phase) { if phase != .active { nearby.stop() } else { discover() } }
            .onChange(of: lan.pending) { if lan.pending { nearby.stop() } }
    }
}

// Listen briefly for Electron beacons. Probe the last selected host or a Vasyan Bonjour service.
@MainActor final class Nearby: NSObject, ObservableObject, NetServiceBrowserDelegate, NetServiceDelegate {
    private var browser: NetServiceBrowser?
    private var services: [NetService] = []
    private var user: String?
    private var probed = Set<String>()
    @Published private(set) var hosts: [String:DesktopPeer] = [:]
    @Published private(set) var searching = false
    @Published private(set) var empty = false
    private var listener: NWListener?
    private var sockets: [NWConnection] = []
    private var timeout: Task<Void,Never>?
    func stop() {
        timeout?.cancel(); timeout = nil
        browser?.stop(); browser = nil
        services.forEach { $0.stop() }; services.removeAll()
        user = nil; probed.removeAll()
        listener?.cancel(); listener = nil
        sockets.forEach { $0.cancel() }; sockets.removeAll()
        searching = false
    }
    func start(uid: String, last: String) {
        stop(); hosts = [:]; empty = false; searching = true
        user = uid
        browser = NetServiceBrowser()
        browser?.delegate = self
        browser?.searchForServices(ofType: "_vasyan._tcp.", inDomain: "local.")
        let udp = NWParameters.udp
        udp.prohibitedInterfaceTypes = [.cellular]
        udp.allowLocalEndpointReuse = true
        listener = try? NWListener(using: udp, on: 45788)
        listener?.newConnectionHandler = { [weak self] socket in
            Task { @MainActor in self?.listen(socket, uid: uid) }
        }
        listener?.start(queue: .main)
        probe(last)
        timeout = Task {
            try? await Task.sleep(for: .seconds(8))
            if !Task.isCancelled { empty = hosts.isEmpty; stop() }
        }
    }
    nonisolated func netServiceBrowser(_ browser: NetServiceBrowser, didFind service: NetService, moreComing: Bool) {
        Task { @MainActor in
            guard browser === self.browser, services.count < 32 else { return }
            services.append(service); service.delegate = self
            service.resolve(withTimeout: 4)
        }
    }
    nonisolated func netServiceDidResolveAddress(_ sender: NetService) {
        Task { @MainActor in
            guard services.contains(where: { $0 === sender }), sender.port == 45789 else { return }
            for data in (sender.addresses ?? []).prefix(8) where data.count >= MemoryLayout<sockaddr_in>.size {
                let addr = data.withUnsafeBytes { $0.loadUnaligned(as: sockaddr_in.self) }
                guard addr.sin_family == AF_INET else { continue }
                probe(String(cString: inet_ntoa(addr.sin_addr)))
            }
        }
    }
    private func probe(_ host: String) {
        guard let uid = user, let ip = PrivateAddress.socket(host)?.host,
              probed.count < 32, probed.insert(ip).inserted else { return }
        let udp = NWParameters.udp
        udp.prohibitedInterfaceTypes = [.cellular]
        let socket = NWConnection(host: NWEndpoint.Host(ip), port: 45788, using: udp)
        listen(socket, uid: uid)
        for probe in PeerBeacon.probes {
            socket.send(content: Data(probe.utf8), completion: .contentProcessed { _ in })
        }
    }
    private func listen(_ socket: NWConnection, uid: String) {
        guard searching, uid == user, sockets.count < 64, case .hostPort(let host, _) = socket.endpoint,
              let ip = PrivateAddress.socket(String(describing: host))?.host else { socket.cancel(); return }
        sockets.append(socket)
        socket.start(queue: .main)
        socket.receiveMessage { [weak self] data, _, _, _ in
            Task { @MainActor in
                guard let self, self.sockets.contains(where: { $0 === socket }) else { return }
                if let data, let desktop = PeerBeacon.parse(data, ip: ip, uid: uid) { self.hosts[ip] = desktop }
                socket.cancel()
            }
        }
    }
}
