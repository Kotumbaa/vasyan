import Foundation

struct Track: Codable, Identifiable, Equatable {
    struct Artist: Codable, Equatable { let id: String?; let name: String }
    struct Album: Codable, Equatable { let id: String?; let title: String }
    struct Cover: Codable, Equatable {
        let url: String?
        let fallbackUrl: String?
        let width: Int?
        let height: Int?
    }
    let id: String
    let title: String
    var artists: [Artist]
    let durationMs: Double?
    let album: Album?
    let cover: Cover?
    let explicit: Bool?
    let audioVariant: String?
    let type: String?
    var playCount: Double? = nil

    // Only keep the matched catalogue ID in memory. Do not send it to library/sync APIs.
    var matchedSoundCloud: String? = nil
    var encryptedOnlyOnSoundCloud = false
    private enum CodingKeys: String, CodingKey {
        case id, title, artists, durationMs, album, cover, explicit, audioVariant, type, playCount
    }

    var artist: String { artists.map(\.name).joined(separator: ", ") }
    var publicBandcamp: Bool { id.hasPrefix("bc0:") }
    var artwork: URL? {
        [cover?.url, cover?.fallbackUrl].compactMap { $0.flatMap(URL.init(string:)) }
            .first { $0.scheme == "https" }
    }
}

struct Session: Codable {
    struct User: Codable {
        let id: String
        let username, displayName: String?
        var bio, avatarUrl: String?
        var isPublic, showHistory, showActivity, showLikedTracks, participateLeaderboards: Bool?
    }
    let accessToken: String
    let refreshToken: String
    var expiresAt: Double? = nil
    let user: User
}

struct ServiceError: LocalizedError {
    enum StreamIssue: String {
        case recording = "Нет доступного потока для записи"
        case noMatch = "Нет совпадения по записи"
    }
    let message: String
    var status: Int? = nil
    var sessionExpired = false
    var streamIssue: StreamIssue? = nil
    var errorDescription: String? { message }
}

private final class NoRedirect: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) { completionHandler(nil) }
}

// Decode independent rows separately so one damaged snapshot cannot hide a page.
struct Items<T: Decodable>: Decodable {
    let items: [T]
    let nextCursor: String?
    private enum Field: CodingKey { case items, nextCursor }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Field.self)
        nextCursor = try c.decodeIfPresent(String.self, forKey: .nextCursor)
        var rows = try c.nestedUnkeyedContainer(forKey: .items)
        var result: [T] = []
        var failure: Error?
        while !rows.isAtEnd {
            let row = try rows.superDecoder()
            do { result.append(try T(from: row)) }
            catch { failure = error }
        }
        if result.isEmpty, let failure { throw failure }
        items = result
    }
}

struct Worker {
    static let host = "vasyan-worker.vasyan.workers.dev"
    static let live = Worker(http: URLSession(configuration: .ephemeral,
                                              delegate: NoRedirect(), delegateQueue: nil), publicBandcampEnabled: false)
    let http: URLSession
    var publicBandcampEnabled = true

    // Older deployments route even source=bandcamp to SoundCloud. Only a missing
    // catalogue endpoint (never a single recording miss) disables that route.
    private actor BandcampSupport {
        private var retryAfter = Date.distantPast
        var available: Bool { Date() >= retryAfter }
        func missing() { retryAfter = Date().addingTimeInterval(300) }
    }
    private let bandcampSupport = BandcampSupport()
    private struct Item: Decodable { let track: Track }
    private typealias Tracks = Items<Track>
    private typealias Page = Items<Item>

