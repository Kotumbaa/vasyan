import AVFoundation
import CryptoKit

extension Track {
    var shareText: String {
        let label = artist + " — " + title
        if let key = AudioSource.video(id) { return label + "\nhttps://music.youtube.com/watch?v=" + key }
        if id.range(of: "^sp:[A-Za-z0-9]{22}$", options: .regularExpression) != nil {
            return label + "\nhttps://open.spotify.com/track/" + String(id.dropFirst(3))
        }
        return label
    }
}

enum AudioSource: String, CaseIterable {
    case worker = "Vasyan", youtube = "YouTube", automatic = "Автоматически"
    static var preference: Self {
        Self(rawValue: UserDefaults.standard.string(forKey: "source") ?? "") ?? .automatic
    }
    // Existing 0.5.1 installations may still have the former default's offline mix.
    var cacheSources: [Self] { self == .automatic ? [.automatic, .worker] : [self] }
    static func video(_ id: String) -> String? {
        let key = id.hasPrefix("yt:") ? String(id.dropFirst(3)) : id
        return key.utf8.count == 11 && key.range(of: "^[A-Za-z0-9_-]+$", options: .regularExpression) != nil ? key : nil
    }
    static func direct(_ data: Data) throws -> Worker.Stream {
        struct Reply: Decodable {
            struct Status: Decodable { let status: String }
            struct Streams: Decodable {
                struct Format: Decodable { let url: String?; let mimeType: String; let bitrate: Int? }
                let adaptiveFormats: [Format]
            }
            struct Config: Decodable {
                struct Audio: Decodable { let loudnessDb: Double? }
                let audioConfig: Audio?
            }
            let playabilityStatus: Status
            let streamingData: Streams?
            let playerConfig: Config?
        }
        let reply = try JSONDecoder().decode(Reply.self, from: data)
        guard reply.playabilityStatus.status == "OK" else { throw URLError(.resourceUnavailable) }
        for f in (reply.streamingData?.adaptiveFormats ?? []).sorted(by: { ($0.bitrate ?? 0) > ($1.bitrate ?? 0) }) {
            guard f.mimeType.hasPrefix("audio/mp4"), let raw = f.url, let url = URL(string: raw),
                  url.scheme == "https", url.host?.hasSuffix(".googlevideo.com") == true,
                  url.user == nil, url.password == nil, url.port == nil, url.path == "/videoplayback" else { continue }
            return .init(url: url, loudnessDb: reply.playerConfig?.audioConfig?.loudnessDb)
        }
        throw URLError(.resourceUnavailable)
    }

