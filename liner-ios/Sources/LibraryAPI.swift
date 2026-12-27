import Foundation

struct CollectionItem: Decodable, Identifiable {
    let id: String
    let title: String?
    let name: String?
    let cover: Track.Cover?
    let coverUrls: [String]?
    let trackCount: Int?
    let description: String?
    let isPublic: Bool?
    let bio: String?
    let tracks: [Track]?
    let albums: [CollectionItem]?
    let singles: [CollectionItem]?
    var year: Int? = nil
    var monthlyListeners: String? = nil
    var artists: [Track.Artist]? = nil
    var label: String { name ?? title ?? "Подборка" }
    var image: URL? {
        guard let raw = cover?.url ?? coverUrls?.first, let url = URL(string: raw),
              url.scheme == "https" else { return tracks?.first?.artwork }
        return url
    }
}
struct Entry: Decodable, Identifiable {
    let id: String
    let track: Track
    let addedAt: String?
    var completed: Bool? = nil
    var skipped: Bool? = nil
    var completionRate: Double? = nil
    var loopCount: Int? = nil
}
enum Kind: String, CaseIterable {
    case all, track, artist, album, playlist
    var label: String {
        switch self {
        case .all: "Всё"
        case .track: "Треки"
        case .artist: "Исполнители"
        case .album: "Альбомы"
        case .playlist: "Плейлисты"
        }
    }
}
enum Mood: String, CaseIterable {
    case all, favorite, discover, energy, calm
    var label: String {
        switch self {
        case .all: "Для меня"
        case .favorite: "Любимое"
        case .discover: "Незнакомое"
        case .energy: "Бодрое"
        case .calm: "Спокойное"
        }
    }
}

struct Listen: Codable {
    struct Context: Codable { let type: String }
    // Must decode the original ID on retry. The Worker uses it to deduplicate.
    var playbackSessionId = UUID().uuidString
    let listeningSessionId: String
    let trackId: String
    let trackSnapshot: Track
    let playedDurationMs: Int
    let trackDurationMs: Int
    let completionRate: Double
    let completed: Bool
    let skipped: Bool
    let hasSeekBackward: Bool
    let loopCount: Int
    let context: Context
}

struct HistoryOutbox {
    let folder: URL

    func enqueue(_ event: Listen) throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let name = "\(Date().timeIntervalSince1970)-\(event.playbackSessionId).json"
        try JSONEncoder().encode(event).write(to: folder.appendingPathComponent(name), options: .atomic)
    }

    func files() throws -> [URL] {
        guard FileManager.default.fileExists(atPath: folder.path) else { return [] }
        return try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
            .filter { $0.pathExtension == "json" }.sorted { $0.lastPathComponent < $1.lastPathComponent }
    }

    func read(_ file: URL) throws -> Listen {
        try JSONDecoder().decode(Listen.self, from: Data(contentsOf: file))
    }
}

extension Worker {
    func segment(_ value: String) throws -> String {
        guard !value.isEmpty, value != ".", value != "..",
              let path = value.addingPercentEncoding(withAllowedCharacters: .alphanumerics)
        else { throw URLError(.badURL) }
        return path
    }

    func catalog<T: Decodable>(_ query: String, kind: Kind, spotify: Bool) async throws -> [T] {
        let data = try await call("catalog/search", query: [
            "q": query, "type": kind.rawValue, "source": spotify ? "spotify" : "youtube"
        ], timeout: 10)
        return try JSONDecoder().decode(Items<T>.self, from: data).items
    }

    func details(_ id: String, kind: Kind) async throws -> CollectionItem {
        if kind == .album && id.hasPrefix("sc:album:") { return try await SoundCloud.album(id, http: http) }
        let data = try await call("catalog/\(kind.rawValue)s/\(segment(id))")
        return try JSONDecoder().decode(CollectionItem.self, from: data)
    }