    func call(_ path: String, method: String = "GET", query: [String: String] = [:],
                      body: Data? = nil, token: String? = nil, timeout: TimeInterval = 40) async throws -> Data {
        var c = URLComponents()
        c.scheme = "https"
        c.host = Self.host
        c.percentEncodedPath = "/v1/" + path
        if !query.isEmpty {
            c.queryItems = query.map { URLQueryItem(name: $0.key, value: $0.value) }
            c.percentEncodedQuery = c.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
        }
        guard let url = c.url else { throw URLError(.badURL) }
        var req = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: timeout)
        req.httpMethod = method
        req.httpBody = body
        if body != nil { req.setValue("application/json", forHTTPHeaderField: "Content-Type") }
        if let token { req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization") }
        let (data, response) = try await http.data(for: req)
        try Task.checkCancellation()
        guard let response = response as? HTTPURLResponse else { throw URLError(.badServerResponse) }
        let status = response.statusCode
        guard (200..<300).contains(status) else {
            struct Failure: Decodable { let code: String?; let message: String? }
            let failure = try? JSONDecoder().decode(Failure.self, from: data)
            let code = failure?.code
            let expired = path == "auth/refresh" && status == 401 &&
                (code == "INVALID_REFRESH_TOKEN" || code == "REFRESH_SESSION_EXPIRED")
            let message: String
            var issue: ServiceError.StreamIssue?
            switch (status, path) {
            case (409, "auth/register"): message = "Почта или имя пользователя уже заняты."
            case (400, "auth/register"): message = "Проверь почту, пароль (от 6 символов) и имя (3–24 латинские буквы, цифры или _)."
            case (401, "auth/login"): message = "Проверь имя пользователя и пароль."
            case (401, "auth/refresh") where expired: message = "Срок входа истёк. Войди снова."
            case (401, "auth/refresh"): message = "Не удалось обновить сеанс. Попробуй позже."
            case (401, _): message = "Сервис отклонил запрос. Попробуй позже."
            case (502, "stream/resolve") where code == "STREAM_UNAVAILABLE":
                let detail = failure?.message ?? ""
                if detail.contains("sc:matching-recording-unavailable") || detail.contains("sc:id-no-playable") {
                    issue = .recording
                    message = "Трек найден, но доступный поток получить не удалось."
                } else if detail.contains("sc:no-matching-recording") {
                    issue = .noMatch
                    message = "Не удалось найти совпадающую запись."
                } else {
                    message = "Не удалось получить аудио. Попробуй позже."
                }
            case (502, "stream/resolve"): message = "Не удалось получить аудио. Попробуй позже."
            default: message = "Ошибка сервера Vasyan (\(status)). Попробуй ещё раз."
            }
            throw ServiceError(message: message, status: status, sessionExpired: expired, streamIssue: issue)
        }
        return data
    }

    func authenticate(_ credentials: [String: String], refresh: Bool = false) async throws -> Session {
        let data = try await call(refresh ? "auth/refresh" : "auth/login", method: "POST",
                                  body: JSONEncoder().encode(credentials))
        return try JSONDecoder().decode(Session.self, from: data)
    }

    func search(_ text: String, timeout: TimeInterval = 40) async throws -> [Track] {
        let data = try await call("catalog/search", query: ["q": text, "type": "track"], timeout: timeout)
        return try JSONDecoder().decode(Tracks.self, from: data).items
    }

    private static func bandcampID(_ id: String) -> Bool {
        id.hasPrefix("bc0:") && id.utf8.count > 4 && id.utf8.dropFirst(4).allSatisfy {
            (97...122).contains($0) || (48...57).contains($0) || $0 == 45
        }
    }

    func bandcampTracks(_ query: String) async throws -> [Track] {
        guard publicBandcampEnabled, await bandcampSupport.available else { return [] }
        let data: Data
        do {
            data = try await call("catalog/bandcamp", query: ["q": query], timeout: 4)
        } catch let error as ServiceError where error.status == 404 {
            await bandcampSupport.missing()
            return []
        }
        return try JSONDecoder().decode(Tracks.self, from: data).items.filter {
            Self.bandcampID($0.id) && $0.type == "track" && $0.recordingKey != nil && ($0.durationMs ?? 0) > 0
        }
    }

    func popular() async throws -> [Track] {
        let data = try await call("explore/popular", query: ["window": "24h", "limit": "30"], timeout: 10)
        return try JSONDecoder().decode(Page.self, from: data).items.map(\.track)
    }