    // Match imported tracks by recording, not just by the nearest duration.
    static func match(_ song: Track, among candidates: [Track]) -> String? {
        func words(_ value: String) -> [String] {
            value.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init)
        }
        let title = words(song.title)
        let artist = words(song.artists.first?.name ?? "").joined()
        guard !title.isEmpty, !artist.isEmpty else { return nil }
        let variants = ["remix", "cover", "slowed", "reverb", "sped up", "nightcore", "8d",
                        "live", "instrumental", "karaoke", "acoustic", "кавер", "ремикс"]
        func versions(_ parts: [String]) -> [String] {
            let padded = " " + parts.joined(separator: " ") + " "
            return variants.filter { padded.contains(" " + $0 + " ") }
        }
        let recording = versions(title)
        var best: (id: String, cost: Double)?
        for candidate in candidates {
            guard let id = video(candidate.id), candidate.artists.contains(where: {
                words($0.name).joined() == artist
            }) else { continue }
            let name = words(candidate.title)
            guard !name.isEmpty, versions(name) == recording else { continue }
            let shorter = min(title.count, name.count)
            guard title.prefix(shorter) == name.prefix(shorter) else { continue }
            let extras = (title.count > name.count ? title : name).dropFirst(shorter)
            guard extras.isEmpty || ["feat", "ft", "official", "audio", "video", "lyrics", "remastered"].contains(extras.first ?? "")
            else { continue }
            var delta = 15_000.0
            if let a = song.durationMs, let b = candidate.durationMs, a > 0, b > 0 {
                delta = abs(a - b)
                guard delta <= 12_000 else { continue }
            }
            let cost = delta + (name == title ? 0 : 4_000)
            if cost < (best?.cost ?? .infinity) { best = (id, cost) }
        }
        return best?.id
    }

    static func resolve(_ song: Track, source: Self, worker: Worker = .live,
                        preferRelay: Bool = false) async throws -> Worker.Stream {
        guard !song.id.hasPrefix("file:") else { throw URLError(.unsupportedURL) }
        guard source != .worker else { return try await worker.resolve(song) }
        let spotify = song.id.hasPrefix("sp:")
        let soundCloud = song.id.hasPrefix("sc:")
        let direct: @Sendable () async throws -> Worker.Stream = {
            if let id = video(song.id) { return try await youtubeStream(id, worker) }
            guard spotify || soundCloud, !song.artist.isEmpty, !song.title.isEmpty else {
                throw URLError(.resourceUnavailable)
            }
            let candidates = try await worker.search(song.artist + " " + song.title, timeout: 4)
            try Task.checkCancellation()
            guard let id = match(song, among: candidates) else { throw URLError(.resourceUnavailable) }
            return try await youtubeStream(id, worker)
        }
        if soundCloud || (source == .automatic && preferRelay && !spotify) {
            do { return try await worker.resolve(song) }
            catch { try Task.checkCancellation(); return try await direct() }
        }
        if source == .automatic {
            return try await firstStream(delay: spotify ? .seconds(4) : .milliseconds(600),
                                         direct: direct, relay: { try await worker.resolve(song) })
        }
        do { return try await direct() }
        catch { try Task.checkCancellation(); return try await worker.resolve(song) }
    }

    // Start the relay immediately on a direct failure, or after the head start expires.
    static func firstStream(delay: Duration = .milliseconds(600),
                            direct: @escaping @Sendable () async throws -> Worker.Stream,
                            relay: @escaping @Sendable () async throws -> Worker.Stream) async throws -> Worker.Stream {
        try await withThrowingTaskGroup(of: Worker.Stream?.self) { group in
            group.addTask { try await direct() }
            group.addTask { try await Task.sleep(for: delay); return nil }
            defer { group.cancelAll() }
            var relayStarted = false
            var last: Error = URLError(.resourceUnavailable)
            while !group.isEmpty {
                do {
                    if let result = try await group.next(), let stream = result {
                        try Task.checkCancellation()
                        return stream
                    }
                } catch {
                    try Task.checkCancellation()
                    last = error
                    if relayStarted { continue }
                    // Direct failed before the timer. Do not wait on it if the relay also fails.
                    group.cancelAll()
                    return try await relay()
                }
                relayStarted = true
                group.addTask { try await relay() }
            }
            throw last
        }
    }

    private static func youtubeStream(_ id: String, _ worker: Worker) async throws -> Worker.Stream {
        var req = URLRequest(url: URL(string: "https://www.youtube.com/youtubei/v1/player")!, timeoutInterval: 6)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try JSONSerialization.data(withJSONObject: [
            "videoId": id, "context": ["client": ["clientName":"IOS", "clientVersion":"20.10.4"]]
        ])
        let (data, response) = try await worker.http.data(for: req)
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw URLError(.badServerResponse) }
        return try direct(data)
    }
}

// Short-lived URLs never leave memory. The player clears them on account and network changes.
struct StreamCache {
    private struct Entry {
        let id: String
        let stream: Worker.Stream
        let expires: Date
    }
    private var entries = [Entry]()
    private(set) var preferRelayUntil = Date.distantPast
    mutating func remove(_ id: String) { entries.removeAll { $0.id == id } }
    mutating func lookup(_ id: String, now: Date = Date()) -> Worker.Stream? {
        guard let i = entries.firstIndex(where: { $0.id == id }) else { return nil }
        let entry = entries.remove(at: i)
        guard entry.expires.timeIntervalSince(now) > 60 else { return nil }
        entries.append(entry)
        return entry.stream
    }
    mutating func store(_ stream: Worker.Stream, for id: String, now: Date = Date()) {
        remove(id)
        guard !stream.url.isFileURL else { return }
        let relay = stream.url.host == Worker.host
        let ttl = relay ? 12 * 60 : 5 * 3600
        var expires = now.addingTimeInterval(Double(ttl))
        if !relay, let fields = URLComponents(url: stream.url, resolvingAgainstBaseURL: false)?.queryItems,
           let raw = fields.first(where: { $0.name == "expire" })?.value,
           let time = Double(raw), time.isFinite {
            expires = min(expires, Date(timeIntervalSince1970: time))
        }
        guard expires.timeIntervalSince(now) > 60 else { return }
        if entries.count >= 50 { entries.removeFirst() }
        entries.append(Entry(id: id, stream: stream, expires: expires))
    }
    mutating func directFailed(now: Date = Date()) {
        preferRelayUntil = now.addingTimeInterval(300)
    }
}