    func related(_ seed: Track, excluding ids: [String]) async throws -> [Track] {
        struct Reply: Decodable { let relatedTracks: [Track]? }
        let data = try await call("catalog/tracks/" + segment(seed.id))
        var seen = Set(ids.suffix(150))
        seen.insert(seed.id)
        return (try JSONDecoder().decode(Reply.self, from: data).relatedTracks ?? [])
            .filter { seen.insert($0.id).inserted }
    }

    func mixes(_ token: String, refresh: Bool = false) async throws -> [CollectionItem] {
        let data = try await call("me/recommendations/daily-mixes", query: refresh ? ["refresh": "1"] : [:], token: token)
        return try JSONDecoder().decode(Items<CollectionItem>.self, from: data).items
    }

    func batch(_ mood: Mood, excluding: [String], token: String) async throws -> [Track] {
        struct Request: Encodable { let vibe: String; let excludeIds: [String]; let limit = 20 }
        let ids = Array(excluding.suffix(150))
        let data = try await call("me/recommendations/wave", method: "POST",
            body: JSONEncoder().encode(Request(vibe: mood.rawValue, excludeIds: ids)), token: token)
        struct Origin: Decodable { let seedLabel: String? }
        if mood == .all, try JSONDecoder().decode(Origin.self, from: data).seedLabel == "Бесконечный поток под твоё настроение" {
            throw ServiceError(message: "Сервис пока не подобрал музыку по твоей истории. Попробуй миксы дня или избранное.")
        }
        var seen = Set(ids)
        return try JSONDecoder().decode(Items<Track>.self, from: data).items.filter { seen.insert($0.id).inserted }
    }

    static func newFavorites(_ songs: [Track], excluding existing: Set<String>) -> [Track] {
        var seen = existing
        return songs.filter {
            !$0.id.isEmpty && !$0.id.hasPrefix("file:") &&
            $0.id == $0.id.trimmingCharacters(in: .whitespacesAndNewlines) && seen.insert($0.id).inserted
        }
    }

    func addFavorites(_ songs: [Track], token: String) async throws {
        struct Request: Encodable { let tracks: [Track]; let preserveOrder = true }
        struct Result: Decodable { let added: Int; let rejected: Int }
        guard !songs.isEmpty else { return }
        let data = try await call("me/library/tracks", method: "POST",
                                  body: JSONEncoder().encode(Request(tracks: songs)), token: token)
        let result = try JSONDecoder().decode(Result.self, from: data)
        guard result.added == songs.count, result.rejected == 0 else {
            throw ServiceError(message: "Сервер принял только часть треков. Проверь избранное перед повтором.")
        }
    }

    func record(_ event: Listen, token: String) async throws {
        _ = try await call("me/playback/events", method: "POST", body: JSONEncoder().encode(event), token: token)
    }

    func history(_ token: String, cursor: String?) async throws -> Items<Entry> {
        var query = ["limit": "60"]; query["cursor"] = cursor
        let data = try await call("me/history", query: query, token: token)
        return try JSONDecoder().decode(Items<Entry>.self, from: data)
    }

    func playlists(_ token: String) async throws -> [CollectionItem] {
        let data = try await call("me/playlists", token: token)
        return try JSONDecoder().decode(Items<CollectionItem>.self, from: data).items
    }

    func playlistDetails(_ id: String, token: String) async throws -> (CollectionItem?, [Entry]) {
        struct Metadata: Decodable { let playlist: CollectionItem? }
        let data = try await call("me/playlists/\(segment(id))", token: token)
        let item = try JSONDecoder().decode(Metadata.self, from: data).playlist
        return (item, try JSONDecoder().decode(Items<Entry>.self, from: data).items)
    }

    func entries(_ id: String, token: String) async throws -> [Entry] {
        try await playlistDetails(id, token: token).1
    }

    func saveList(_ id: String?, name: String, token: String) async throws -> CollectionItem {
        let path = try id.map { try "me/playlists/\(segment($0))" } ?? "me/playlists"
        let data = try await call(path, method: id == nil ? "POST" : "PATCH",
                                  body: JSONEncoder().encode(["title": name]), token: token)
        return try JSONDecoder().decode(CollectionItem.self, from: data)
    }

