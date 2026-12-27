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

    // Queue identity and file ownership stay separate, even for the same recording.
    static func canUseSavedCopy(_ saved: Track, for song: Track) -> Bool {
        guard !song.id.hasPrefix("file:"), saved.id != song.id,
              song.durationDifference(saved) <= 2000, song.sameRecording(as: saved) else { return false }
        if saved.id.hasPrefix("file:") || saved.publicBandcamp || saved.id.hasPrefix("bc:") { return true }
        if let a = song.audioVariant, let b = saved.audioVariant, a != b { return false }
        func catalogue(_ id: String) -> String? {
            if video(id) != nil { return "yt" }
            if id.hasPrefix("sc:") { return "sc" }
            if id.hasPrefix("sp:") { return "sp" }
            return nil
        }
        guard let a = catalogue(song.id), let b = catalogue(saved.id) else { return false }
        if a != b { return true }
        // Search and an album can identify the same recording with two video IDs.
        // Don't match different releases by a similar running time alone.
        guard a == "yt", let album = song.album?.id, !album.isEmpty,
              album == saved.album?.id, song.durationDifference(saved) <= 1000 else { return false }
        return true
    }

    enum DirectFailure: String, LocalizedError {
        case region, rights, login, age, unavailable, request, noAudio
        var errorDescription: String? {
            switch self {
            case .region: return "Запись недоступна в текущем регионе."
            case .rights: return "Воспроизведение ограничено правообладателем."
            case .login: return "Для этой записи источник требует входа."
            case .age: return "Для этой записи действует возрастное ограничение."
            case .unavailable: return "Запись недоступна. Источник не уточнил причину."
            case .request: return "Источник вернул ошибку запроса."
            case .noAudio: return "Нет совместимого аудиопотока для iPhone."
            }
        }
    }

    struct Playability: Decodable {
        let status: String
        let reason: String?

        // Only surface known categories. Raw provider messages can include URLs or identifiers.
        var failure: DirectFailure? {
            guard status != "OK" else { return nil }
            let text = reason?.lowercased() ?? ""
            if status == "AGE_CHECK_REQUIRED" || text.contains("confirm your age") ||
                text.contains("age-restricted") || text.contains("подтвердите свой возраст") { return .age }
            if text.contains("in your country") || text.contains("in your region") ||
                text.contains("в вашей стране") || text.contains("в вашем регионе") { return .region }
            if text.contains("claimed content") || text.contains("copyright") ||
                text.contains("правообладател") || text.contains("авторских прав") { return .rights }
            switch status {
            case "LOGIN_REQUIRED": return .login
            case "ERROR": return .request
            default: return .unavailable
            }
        }
    }

    static func direct(_ data: Data) throws -> Worker.Stream {
        struct Reply: Decodable {
            struct Streams: Decodable {
                struct Format: Decodable { let url: String?; let mimeType: String; let bitrate: Int? }
                let adaptiveFormats: [Format]
            }
            struct Config: Decodable {
                struct Audio: Decodable { let loudnessDb: Double? }
                let audioConfig: Audio?
            }
            let playabilityStatus: Playability
            let streamingData: Streams?
            let playerConfig: Config?
        }
        let reply = try JSONDecoder().decode(Reply.self, from: data)
        if let failure = reply.playabilityStatus.failure { throw failure }
        for f in (reply.streamingData?.adaptiveFormats ?? []).sorted(by: { ($0.bitrate ?? 0) > ($1.bitrate ?? 0) }) {
            guard f.mimeType.hasPrefix("audio/mp4"), let raw = f.url, let url = URL(string: raw),
                  url.scheme == "https", url.host?.hasSuffix(".googlevideo.com") == true,
                  url.user == nil, url.password == nil, url.port == nil, url.path == "/videoplayback" else { continue }
            return .init(url: url, loudnessDb: reply.playerConfig?.audioConfig?.loudnessDb)
        }
        throw DirectFailure.noAudio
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
            if song.publicBandcamp && !song.sameRecording(as: candidate) { continue }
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
                guard delta <= 5_000 else { continue }
            }
            let cost = delta + (name == title ? 0 : 4_000)
            if cost < (best?.cost ?? .infinity) { best = (id, cost) }
        }
        return best?.id
    }

    // Video credits often name the uploader. Require both credits in the
    // title and a measured duration before accepting a lyrics video.
    static func matchLyricVideo(_ song: Track, among candidates: [Track]) -> String? {
        func tokens(_ text: String) -> [String] {
            text.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init)
        }
        let title = tokens(song.title)
        let credits = tokens(song.artist)
        guard !title.isEmpty, !credits.isEmpty, !song.publicBandcamp else { return nil }
        let suffixes = [["lyrics"], ["lyric", "video"], ["official", "lyric", "video"]]
        var best: (id: String, difference: Double)?
        for candidate in candidates {
            let difference = song.durationDifference(candidate)
            guard difference <= 8000, let id = video(candidate.id),
                  difference < (best?.difference ?? .infinity) else { continue }
            if let explicit = song.explicit, let other = candidate.explicit, explicit != other { continue }
            let name = tokens(candidate.title)
            guard suffixes.contains(where: { suffix in
                name == title + credits + suffix || name == credits + title + suffix
            }) else { continue }
            best = (id, difference)
        }
        return best?.id
    }

    private static func findRecording(_ song: Track, worker: Worker) async throws -> String {
        let query = song.artist + " " + song.title
        // Race catalogue metadata. A lyrics video is only a last resort.
        let recording: String? = try await withThrowingTaskGroup(of: String?.self) { group in
            group.addTask {
                let hits = (try? await worker.deviceSearch(query)) ?? []
                return match(song, among: hits)
            }
            group.addTask {
                let tracks = (try? await worker.search(query, timeout: 5)) ?? []
                return match(song, among: tracks)
            }
            defer { group.cancelAll() }
            for try await id in group {
                try Task.checkCancellation()
                if let id { return id }
            }
            return nil
        }
        try Task.checkCancellation()
        if let recording { return recording }
        if !song.publicBandcamp, (song.durationMs ?? 0) > 0 {
            let text = song.title + " " + song.artist + " lyrics"
            let videos = (try? await worker.deviceSearch(text, videos: true)) ?? []
            try Task.checkCancellation()
            if let id = matchLyricVideo(song, among: videos) { return id }
        }
        throw URLError(.resourceUnavailable)
    }

    enum Route {
        case local, direct, relay, bandcamp, collection
        init(_ url: URL) {
            if url.host == Bandcamp.host { self = .collection; return }
            if url.host == Worker.host,
               let fields = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems,
               fields.contains(where: { $0.name == "videoId" && $0.value?.hasPrefix("bc0:") == true }) {
                self = .bandcamp
                return
            }
            self = url.isFileURL ? .local : url.host == Worker.host ? .relay : .direct
        }
    }

    typealias Diagnostic = @MainActor @Sendable (String) -> Void

    static func resolve(_ song: Track, source: Self, worker: Worker = .live,
                        preferRelay: Bool = false, excluding failed: Route? = nil,
                        collection: Bandcamp? = nil, diagnostic: Diagnostic? = nil) async throws -> Worker.Stream {
        try Task.checkCancellation()
        guard !song.id.hasPrefix("file:") else { throw URLError(.unsupportedURL) }
        if failed == nil || failed == .local {
            if song.id.hasPrefix("bc:"), let collection {
                return try await collection.stream(song, http: worker.http)
            }
            if song.publicBandcamp {
                do { return try await worker.resolve(song, bandcamp: true) }
                catch { try Task.checkCancellation() }
            }
        }
        do {
            return try await resolveOnline(song, source: source, worker: worker, preferRelay: preferRelay, excluding: failed, diagnostic: diagnostic)
        } catch let primary {
            try Task.checkCancellation()
            guard source == .automatic else { throw primary }
            do { return try await bandcampFallback(song, worker: worker, collection: collection,
                                                   publicFailed: song.publicBandcamp || failed == .bandcamp) }
            catch {
                try Task.checkCancellation()
                let status = (error as? ServiceError)?.status.map { " · HTTP \($0)" } ?? ""
                await diagnostic?("Резервная запись недоступна" + status)
                throw primary
            }
        }
    }

    // Both ordinary routes failed. Never retry a track's original Bandcamp source.
    static func bandcampFallback(_ song: Track, worker: Worker = .live, collection: Bandcamp?,
                                 publicFailed: Bool = false) async throws -> Worker.Stream {
        try Task.checkCancellation()
        if !song.publicBandcamp && !publicFailed {
            do { return try await worker.resolve(song, bandcamp: true) }
            catch {
                try Task.checkCancellation()
                guard collection != nil, !song.id.hasPrefix("bc:") else { throw error }
            }
        }
        guard let collection, !song.id.hasPrefix("bc:") else { throw URLError(.resourceUnavailable) }
        return try await collection.stream(song, http: worker.http)
    }

    private static func resolveOnline(_ song: Track, source: Self, worker: Worker,
                                      preferRelay: Bool, excluding failed: Route?,
                                      diagnostic: Diagnostic?) async throws -> Worker.Stream {
        let relay: @Sendable () async throws -> Worker.Stream = {
            do { return try await worker.resolve(song) }
            catch {
                try Task.checkCancellation()
                let service = error as? ServiceError
                let code = service?.status.map(String.init) ?? "нет ответа"
                if let issue = service?.streamIssue {
                    let reason = issue == .recording && song.encryptedOnlyOnSoundCloud
                        ? "В каталоге только защищённые потоки" : issue.rawValue
                    await diagnostic?("SoundCloud · \(code) · \(reason)")
                } else {
                    await diagnostic?("Сервер Vasyan · " + code)
                }
                throw error
            }
        }
        if source == .worker {
            guard failed != .relay else { throw URLError(.resourceUnavailable) }
            return try await relay()
        }
        if failed == .direct { return try await relay() }
        let spotify = song.id.hasPrefix("sp:")
        let soundCloud = song.id.hasPrefix("sc:")
        let direct: @Sendable () async throws -> Worker.Stream = {
            let id: String
            if let original = video(song.id) {
                id = original
            } else {
                guard spotify || soundCloud || song.id.hasPrefix("bc:") || song.publicBandcamp,
                      !song.artist.isEmpty, !song.title.isEmpty else {
                    throw URLError(.resourceUnavailable)
                }
                do { id = try await findRecording(song, worker: worker) }
                catch {
                    try Task.checkCancellation()
                    await diagnostic?("YouTube · нет подтверждённого совпадения")
                    throw error
                }
            }
            await diagnostic?("YouTube · " + id)
            do { return try await youtubeStream(id, worker) }
            catch let failure as DirectFailure {
                try Task.checkCancellation()
                await diagnostic?("YouTube · " + failure.localizedDescription)
                throw failure
            }
            catch {
                try Task.checkCancellation()
                await diagnostic?("YouTube · ошибка запроса потока (" + String((error as NSError).code) + ")")
                throw error
            }
        }
        if failed == .relay { return try await direct() }
        if source == .automatic {
            let relayFirst = soundCloud || song.matchedSoundCloud != nil || preferRelay
            return try await firstStream(direct: relayFirst ? relay : direct,
                                         relay: relayFirst ? direct : relay)
        }
        do { return try await direct() }
        catch let primary {
            try Task.checkCancellation()
            return try await backupStream(relay, after: primary)
        }
    }

    // Keep an explicit provider diagnosis when another route only has a generic error.
    private static func preferred(_ first: Error, _ second: Error) -> Error {
        if first is DirectFailure || second is DirectFailure { return first is DirectFailure ? first : second }
        return (first as? ServiceError)?.streamIssue != nil ? first : second
    }

    private static func backupStream(_ relay: @Sendable () async throws -> Worker.Stream,
                                     after primary: Error) async throws -> Worker.Stream {
        do {
            var backup = try await relay()
            backup.alternateFailed = true
            return backup
        } catch {
            try Task.checkCancellation()
            throw preferred(primary, error)
        }
    }

    // Start the relay immediately on a direct failure, or after the head start expires.
    static func firstStream(delay: Duration = .milliseconds(160),
                            direct: @escaping @Sendable () async throws -> Worker.Stream,
                            relay: @escaping @Sendable () async throws -> Worker.Stream) async throws -> Worker.Stream {
        try await withThrowingTaskGroup(of: Worker.Stream?.self) { group in
            group.addTask { try await direct() }
            group.addTask { try await Task.sleep(for: delay); return nil }
            defer { group.cancelAll() }
            var relayStarted = false
            var last: Error?
            while !group.isEmpty {
                do {
                    if let result = try await group.next(), var stream = result {
                        try Task.checkCancellation()
                        stream.alternateFailed = last != nil
                        return stream
                    }
                } catch {
                    try Task.checkCancellation()
                    last = last.map { preferred($0, error) } ?? error
                    if relayStarted { continue }
                    // Direct failed before the timer. Do not wait on it if the relay also fails.
                    group.cancelAll()
                    return try await backupStream(relay, after: error)
                }
                relayStarted = true
                group.addTask { try await relay() }
            }
            throw last ?? URLError(.resourceUnavailable)
        }
    }

    private static func youtubeRequest(_ id: String, statusOnly: Bool = false) throws -> URLRequest {
        var target = URL(string: "https://www.youtube.com/youtubei/v1/player")!
        if statusOnly { target.append(queryItems: [.init(name: "fields", value: "playabilityStatus(status,reason)")]) }
        var req = URLRequest(url: target, timeoutInterval: 6)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try JSONSerialization.data(withJSONObject: [
            "videoId": id, "context": ["client": ["clientName":"IOS", "clientVersion":"20.10.4"]]
        ])
        return req
    }

    #if PLAYBACK_DIAGNOSTICS
    static func checkStatusesIfRequested() async {
        guard let ids = ProcessInfo.processInfo.environment["VASYAN_CHECK_VIDEO_STATUS"] else { return }
        struct Reply: Decodable { let playabilityStatus: Playability }
        let report = URL.cachesDirectory.appendingPathComponent("availability.txt")
        var lines = [Date().ISO8601Format()]
        for (i, raw) in ids.split(separator: ",").prefix(20).enumerated() {
            guard !Task.isCancelled, let id = video(String(raw)) else { return }
            do {
                var req = try youtubeRequest(id, statusOnly: true)
                req.httpShouldHandleCookies = false
                let (data, response) = try await Worker.live.http.data(for: req)
                guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw URLError(.badServerResponse) }
                let status = try JSONDecoder().decode(Reply.self, from: data).playabilityStatus
                lines.append("\(i+1) " + (status.failure?.rawValue ?? "OK"))
            } catch { lines.append("\(i+1) error \((error as NSError).code)") }
        }
        try? lines.joined(separator: "\n").write(to: report, atomically: true, encoding: .utf8)
    }
    #endif

    private static func youtubeStream(_ id: String, _ worker: Worker) async throws -> Worker.Stream {
        let req = try youtubeRequest(id)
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
        guard !stream.url.isFileURL, stream.url.host != Bandcamp.host else { return }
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

    static func fetch(_ url: URL, http: URLSession? = nil) async throws -> URL {
        let fm = FileManager.default
        func part(_ u: URL, limit: Int) async throws -> (URL, String) {
            let session = http ?? (u.host == Bandcamp.host ? Bandcamp.mediaSession : Worker.live.http)
            let (file, response) = try await session.download(from: u)
            let size = (try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
            guard (response as? HTTPURLResponse)?.statusCode == 200, size > 0, size <= limit,
                  u.host != Bandcamp.host || response.mimeType?.hasPrefix("audio/") == true else {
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
        let ext = fragmented ? "m4a" : ["audio/mp4":"m4a", "audio/x-m4a":"m4a", "audio/aac":"aac", "audio/wav":"wav"][mime] ?? "mp3"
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
    func usage() -> (count: Int, bytes: Int64) {
        var count = 0
        var bytes: Int64 = 0
        let paths = (try? fm.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        for dir in paths {
            guard let record = read(dir),
                  let size = try? media(dir, record).resourceValues(forKeys: [.fileSizeKey]).fileSize else { continue }
            count += 1
            bytes += Int64(size)
        }
        return (count, bytes)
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

// Monotonic, one measurement per selection, including any source retries.
struct StartupMeasurement {
    enum Status: String { case started, failed, cancelled }
    enum Path: String { case pending, local, preparedURL, network }
    let started: TimeInterval
    let next: Bool
    var path: Path = .pending
    var retries = 0
    var resolved: TimeInterval?

    mutating func retry() {
        retries += 1
        path = .pending
        resolved = nil
    }

    func report(_ status: Status, at end: TimeInterval) -> String {
        let total = Int(((end - started) * 1000).rounded())
        let ready = resolved.map { Int((($0 - started) * 1000).rounded()) } ?? -1
        return "status=\(status.rawValue) path=\(path.rawValue) next=\(next) retries=\(retries) resolve_ms=\(ready) total_ms=\(total)"
    }

    static func bufferSeconds(local: Bool, constrained: Bool, expensive: Bool, hls: Bool) -> Double {
        local || constrained || expensive || hls ? 0 : 2
    }

    private static let writer = DispatchQueue(label: "vasyan.startup", qos: .utility)
    static func save(_ line: String) {
        writer.async {
            let file = URL.cachesDirectory.appendingPathComponent("player-startup.log")
            let previous = (try? String(contentsOf: file, encoding: .utf8)) ?? ""
            let recent = previous.split(separator: "\n").suffix(199).map(String.init)
            let entry = Date().ISO8601Format() + " " + line
            try? ((recent + [entry]).joined(separator: "\n") + "\n")
                .write(to: file, atomically: true, encoding: .utf8)
        }
    }
}