// Only assemble complete unencrypted Worker playlists. Other HLS stays in AVPlayer.
enum MediaFile {
    static let maxSize = 64 * 1024 * 1024
    static func segments(_ text: String) throws -> [URL] {
        let lines = text.components(separatedBy: .newlines).map { $0.trimmingCharacters(in: .whitespaces) }
        guard lines.first == "#EXTM3U", lines.contains("#EXT-X-ENDLIST"),
              !lines.contains(where: { l in ["#EXT-X-KEY", "#EXT-X-BYTERANGE",
                                             "#EXT-X-STREAM-INF", "#EXT-X-DISCONTINUITY"].contains(where: l.hasPrefix) })
        else { throw URLError(.unsupportedURL) }
        var paths = lines.filter { !$0.isEmpty && !$0.hasPrefix("#") }
        guard (1...250).contains(paths.count), paths.count == lines.filter({ $0.hasPrefix("#EXTINF:") }).count
        else { throw URLError(.badServerResponse) }
        let maps = lines.filter { $0.hasPrefix("#EXT-X-MAP") }
        if let first = maps.first {
            let prefix = "#EXT-X-MAP:URI=\""
            guard maps.count == 1, first.hasPrefix(prefix), first.hasSuffix("\""),
                  !first.contains("BYTERANGE"), lines.firstIndex(of: first)! < lines.firstIndex(of: paths[0])!
            else { throw URLError(.unsupportedURL) }
            paths.insert(String(first.dropFirst(prefix.count).dropLast()), at: 0)
        }
        return try paths.map {
            guard let u = URL(string: $0), u.scheme == "https", u.host == Worker.host,
                  u.port == nil, u.user == nil, u.password == nil, u.path == "/v1/stream/seg"
            else { throw URLError(.unsupportedURL) }
            return u
        }
    }

    static func fetch(_ url: URL, http: URLSession = Worker.live.http) async throws -> URL {
        let fm = FileManager.default
        func part(_ u: URL, limit: Int) async throws -> (URL, String) {
            let (file, response) = try await http.download(from: u)
            let size = (try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
            guard (response as? HTTPURLResponse)?.statusCode == 200, size > 0, size <= limit else {
                try? fm.removeItem(at: file)
                throw URLError(.badServerResponse)
            }
            return (file, response.mimeType ?? "")
        }
        let hls = url.pathExtension == "m3u8"
        let (file,mime) = try await part(url, limit: hls ? 1_048_576 : maxSize)
        defer { try? fm.removeItem(at: file) }
        let manifest = hls ? try String(contentsOf: file, encoding: .utf8) : ""
        let fragmented = manifest.contains("#EXT-X-MAP:")
        let ext = fragmented ? "m4a" : ["audio/mp4":"m4a", "audio/x-m4a":"m4a", "audio/aac":"aac"][mime] ?? "mp3"
        let out = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString).appendingPathExtension(ext)
        do {
            if hls {
                let urls = try segments(manifest)
                try Data().write(to: out)
                let handle = try FileHandle(forWritingTo: out)
                defer { try? handle.close() }
                var remaining = maxSize
                for u in urls {
                    try Task.checkCancellation()
                    let (piece, _) = try await part(u, limit: min(remaining, 8_388_608))
                    defer { try? fm.removeItem(at: piece) }
                    let data = try Data(contentsOf: piece)
                    if fragmented {
                        guard data.count > 8, ["ftyp","styp","sidx","moof","emsg"].contains(
                            String(decoding: data[4..<8], as: UTF8.self)) else { throw URLError(.unsupportedURL) }
                    } else {
                        guard data.starts(with: [0x49,0x44,0x33]) ||
                            (data.count > 1 && data[0] == 255 && data[1] & 0xe0 == 0xe0)
                        else { throw URLError(.unsupportedURL) }
                    }
                    remaining -= data.count
                    try handle.write(contentsOf: data)
                }
            } else { try fm.moveItem(at: file, to: out) }
            let audio = try AVAudioFile(forReading: out)
            if hls {
                let expected = manifest.components(separatedBy: .newlines)
                    .filter { $0.hasPrefix("#EXTINF:") }
                    .compactMap { Double($0.dropFirst(8).prefix(while: { $0 != "," })) }.reduce(0, +)
                let duration = Double(audio.length) / audio.processingFormat.sampleRate
                guard expected.isFinite, expected > 0, abs(duration - expected) < max(2, expected * 0.03)
                else { throw URLError(.cannotDecodeContentData) }
            }
            guard audio.length > 0 else { throw URLError(.cannotDecodeContentData) }
            try Task.checkCancellation()
            return out
        } catch { try? fm.removeItem(at: out); throw error }
    }
}