    func add(_ tracks: [Track], to id: String, token: String) async throws {
        struct Result: Decodable { let added: Int }
        let data = try await call("me/playlists/\(segment(id))/tracks", method: "POST",
                                  body: JSONEncoder().encode(["tracks": tracks]), token: token)
        let count = try JSONDecoder().decode(Result.self, from: data).added
        if count != tracks.count { throw ServiceError(message: "Добавлено \(count) из \(tracks.count) треков.") }
    }

    func remove(_ list: String, item: String? = nil, token: String) async throws {
        var path = try "me/playlists/\(segment(list))"
        if let item { path += try "/items/\(segment(item))" }
        _ = try await call(path, method: "DELETE", token: token)
    }

    func register(email: String, name: String, password: String) async throws -> Session {
        let body = ["email": email, "username": name, "password": password]
        let data = try await call("auth/register", method: "POST", body: JSONEncoder().encode(body))
        return try JSONDecoder().decode(Session.self, from: data)
    }

    func lyrics(_ track: Track, duration: Double = 0) async throws -> [Lyric] {
        struct Reply: Decodable {
            struct Match: Decodable {
                struct Content: Decodable { let format: String; let content: String }
                struct Metadata: Decodable { let durationMs: Double? }
                let lyrics: Content
                let matchedTrack: Metadata?
            }
            let candidate: Match
        }
        let length = duration > 0 && duration.isFinite ? duration * 1000 : track.durationMs ?? 0
        let query = ["title": track.title, "artist": track.artists.first?.name ?? "",
                     "durationMs": String(format: "%.0f", length)]
        func parse(_ data: Data) -> [Lyric] {
            guard let reply = try? JSONDecoder().decode(Reply.self, from: data) else { return [] }
            let match = reply.candidate
            let content = match.lyrics.content
            let lines = Lyric.parse(content, synced: match.lyrics.format.lowercased() == "lrc")
            if let actual = match.matchedTrack?.durationMs, actual > 0, length > 0,
               abs(actual - length) > 5000 {
                // Keep the words if this is another edit of the song, but never borrow its timing.
                return lines.filter { $0.text != "♪" }.map { Lyric(time: nil, text: $0.text) }
            }
            return lines
        }
        if !track.id.hasPrefix("file:") {
            do {
                let stream = try await call("tracks/" + segment(track.id) + "/lyrics", query: query, timeout: 10)
                let events = String(decoding: stream, as: UTF8.self).components(separatedBy: .newlines)
                var fallback: [Lyric] = []
                for event in events where event.hasPrefix("data:") {
                    let parsed = parse(Data(event.dropFirst(5).utf8))
                    if Lyric.timed(parsed) { return parsed }
                    if fallback.isEmpty { fallback = parsed }
                }
                if !fallback.isEmpty { return fallback }
            } catch { try Task.checkCancellation() }
        }
        do {
            return parse(try await call("me/lyrics/search", query: query, timeout: 10))
        } catch let error as ServiceError where error.status == 404 { return [] }
    }
}

struct Lyric: Codable {
    static let displayLead = 0.20
    let time: Double?
    let text: String

