import Foundation

enum RepeatMode: Int, Codable { case off, all, one }

struct PlaybackQueue: Codable {
    var tracks: [Track] = []
    var index = 0
    var repeatMode = RepeatMode.off
    var shuffled = false
    private var original: [Track] = []
    var current: Track? { tracks.indices.contains(index) ? tracks[index] : nil }
    var next: Int? {
        if index + 1 < tracks.count { return index + 1 }
        return repeatMode == .all && !tracks.isEmpty ? 0 : nil
    }
    mutating func start(_ songs: [Track], at i: Int) {
        tracks = songs
        index = i
        shuffled = false
        original = []
    }
    mutating func shuffle() {
        guard let song = current else { return }
        if shuffled {
            tracks = original
            index = tracks.firstIndex(of: song) ?? 0
            original = []
        } else {
            original = tracks
            tracks.remove(at: index)
            tracks.shuffle()
            tracks.insert(song, at: 0)
            index = 0
        }
        shuffled.toggle()
    }
    mutating func add(_ song: Track, next: Bool) {
        tracks.insert(song, at: next ? min(tracks.count, index + 1) : tracks.count)
        if shuffled { original.append(song) }
    }
    mutating func remove(_ i: Int) {
        guard tracks.indices.contains(i), i != index else { return }
        let removed = tracks.remove(at: i)
        if i < index { index -= 1 }
        if let j = original.firstIndex(of: removed) { original.remove(at: j) }
    }
    mutating func move(_ i: Int, to j: Int) {
        guard tracks.indices.contains(i), tracks.indices.contains(j) else { return }
        tracks.insert(tracks.remove(at: i), at: j)
        if index == i { index = j }
        else if i < index && j >= index { index -= 1 }
        else if i > index && j <= index { index += 1 }
    }
}

enum PrivateAddress {
    static func socket(_ input: String) -> URL? {
        let ip = input.trimmingCharacters(in: .whitespacesAndNewlines)
        let parts = ip.split(separator: ".", omittingEmptySubsequences: false)
        let numbers = parts.compactMap { UInt8($0) }
        guard numbers.count == 4, numbers.map(String.init).joined(separator: ".") == ip,
              numbers[0] == 10 || (numbers[0] == 172 && (16...31).contains(numbers[1])) ||
              (numbers[0] == 192 && numbers[1] == 168) else { return nil }
        return URL(string: "ws://\(ip):45789")
    }
}

struct PeerBeacon: Decodable {
    let type, deviceName, userId: String
    let wsPort: Int
    static func name(_ data: Data, ip: String, uid: String) -> String? {
        guard data.count <= 4096, PrivateAddress.socket(ip) != nil,
              let b = try? JSONDecoder().decode(Self.self, from: data),
              b.wsPort == 45789, b.userId == uid, b.type == "liner-connect-beacon"
        else { return nil }
        return String(b.deviceName.prefix(80))
    }
}

struct PlaybackClaim {
    private(set) var phone = false
    private var until = Date.distantPast
    mutating func set(_ local: Bool, now: Date = Date()) {
        phone = local
        until = local ? now.addingTimeInterval(2.5) : .distantPast
    }
    mutating func receive(playing: Bool, busy: Bool, now: Date = Date()) {
        if playing && !busy && now > until { phone = false }
    }
    func remote(playing: Bool, slave: Bool, busy: Bool) -> Bool {
        !phone && !busy && (playing || slave)
    }
}