struct AudioCache {
    struct Record: Codable {
        let song: Track
        let db: Double?
        let source: String
        let owner: String?
        let ext: String
    }
    static let shared = AudioCache(folder: URL.cachesDirectory.appendingPathComponent("AudioCache"))
    let folder: URL
    private let fm = FileManager.default
    static func key(_ id: String) -> String {
        SHA256.hash(data: Data(id.utf8)).map { String(format: "%02x", $0) }.joined()
    }
    private func directory(_ record: Record) -> URL {
        folder.appendingPathComponent(Self.key("\(record.owner ?? "")|\(record.source)|\(record.song.id)"))
    }
    private func media(_ dir: URL, _ record: Record) -> URL {
        dir.appendingPathComponent("audio").appendingPathExtension(record.ext)
    }
    private func read(_ dir: URL) -> Record? {
        guard let data = try? Data(contentsOf: dir.appendingPathComponent("track")),
              let record = try? JSONDecoder().decode(Record.self, from: data),
              ["mp3","aac","m4a"].contains(record.ext), fm.fileExists(atPath: media(dir,record).path) else { return nil }
        return record
    }
    private var directories: [URL] {
        ((try? fm.contentsOfDirectory(at: folder, includingPropertiesForKeys: [.contentModificationDateKey])) ?? [])
            .sorted { date($0) > date($1) }
    }
    private func date(_ url: URL) -> Date {
        (try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
    }
    func tracks(owner: String?, source: AudioSource) -> [Track] {
        let saved = directories.compactMap(read).filter { $0.owner == owner }
        var seen = Set<String>()
        return source.cacheSources.flatMap { choice in
            saved.filter { $0.source == choice.rawValue && seen.insert($0.song.id).inserted }.map(\.song)
        }
    }
    func lookup(_ song: Track, owner: String?, source: AudioSource) -> Worker.Stream? {
        for choice in source.cacheSources {
            let dir = directory(.init(song: song, db: nil, source: choice.rawValue, owner: owner, ext: ""))
            guard let r = read(dir), r.song.id == song.id, r.owner == owner, r.source == choice.rawValue else { continue }
            try? fm.setAttributes([.modificationDate: Date()], ofItemAtPath: dir.path)
            return .init(url: media(dir,r), loudnessDb: r.db)
        }
        return nil
    }
    func save(_ file: URL, record: Record, limit: Int) throws {
        let dir = directory(record)
        if fm.fileExists(atPath: dir.path) { try fm.removeItem(at: dir) }
        try fm.createDirectory(at: dir, withIntermediateDirectories: true)
        do {
            try fm.copyItem(at: file, to: media(dir,record))
            try JSONEncoder().encode(record).write(to: dir.appendingPathComponent("track"), options: .atomic)
        } catch { try? fm.removeItem(at: dir); throw error }
        try trim(limit)
    }
    func trim(_ limit: Int) throws {
        var available = limit
        for dir in directories {
            if let r = read(dir), let bytes = try? media(dir,r).resourceValues(forKeys: [.fileSizeKey]).fileSize,
               bytes > 0 && bytes <= available { available -= bytes }
            else { try fm.removeItem(at: dir) }
        }
    }
}