    static func parse(_ raw: String, synced: Bool) -> [Lyric] {
        let lines = raw.components(separatedBy: .newlines).filter { !$0.isEmpty }
        if !synced {
            let parsed = parse(raw, synced: true)
            if timed(parsed) { return parsed }
            return lines.map { Lyric(time: nil, text: $0) }
        }
        var result: [Lyric] = []
        let offset = lines.compactMap { line -> Double? in
            guard line.lowercased().hasPrefix("[offset:"), line.hasSuffix("]"),
                  let ms = Double(line.dropFirst(8).dropLast()), ms.isFinite else { return nil }
            return ms / 1000
        }.last ?? 0
        for line in lines {
            var tail = line.trimmingCharacters(in: .whitespaces.union(CharacterSet(charactersIn: "\u{FEFF}")))[...]
            var times: [Double] = []
            while tail.first == "[", let end = tail.firstIndex(of: "]") {
                let parts = tail.dropFirst().prefix(upTo: end).split(separator: ":")
                guard parts.count == 2, let min = Int(parts[0]), min >= 0,
                      let sec = Double(parts[1].replacingOccurrences(of: ",", with: ".")), (0..<60).contains(sec) else { break }
                times.append(max(0, Double(min) * 60 + sec - offset))
                tail = tail.suffix(from: tail.index(after: end))
            }
            let words = tail.replacingOccurrences(of: #"<\d+:\d+(\.\d+)?>"#, with: "", options: .regularExpression)
                .trimmingCharacters(in: .whitespaces)
            for time in times { result.append(Lyric(time: time, text: words.isEmpty ? "♪" : words)) }
        }
        if result.isEmpty { return lines.map { Lyric(time: nil, text: $0) } }
        return result.sorted { ($0.time ?? 0) < ($1.time ?? 0) }
    }
}

enum SpotifyList {
    static func id(_ text: String) -> String? {
        guard let url = URL(string: text.trimmingCharacters(in: .whitespacesAndNewlines)),
              url.scheme == "https", url.host == "open.spotify.com",
              url.pathComponents.dropLast().last == "playlist",
              url.lastPathComponent.range(of: "^[A-Za-z0-9]{22}$", options: .regularExpression) != nil
        else { return nil }
        return "sp:playlist:" + url.lastPathComponent
    }
}

enum PlaylistLink {
    static func id(_ text: String) -> String? {
        if let id = SpotifyList.id(text) { return id }
        guard let url = URLComponents(string: text.trimmingCharacters(in: .whitespacesAndNewlines)),
              url.scheme == "https", ["music.youtube.com", "www.youtube.com", "youtube.com"].contains(url.host ?? ""),
              url.path == "/playlist",
              let id = url.queryItems?.first(where: { $0.name == "list" })?.value,
              id.range(of: "^[A-Za-z0-9_-]{10,128}$", options: .regularExpression) != nil
        else { return nil }
        return id
    }
}

enum TrackOrder: String, CaseIterable {
    case original = "Как в подборке", title = "Название", artist = "Артист"
    case duration = "Длительность", popular = "Популярность", added = "Сначала новые"
    func before(_ a: Track, _ b: Track) -> Bool {
        switch self {
        case .title: return a.title.localizedStandardCompare(b.title) == .orderedAscending
        case .artist: return a.artist.localizedStandardCompare(b.artist) == .orderedAscending
        case .duration: return (a.durationMs ?? 0) < (b.durationMs ?? 0)
        case .popular: return (a.playCount ?? 0) > (b.playCount ?? 0)
        default: return false
        }
    }
}

struct PlaylistEdit: Encodable {
    let title, description: String
    let isPublic: Bool
}

struct SearchHit: Decodable {
    let kind: Kind?
    let song: Track?
    let item: CollectionItem?
    init(album: CollectionItem) {
        kind = .album
        item = album
        song = nil
    }
    init(profile: CollectionItem) {
        kind = .artist
        item = profile
        song = nil
    }
    enum Field: CodingKey { case type }
    init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: Field.self)
        kind = Kind(rawValue: try fields.decodeIfPresent(String.self, forKey: .type) ?? "")
        song = kind == .track ? try? Track(from: decoder) : nil
        item = [.artist, .album, .playlist].contains(kind) ? try? CollectionItem(from: decoder) : nil
    }
}

extension Lyric {
    static func active(_ lines: [Lyric], at seconds: Double, offset: Double) -> Int? {
        guard seconds.isFinite, offset.isFinite else { return nil }
        var lo = 0, hi = lines.count
        while lo < hi {
            let mid = lo + (hi - lo) / 2
            if (lines[mid].time ?? .infinity) <= seconds - offset { lo = mid + 1 }
            else { hi = mid }
        }
        return lo == 0 ? nil : lo - 1
    }
    static func timed(_ lines: [Lyric]) -> Bool {
        guard let first = lines.first?.time else { return false }
        return lines.contains { ($0.time ?? first) > first } && lines.contains { $0.text != "♪" }
    }
}

