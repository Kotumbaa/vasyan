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
    static var preference: Self { Self(rawValue: UserDefaults.standard.string(forKey: "source") ?? "") ?? .worker }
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

    static func resolve(_ song: Track, source: Self, worker: Worker = .live) async throws -> Worker.Stream {
        guard source != .worker, let id = video(song.id) else { return try await worker.resolve(song) }
        if source == .automatic {
            return try await firstStream(direct: { try await youtubeStream(id, worker) },
                                         relay: { try await worker.resolve(song) })
        }
        do { return try await youtubeStream(id, worker) }
        catch { try Task.checkCancellation(); return try await worker.resolve(song) }
    }

    // Give direct audio a short head start. An error from one source cannot cancel the other.
    static func firstStream(delay: Duration = .milliseconds(600),
                            direct: @escaping @Sendable () async throws -> Worker.Stream,
                            relay: @escaping @Sendable () async throws -> Worker.Stream) async throws -> Worker.Stream {
        try await withThrowingTaskGroup(of: Worker.Stream.self) { group in
            group.addTask { try await direct() }
            group.addTask { try await Task.sleep(for: delay); return try await relay() }
            defer { group.cancelAll() }
            var last: Error = URLError(.resourceUnavailable)
            while !group.isEmpty {
                do {
                    if let value = try await group.next() {
                        try Task.checkCancellation()
                        return value
                    }
                } catch { try Task.checkCancellation(); last = error }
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
        directories.compactMap(read).filter { $0.owner == owner && $0.source == source.rawValue }.map(\.song)
    }
    func lookup(_ song: Track, owner: String?, source: AudioSource) -> Worker.Stream? {
        let dir = directory(.init(song: song, db: nil, source: source.rawValue, owner: owner, ext: ""))
        guard let r = read(dir), r.song.id == song.id, r.owner == owner, r.source == source.rawValue else { return nil }
        try? fm.setAttributes([.modificationDate: Date()], ofItemAtPath: dir.path)
        return .init(url: media(dir,r), loudnessDb: r.db)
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
