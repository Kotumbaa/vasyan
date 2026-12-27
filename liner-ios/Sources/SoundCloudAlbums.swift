import Foundation

extension SoundCloud {
    private static let albumPrefix = "sc:album:"

    // Keep only the public permalink. Never forward a share token or a private set path.
    static func albumID(_ url: String) -> String? {
        guard let parts = URLComponents(string: url), parts.scheme == "https",
              let host = parts.percentEncodedHost?.lowercased(),
              ["soundcloud.com", "www.soundcloud.com", "m.soundcloud.com"].contains(host),
              parts.user == nil, parts.password == nil, parts.port == nil,
              parts.queryItems?.contains(where: { $0.name.lowercased() == "secret_token" }) != true,
              parts.percentEncodedPath.range(of: #"^/[a-zA-Z0-9_-]+/sets/[a-zA-Z0-9_-]+/?$"#,
                                             options: .regularExpression) != nil else { return nil }
        return albumPrefix + parts.percentEncodedPath.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
    }

    private static func albumEntities(path: String, query: String? = nil,
                                      http: URLSession) async throws -> [String: Any] {
        var parts = URLComponents()
        parts.scheme = "https"
        parts.host = "m.soundcloud.com"
        parts.path = path
        if let query {
            parts.queryItems = [URLQueryItem(name: "q", value: query)]
            parts.percentEncodedQuery = parts.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
        }
        guard let target = parts.url else { throw URLError(.badURL) }
        var request = URLRequest(url: target, timeoutInterval: 6)
        request.httpShouldHandleCookies = false
        let (data, reply) = try await http.data(for: request)
        try Task.checkCancellation()
        guard (reply as? HTTPURLResponse)?.statusCode == 200 else { throw URLError(.resourceUnavailable) }
        return try entities(data)
    }

    static func albums(_ query: String, http: URLSession) async throws -> [CollectionItem] {
        let text = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !text.contains("://") else { return [] }
        let store = try await albumEntities(path: "/search/albums", query: text, http: http)
        typealias Object = [String: Any]
        guard let searches = store["searchResultsCollections"] as? [String: Object],
              let page = searches["albums:" + text] ?? searches.first(where: { $0.key.hasPrefix("albums:") })?.value,
              let data = page["data"] as? Object,
              let rows = data["collection"] as? [Object] else { throw URLError(.cannotParseResponse) }
        var seen = Set<String>()
        return rows.compactMap { row in
            guard let key = row["id"] as? String,
                  let item = albumItem(key, store: store, details: false),
                  seen.insert(item.id).inserted else { return nil }
            return item
        }
    }

    static func album(_ id: String, http: URLSession) async throws -> CollectionItem {
        guard id.hasPrefix(albumPrefix) else { throw URLError(.badURL) }
        let path = "/" + String(id.dropFirst(albumPrefix.count))
        guard albumID("https://soundcloud.com" + path) == id else { throw URLError(.badURL) }
        let store = try await albumEntities(path: path, http: http)
        guard let sets = store["playlists"] as? [String: [String: Any]] else { throw URLError(.cannotParseResponse) }
        for key in sets.keys {
            if let item = albumItem(key, store: store, details: true), item.id == id { return item }
        }
        throw URLError(.resourceUnavailable)
    }

    private static func albumItem(_ key: String, store: [String: Any], details: Bool) -> CollectionItem? {
        typealias Object = [String: Any]
        guard let sets = store["playlists"] as? [String: Object], let album = sets[key]?["data"] as? Object,
              let number = album["id"] as? Int, number > 0, key == "soundcloud:playlists:\(number)",
              album["is_album"] as? Bool == true, album["public"] as? Bool == true,
              album["sharing"] as? String == "public",
              let link = album["permalink_url"] as? String, let id = albumID(link),
              let title = album["title"] as? String, !title.isEmpty,
              let users = store["users"] as? [String: Object], let author = album["user"] as? String,
              let user = users[author]?["data"] as? Object, let userID = user["id"] as? Int, userID > 0,
              author == "soundcloud:users:\(userID)", let name = user["username"] as? String, !name.isEmpty
        else { return nil }
        let artist = Track.Artist(id: "sc:user:\(userID)", name: name)
        var cover: Track.Cover?
        if let raw = album["artwork_url"] as? String, let url = URL(string: raw),
           url.scheme == "https", url.host?.hasSuffix(".sndcdn.com") == true,
           url.user == nil, url.password == nil, url.port == nil {
            cover = .init(url: raw.replacingOccurrences(of: "-large.", with: "-t500x500."),
                          fallbackUrl: raw, width: nil, height: nil)
        }
        // Search results carry incomplete track stubs. Resolve tracks only on the set page,
        // following its ordered list rather than the order of the entity dictionary.
        let refs = album["tracks"] as? [String] ?? album["collection"] as? [String] ?? []
        let tracks = store["tracks"] as? [String: Object]
        let songs: [Track]? = details ? refs.compactMap { ref in
            guard let raw = tracks?[ref]?["data"] as? Object,
                  raw["public"] as? Bool == true, raw["sharing"] as? String == "public",
                  let song = track(ref, entities: store) else { return nil }
            return Track(id: song.id, title: song.title, artists: song.artists, durationMs: song.durationMs,
                         album: .init(id: id, title: title), cover: song.cover ?? cover,
                         explicit: song.explicit, audioVariant: song.audioVariant, type: song.type,
                         playCount: song.playCount, encryptedOnlyOnSoundCloud: song.encryptedOnlyOnSoundCloud)
        } : nil
        let date = album["release_date"] as? String ?? album["published_at"] as? String
        return CollectionItem(id: id, title: title, name: nil, cover: cover ?? songs?.first?.cover, coverUrls: nil,
                              trackCount: album["track_count"] as? Int ?? refs.count,
                              description: album["description"] as? String, isPublic: true, bio: nil,
                              tracks: songs, albums: nil, singles: nil,
                              year: date.flatMap { Int($0.prefix(4)) }, artists: [artist])
    }
}