extension Worker {
    func syncedText(_ track: Track, duration: Double) async throws -> [Lyric] {
        var original: [Lyric] = []
        var failure: Error?
        do { original = try await lyrics(track, duration: duration) }
        catch { try Task.checkCancellation(); failure = error }
        if Lyric.timed(original) { return original }
        let artist = track.artists.first?.name ?? ""
        if !artist.isEmpty {
            var c = URLComponents(string: "https://lrclib.net/api/search")!
            c.queryItems = [.init(name: "track_name", value: track.title), .init(name: "artist_name", value: artist)]
            c.percentEncodedQuery = c.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
            do {
                var request = URLRequest(url: c.url!, timeoutInterval: 10)
                request.setValue("Vasyan iOS/1.0.0", forHTTPHeaderField: "User-Agent")
                let (data, response) = try await http.data(for: request)
                struct Hit: Decodable {
                    let trackName, artistName, syncedLyrics: String?
                    let duration: Double?
                }
                func key(_ text: String?) -> String {
                    (text ?? "").lowercased().filter { $0.isLetter || $0.isNumber }
                }
                if (response as? HTTPURLResponse)?.statusCode == 200 {
                    let hits = try JSONDecoder().decode([Hit].self, from: data)
                    let length = duration > 0 ? duration : (track.durationMs ?? 0)/1000
                    func delta(_ hit: Hit) -> Double { abs((hit.duration ?? 0) - length) }
                    for hit in hits.sorted(by: { delta($0) < delta($1) }) {
                        guard key(hit.trackName) == key(track.title),
                              key(hit.artistName) == key(artist) || key(hit.artistName) == key(track.artist),
                              length <= 0 || delta(hit) <= 5, let raw = hit.syncedLyrics else { continue }
                        let lines = Lyric.parse(raw, synced: true)
                        if Lyric.timed(lines) { return lines }
                    }
                }
            } catch { try Task.checkCancellation() }
        }
        if let failure { throw failure }
        return original
    }
}

// Only the iOS Release target on ios-native describes an installable iPhone build.
// GitHub's "latest release" can be an APK or a Windows binary.
struct IPhoneBuild: Equatable {
    let version: String
    let number: Int

    static func parse(_ data: Data) throws -> IPhoneBuild {
        guard data.count <= 512 * 1024,
              let project = try PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any],
              let objects = project["objects"] as? [String: [String: Any]] else {
            throw URLError(.cannotParseResponse)
        }
        for item in objects.values where item["name"] as? String == "Release" {
            guard item["isa"] as? String == "XCBuildConfiguration",
                  let settings = item["buildSettings"] as? [String: Any],
                  settings["PRODUCT_BUNDLE_IDENTIFIER"] as? String == "dev.vasyan.ios.localplayer",
                  let version = settings["MARKETING_VERSION"] as? String,
                  version.range(of: #"^\d{1,5}(\.\d{1,5}){1,2}$"#, options: .regularExpression) != nil,
                  let raw = settings["CURRENT_PROJECT_VERSION"] as? String, let number = Int(raw), number > 0
            else { continue }
            return IPhoneBuild(version: version, number: number)
        }
        throw URLError(.cannotParseResponse)
    }

    static func latest(http: URLSession = Worker.live.http) async throws -> IPhoneBuild {
        let url = URL(string: "https://raw.githubusercontent.com/Kotumbaa/vasyan/ios-native/liner-ios/Vasyan.xcodeproj/project.pbxproj")!
        let request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 12)
        let (data, response) = try await http.data(for: request)
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw URLError(.badServerResponse) }
        return try parse(data)
    }

    func newer(than local: IPhoneBuild) -> Bool {
        let order = version.compare(local.version, options: .numeric)
        return order == .orderedDescending || (order == .orderedSame && number > local.number)
    }
}
