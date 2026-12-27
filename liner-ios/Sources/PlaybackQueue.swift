import Foundation

enum RepeatMode: Int, Codable { case off, all, one }

struct PlaybackQueue: Codable {
    var tracks: [Track] = []
    var index = 0
    var repeatMode = RepeatMode.off
    var shuffled = false
    private var original: [Track] = []
    var current: Track? { tracks.indices.contains(index) ? tracks[index] : nil }

    // Keep the selected occurrence even when the queue contains duplicate IDs.
    func handoff() -> (songs: [Track], index: Int)? {
        guard let current, !current.id.hasPrefix("file:") else { return nil }
        let remote = tracks.filter { !$0.id.hasPrefix("file:") }
        let before = tracks.prefix(index).filter { !$0.id.hasPrefix("file:") }.count
        let offset = min(before, max(0, remote.count - 500))
        return (Array(remote.dropFirst(offset).prefix(500)), before - offset)
    }
    var next: Int? {
        if index + 1 < tracks.count { return index + 1 }
        return repeatMode == .all && !tracks.isEmpty ? 0 : nil
    }
    var secondUpcoming: Track? {
        guard repeatMode != .one, let first = next, let current, tracks.count > 2 else { return nil }
        let second = first + 1
        guard second < tracks.count || repeatMode == .all else { return nil }
        let song = tracks[second % tracks.count]
        return song.id == current.id || song.id == tracks[first].id ? nil : song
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
    // Keep requests small, prioritizing the current song, recent plays and queued tracks.
    var waveExclusions: [String] {
        var seen = Set<String>(), ids = [String]()
        func include(_ song: Track) {
            if !song.id.hasPrefix("file:"), seen.insert(song.id).inserted { ids.append(song.id) }
        }
        for song in tracks.prefix(index + 1).reversed() {
            include(song)
            if ids.count == 150 { return ids }
        }
        for song in tracks.dropFirst(index + 1) {
            include(song)
            if ids.count == 150 { break }
        }
        return ids
    }

    mutating func appendUnique(_ songs: [Track]) -> Bool {
        var seen = Set(tracks.map(\.id))
        let fresh = songs.filter { !$0.id.isEmpty && seen.insert($0.id).inserted }
        tracks.append(contentsOf: fresh)
        if shuffled { original.append(contentsOf: fresh) }
        return !fresh.isEmpty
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

struct DesktopPeer: Codable, Equatable {
    let ip, name, id: String
    static func accept(ip: String, name: String?, id: String?, expected: String?,
                       platform: String?, user: String?, account: String) -> Self? {
        guard let host = PrivateAddress.socket(ip)?.host, !account.isEmpty, user == account, platform == "desktop",
              let id, !id.isEmpty, id.utf8.count <= 128, expected == nil || expected == id else { return nil }
        let title = String((name ?? "").trimmingCharacters(in: .whitespacesAndNewlines).prefix(80))
        return Self(ip: host, name: title.isEmpty ? "Компьютер" : title, id: id)
    }
}

struct PeerBeacon: Decodable {
    static let probes = ["VASYAN_DISCOVER", "LINER_DISCOVER"]
    // The Rust receiver uses serde_json::Value.as_u64, which rejects fractional numbers.
    static func milliseconds(_ seconds: Double) -> Double {
        guard seconds.isFinite, seconds >= 0, seconds < 9e12 else { return 0 }
        return (seconds * 1000).rounded()
    }
    let type, deviceName, deviceId, userId: String
    let wsPort: Int
    static func parse(_ data: Data, ip: String, uid: String) -> DesktopPeer? {
        guard data.count <= 4096, let b = try? JSONDecoder().decode(Self.self, from: data),
              b.wsPort == 45789, ["vasyan-connect-beacon", "liner-connect-beacon"].contains(b.type) else { return nil }
        return DesktopPeer.accept(ip: ip, name: b.deviceName, id: b.deviceId, expected: nil,
                                  platform: "desktop", user: b.userId, account: uid)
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
