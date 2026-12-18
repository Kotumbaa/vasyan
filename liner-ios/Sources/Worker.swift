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
    let artists: [Artist]
    let durationMs: Double?
    let album: Album?
    let cover: Cover?
    let explicit: Bool?
    let audioVariant: String?
    let type: String?
    var playCount: Double? = nil

    var artist: String { artists.map(\.name).joined(separator: ", ") }
    var artwork: URL? {
        [cover?.url, cover?.fallbackUrl].compactMap { $0.flatMap(URL.init(string:)) }
            .first { $0.scheme == "https" }
    }
}

struct Session: Codable {
    struct User: Codable { let id: String; let username: String?; let displayName: String? }
    let accessToken: String
    let refreshToken: String
    let user: User
}

struct ServiceError: LocalizedError {
    let message: String
    var status: Int? = nil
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
                                              delegate: NoRedirect(), delegateQueue: nil))
    let http: URLSession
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
            let message: String
            switch (status, path) {
            case (409, "auth/register"): message = "Почта или имя пользователя уже заняты."
            case (400, "auth/register"): message = "Проверь почту, пароль (от 6 символов) и имя (3–24 латинские буквы, цифры или _)."
            case (401, "auth/login"): message = "Проверь имя пользователя и пароль."
            case (401, _): message = "Войди в аккаунт ещё раз."
            case (502, "stream/resolve"): message = "Сервер не нашёл аудио. Попробуй другой трек."
            default: message = "Ошибка сервера Vasyan (\(status)). Попробуй ещё раз."
            }
            throw ServiceError(message: message, status: status)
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

    func popular() async throws -> [Track] {
        let data = try await call("explore/popular", query: ["window": "7d", "limit": "30"])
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

    struct Stream: Decodable { let url: URL; let loudnessDb: Double? }

    func stream(_ track: Track) async throws -> URL { try await resolve(track).url }

    func resolve(_ track: Track) async throws -> Stream {
        let query = ["videoId": track.id, "title": track.title, "artist": track.artist,
                     "durationMs": String(track.durationMs ?? 0)]
        let data = try await call("stream/resolve", query: query)
        let stream = try JSONDecoder().decode(Stream.self, from: data)
        let url = stream.url
        guard url.scheme == "https", url.host == Self.host, url.user == nil, url.password == nil,
              url.port == nil || url.port == 443,
              ["/v1/stream/play", "/v1/stream/play.m3u8"].contains(url.path)
        else { throw URLError(.badServerResponse) }
        return stream
    }
}
