import Foundation
import CryptoKit
import Security

// Only the fan's Subsonic collection. Signed URLs never enter Track or the Worker API.
struct Bandcamp: Codable, Sendable {
    let username: String
    let password: String
    static let host = "bandcamp.com"
    static let mediaSession: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.httpShouldSetCookies = false
        config.urlCache = nil
        return URLSession(configuration: config)
    }()

    private func url(_ method: String, parameters: [String: String] = [:]) throws -> URL {
        let salt = UUID().uuidString.replacingOccurrences(of: "-", with: "")
        // Subsonic 1.16 token authentication, with a fresh salt per request.
        let token = Insecure.MD5.hash(data: Data((password + salt).utf8))
            .map { String(format: "%02x", $0) }.joined()
        var fields = ["u": username, "t": token, "s": salt, "v": "1.16.1", "c": "Vasyan", "f": "json"]
        fields.merge(parameters) { current, _ in current }
        var target = URLComponents()
        target.scheme = "https"
        target.host = Self.host
        target.path = "/api/subsonic/rest/\(method).view"
        target.queryItems = fields.map { URLQueryItem(name: $0.key, value: $0.value) }
        target.percentEncodedQuery = target.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
        guard let url = target.url else { throw URLError(.badURL) }
        return url
    }

    private func response(_ method: String, _ parameters: [String: String], http: URLSession) async throws -> [String: Any] {
        var request = URLRequest(url: try url(method, parameters: parameters),
                                 cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 4)
        request.httpShouldHandleCookies = false
        let (data, reply) = try await http.data(for: request)
        try Task.checkCancellation()
        guard (reply as? HTTPURLResponse)?.statusCode == 200,
              let root = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let result = root["subsonic-response"] as? [String: Any],
              result["status"] as? String == "ok" else { throw URLError(.badServerResponse) }
        return result
    }

    func verify(http: URLSession) async throws {
        _ = try await response("ping", [:], http: http)
    }

    func search(_ query: String, http: URLSession) async throws -> [Track] {
        let result = try await response("search3", [
            "query": query, "songCount": "40", "songOffset": "0",
            "albumCount": "0", "albumOffset": "0", "artistCount": "0", "artistOffset": "0"
        ], http: http)
        guard let page = result["searchResult3"] as? [String: Any] else { return [] }
        let songs = page["song"] as? [[String: Any]] ?? []
        return songs.compactMap { row in
            guard let id = row["id"] as? String ?? (row["id"] as? NSNumber)?.stringValue, !id.isEmpty,
                  let title = row["title"] as? String, !title.isEmpty,
                  let artist = row["artist"] as? String, !artist.isEmpty,
                  let duration = row["duration"] as? Double, duration > 0,
                  row["isDir"] as? Bool != true, row["isVideo"] as? Bool != true,
                  row["isPreview"] as? Bool != true, row["type"] as? String != "preview" else { return nil }
            let album = (row["album"] as? String).map { Track.Album(id: nil, title: $0) }
            return Track(id: "bc:" + id, title: title, artists: [.init(id: nil, name: artist)],
                         durationMs: duration * 1000, album: album, cover: nil,
                         explicit: nil, audioVariant: nil, type: "track")
        }
    }

    func stream(_ song: Track, http: URLSession) async throws -> Worker.Stream {
        let recording: Track
        if song.id.hasPrefix("bc:") {
            recording = song
        } else {
            guard song.recordingKey != nil, (song.durationMs ?? 0) > 0 else { throw URLError(.resourceUnavailable) }
            let choices = try await search(song.title, http: http)
            try Task.checkCancellation()
            guard let closest = choices.filter({ song.sameRecording(as: $0) }).min(by: {
                song.durationDifference($0) < song.durationDifference($1)
            }) else { throw URLError(.resourceUnavailable) }
            recording = closest
        }
        let id = String(recording.id.dropFirst(3))
        guard !id.isEmpty else { throw URLError(.badURL) }
        return Worker.Stream(url: try url("stream", parameters: ["id": id]), loudnessDb: nil)
    }

    private static func key(_ owner: String?) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: "dev.vasyan.ios.bandcamp.subsonic",
         kSecAttrAccount as String: owner.map { "user:" + $0 } ?? "guest"]
    }

    static func saved(owner: String?) -> Self? {
        guard UserDefaults.standard.integer(forKey: "bandcampRevision") > 0 else { return nil }
        var query = key(owner)
        query[kSecReturnData as String] = true
        var item: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess,
              let data = item as? Data else { return nil }
        return try? JSONDecoder().decode(Self.self, from: data)
    }

    static func store(_ credentials: Self?, owner: String?) throws {
        let query = key(owner)
        let status: OSStatus
        if let credentials {
            let attributes: [String: Any] = [
                kSecValueData as String: try JSONEncoder().encode(credentials),
                kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            ]
            let update = SecItemUpdate(query as CFDictionary, attributes as CFDictionary)
            status = update == errSecItemNotFound
                ? SecItemAdd(query.merging(attributes) { _, value in value } as CFDictionary, nil)
                : update
        } else {
            status = SecItemDelete(query as CFDictionary)
            if status == errSecItemNotFound { return }
        }
        guard status == errSecSuccess else { throw URLError(.cannotWriteToFile) }
    }
}

extension Track {
    // Preserve version words and all credited artists when comparing providers.
    var recordingKey: String? {
        func normalized(_ value: String) -> String {
            value.lowercased().split { !$0.isLetter && !$0.isNumber }.joined(separator: " ")
        }
        let name = normalized(title)
        let credits = artists.map { normalized($0.name) }.sorted()
        guard !name.isEmpty, !credits.isEmpty, !credits.contains("") else { return nil }
        return ([name] + credits).joined(separator: "|")
    }

    func durationDifference(_ other: Track) -> Double {
        guard let a = durationMs, let b = other.durationMs, a > 0, b > 0 else { return .infinity }
        return abs(a - b)
    }

    func sameRecording(as other: Track) -> Bool {
        guard let key = recordingKey, key == other.recordingKey else { return false }
        return durationDifference(other) <= 2000 &&
            (explicit == nil || other.explicit == nil || explicit == other.explicit)
    }
}