    func liked(_ token: String) async throws -> [Track] {
        var tracks = [Track]()
        var cursors = Set<String>()
        var seen = Set<String>()
        var query = ["limit": "200"]
        while true {
            let data = try await call("me/library/tracks", query: query, token: token)
            let page = try JSONDecoder().decode(Page.self, from: data)
            tracks += page.items.map(\.track).filter { seen.insert($0.id).inserted }
            guard let next = page.nextCursor, !next.isEmpty else { return tracks }
            guard cursors.insert(next).inserted else { throw URLError(.badServerResponse) }
            query["cursor"] = next
        }
    }

    func setLiked(_ track: Track, value: Bool, token: String) async throws {
        guard !track.id.isEmpty, track.id != ".", track.id != "..",
              let id = track.id.addingPercentEncoding(withAllowedCharacters: .alphanumerics) else {
            throw URLError(.badURL)
        }
        let body = value ? try JSONEncoder().encode(["track": track]) : nil
        _ = try await call("me/library/tracks/" + id, method: value ? "PUT" : "DELETE",
                           body: body, token: token)
    }

    struct Stream: Decodable {
        let url: URL
        let loudnessDb: Double?
        var alternateFailed = false
        private enum CodingKeys: String, CodingKey { case url, loudnessDb }
    }

    func stream(_ track: Track) async throws -> URL { try await resolve(track).url }

    func resolve(_ track: Track, bandcamp: Bool = false) async throws -> Stream {
        var query = ["videoId": track.id, "title": track.title, "artist": track.artist,
                     "durationMs": String(track.durationMs ?? 0)]
        if bandcamp {
            guard publicBandcampEnabled, await bandcampSupport.available else {
                throw ServiceError(message: "Не удалось открыть запись в плеере.")
            }
            guard track.publicBandcamp ? Self.bandcampID(track.id) : track.recordingKey != nil && (track.durationMs ?? 0) > 0
            else { throw URLError(.resourceUnavailable) }
            query["source"] = "bandcamp"
        } else if let id = track.matchedSoundCloud, id.range(of: #"^sc:[1-9][0-9]{0,18}$"#, options: .regularExpression) != nil {
            query["videoId"] = id
        } else if track.publicBandcamp {
            query["source"] = "soundcloud"
        }
        let data = try await call("stream/resolve", query: query, timeout: bandcamp ? 5 : 10)
        let stream = try JSONDecoder().decode(Stream.self, from: data)
        let url = stream.url
        guard url.scheme == "https", url.host == Self.host, url.user == nil, url.password == nil,
              url.port == nil || url.port == 443,
              ["/v1/stream/play", "/v1/stream/play.m3u8"].contains(url.path)
        else { throw URLError(.badServerResponse) }
        if bandcamp {
            struct Recording: Decodable {
                let source, recordingId, mimeType: String
                let isHls: Bool
                let durationMs: Double
            }
            let recording = try JSONDecoder().decode(Recording.self, from: data)
            let parts = URLComponents(url: url, resolvingAgainstBaseURL: false)
            guard recording.source == "bandcamp", Self.bandcampID(recording.recordingId),
                  !track.publicBandcamp || recording.recordingId == track.id,
                  recording.durationMs > 0, abs(recording.durationMs - (track.durationMs ?? recording.durationMs)) <= 2000,
                  recording.mimeType == "audio/mpeg", !recording.isHls, url.fragment == nil,
                  parts?.percentEncodedPath == "/v1/stream/play",
                  parts?.queryItems == [URLQueryItem(name: "videoId", value: recording.recordingId)]
            else { throw URLError(.badServerResponse) }
        }
        return stream
    }
}

