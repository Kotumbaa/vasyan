import SwiftUI

struct WireTrack: Codable {
    let id, title, artist, coverUrl: String
    let durationMs: Double

    init(_ track: Track) {
        id = track.id; title = track.title; artist = track.artist
        coverUrl = track.artwork?.absoluteString ?? ""; durationMs = track.durationMs ?? 0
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
}

// Manual pairing on private IPv4 networks, no broadcast or multicast entitlement.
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
    @Published private var controlsPhone = false
    var remoteSong: Track? {
        guard peer != nil, !controlsPhone, remote?.isSlave != true,
              player?.playing != true, player?.loading != true else { return nil }
        return remote?.track?.song
    }

    func disconnect() {
        reader?.cancel(); updates?.cancel()
        player?.volume(1)
        socket?.cancel(with: .goingAway, reason: nil)
        socket = nil; pending = false; peer = nil; remote = nil; controlsPhone = false
    }

    func connect(_ host: String, player: Player, uid: String) {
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
                        pending = false; peer = p.deviceName ?? host
                    } else if peer != nil {
                        if p.type == "state" {
                            remote = p
                            if p.isPlaying == true && p.isSlave != true && !player.playing && !player.loading {
                                controlsPhone = false
                            }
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
                    if player.playing && !controlsPhone { controlsPhone = true }
                    let song = player.track.flatMap { $0.local ? nil : WireTrack($0) }
                    send(Packet(type: "state", deviceId: id, deviceName: "iPhone", platform: "ios",
                                track: song, isPlaying: player.playing && song != nil,
                                isSlave: controlsPhone && song != nil, positionMs: player.time.seconds * 1000,
                                durationMs: player.duration * 1000, updatedAt: Date().timeIntervalSince1970 * 1000,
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
        send(Packet(type: "command", positionMs: seconds.map { $0 * 1000 }, action: action, volume: volume))
    }

    func transfer(toPhone: Bool) {
        guard let player, peer != nil else { return }
        controlsPhone = toPhone
        if toPhone, let song = remote?.track?.song {
            player.start([song], seconds: (remote?.positionMs ?? 0) / 1000)
            command("handoff")
        } else if !toPhone, let song = player.track, !song.local {
            player.pause()
            send(Packet(type: "command", track: WireTrack(song), positionMs: player.time.seconds * 1000,
                        action: "handoff", queue: player.queue.dropFirst(player.index).prefix(50)
                            .filter { !$0.local }.map(WireTrack.init), startIndex: 0))
        }
    }

    private func apply(_ p: Packet, _ player: Player) {
        switch p.action {
        case "handoff":
            guard let song = p.track?.song else { player.pause(); controlsPhone = false; return }
            var queue = (p.queue ?? []).map(\.song)
            var i = p.startIndex ?? 0
            if !queue.indices.contains(i) || queue[i].id != song.id { queue = [song]; i = 0 }
            controlsPhone = true
            player.start(queue, at: i, seconds: (p.positionMs ?? 0)/1000)
        case "play": player.resume()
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
    @AppStorage("lanHost") private var host = ""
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
                    TextField("IPv4 компьютера", text: $host).keyboardType(.numbersAndPunctuation)
                    Button(lan.pending ? "Подключаемся…" : "Подключиться") {
                        lan.connect(host, player: player, uid: uid)
                    }.disabled(lan.pending)
                } footer: {
                    Text("Открой Vasyan Electron под тем же аккаунтом. На Mac адрес указан в настройках Wi-Fi → Подробнее → TCP/IP. Используй только доверенную сеть. Устройства обмениваются ID аккаунта, треками и командами без шифрования.")
                }
            } else { SignInPrompt() }
            if lan.peer != nil || lan.pending { Button("Отключиться", role: .cancel) { lan.disconnect() } }
            if let error = lan.error { Text(error).foregroundStyle(.orange) }
        }.navigationTitle("LAN Connect")
    }
}