extension Worker {
    // A name can itself contain a comma. Only the catalogue defines credit boundaries.
    static func artistCredits(_ runs: [[String: Any]]) -> [Track.Artist] {
        typealias Obj = [String: Any]
        var seen = Set<String>()
        var artists = [Track.Artist]()
        for run in runs {
            guard let name = (run["text"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !name.isEmpty,
                  let endpoint = (run["navigationEndpoint"] as? Obj)?["browseEndpoint"] as? Obj,
                  let id = endpoint["browseId"] as? String, !id.isEmpty else { continue }
            let config = endpoint["browseEndpointContextSupportedConfigs"] as? Obj
            let type = (config?["browseEndpointContextMusicConfig"] as? Obj)?["pageType"] as? String
            guard type == "MUSIC_PAGE_TYPE_ARTIST" || type == "MUSIC_PAGE_TYPE_USER_CHANNEL"
                    || (type == nil && id.hasPrefix("UC")), seen.insert(id).inserted else { continue }
            artists.append(.init(id: id, name: name))
        }
        if artists.isEmpty, let name = runs.first?["text"] as? String, !name.isEmpty {
            artists.append(.init(id: nil, name: name))
        }
        return artists
    }

    func deviceSearch(_ query: String, videos: Bool = false) async throws -> [Track] {
        let version = "1.20260911.08.00"
        let filter = videos ? "EgWKAQIQAWoKEAkQBRAKEAMQBA%3D%3D" : "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"
        var req = URLRequest(url: URL(string: "https://music.youtube.com/youtubei/v1/search?prettyPrint=false")!, timeoutInterval: 8)
        req.httpMethod = "POST"
        req.httpShouldHandleCookies = false
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.setValue("67", forHTTPHeaderField: "X-YouTube-Client-Name")
        req.setValue(version, forHTTPHeaderField: "X-YouTube-Client-Version")
        req.httpBody = try JSONSerialization.data(withJSONObject: [
            "context": ["client": ["clientName":"WEB_REMIX","clientVersion":version,"hl":"en"]],
            "query": query, "params": filter
        ])
        let (data, response) = try await http.data(for: req)
        guard (response as? HTTPURLResponse)?.statusCode == 200, data.count < 6000000 else { throw URLError(.badServerResponse) }
        typealias Obj = [String:Any]
        var songs = [Track]()
        var seen = Set<String>()
        func visit(_ node: Any) {
            if let children = node as? [Any] { children.forEach(visit); return }
            guard let obj = node as? Obj else { return }
            guard let row = obj["musicResponsiveListItemRenderer"] as? Obj else { obj.values.forEach(visit); return }
            guard let id = (row["playlistItemData"] as? Obj)?["videoId"] as? String,
                  id.utf8.count == 11, id.range(of: "^[A-Za-z0-9_-]+$", options: .regularExpression) != nil, seen.insert(id).inserted, let cols = row["flexColumns"] as? [Obj], cols.count >= 2 else { return }
            func runs(_ col: Obj) -> [Obj] {
                let item = col["musicResponsiveListItemFlexColumnRenderer"] as? Obj
                return (item?["text"] as? Obj)?["runs"] as? [Obj] ?? []
            }
            let meta = cols.dropFirst().flatMap(runs)
            let artists = Self.artistCredits(meta)
            guard let title = runs(cols[0]).first?["text"] as? String, !artists.isEmpty else { return }
            let parts = (meta.last?["text"] as? String ?? "").split(separator: ":").compactMap { Double($0) }
            let duration = parts.count == 2 ? (parts[0]*60 + parts[1])*1000 : nil
            let thumb = (row["thumbnail"] as? Obj)?["musicThumbnailRenderer"] as? Obj
            let images = (thumb?["thumbnail"] as? Obj)?["thumbnails"] as? [Obj]
            let art = (images?.last?["url"] as? String).flatMap { raw -> String? in
                guard let url = URL(string: raw), url.scheme == "https",
                      let host = url.host, host.hasSuffix(".ytimg.com") || host.hasSuffix(".googleusercontent.com") else { return nil }
                return raw
            }
            songs.append(Track(id: id, title: title, artists: artists,
                               durationMs: duration, album: nil, cover: art.map { .init(url: $0, fallbackUrl: nil, width: nil, height: nil) },
                               explicit: nil, audioVariant: nil, type: "track"))
        }
        visit(try JSONSerialization.jsonObject(with: data))
        return songs
    }
}
