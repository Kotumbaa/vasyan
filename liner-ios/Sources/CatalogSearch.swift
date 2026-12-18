import Foundation

enum CatalogSource: String, CaseIterable {
    case combined = "Все", youtube = "YouTube", spotify = "Spotify", soundCloud = "SoundCloud"
    static var initial: Self { UserDefaults.standard.bool(forKey: "catalog.spotify") ? .spotify : .combined }
}

enum SoundCloud {
    // Only public permalinks. Never forward a share token, a fragment or the account session.
    static func path(_ input: String) -> String? {
        guard let url = URLComponents(string: input), url.scheme == "https",
              let host = url.host?.lowercased(), ["soundcloud.com", "www.soundcloud.com", "m.soundcloud.com"].contains(host),
              url.user == nil, url.password == nil, url.port == nil,
              url.percentEncodedPath.range(of: #"^/[a-zA-Z0-9_-]+/[a-zA-Z0-9_-]+/?$"#, options: .regularExpression) != nil,
              !url.path.hasPrefix("/search/") else { return nil }
        return "/" + url.path.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
    }

    // Public mobile pages contain ordered search results and metadata for each visible recording.
    // Read the JSON only, never execute page scripts or load media URLs from the page.
    static func parse(_ data: Data, permalink: Bool) throws -> [Track] {
        typealias Object = [String: Any]
        guard data.count <= 4_000_000, let html = String(data: data, encoding: .utf8),
              let marker = html.range(of: #"<script[^>]*\bid=["']__NEXT_DATA__["'][^>]*>"#, options: .regularExpression),
              let end = html[marker.upperBound...].range(of: "</script>"),
              let root = try JSONSerialization.jsonObject(with: Data(html[marker.upperBound..<end.lowerBound].utf8)) as? Object,
              let props = root["props"] as? Object, let page = props["pageProps"] as? Object,
              let store = page["initialStoreState"] as? Object, let entities = store["entities"] as? Object,
              let tracks = entities["tracks"] as? [String: Object], let users = entities["users"] as? [String: Object]
        else { throw URLError(.cannotParseResponse) }
        let keys: [String]
        if permalink {
            guard let key = page["trackUrn"] as? String else { throw URLError(.resourceUnavailable) }
            keys = [key]
        } else {
            guard let searches = entities["searchResultsCollections"] as? [String: Object],
                  let results = searches.values.first?["data"] as? Object,
                  let list = results["collection"] as? [Object] else { throw URLError(.cannotParseResponse) }
            keys = list.compactMap { $0["id"] as? String }
        }
        let songs = keys.compactMap { key -> Track? in
            guard let t = tracks[key]?["data"] as? Object, let id = t["id"] as? Int, id > 0,
                  key == "soundcloud:tracks:\(id)", let title = t["title"] as? String, !title.isEmpty,
                  let userID = t["user"] as? String, let user = users[userID]?["data"] as? Object,
                  let uploader = user["username"] as? String, t["streamable"] as? Bool != false,
                  !["SNIP", "BLOCK"].contains(t["policy"] as? String ?? "") else { return nil }
            let published = (t["publisher_metadata"] as? Object)?["artist"] as? String
            let artist = (published?.isEmpty == false ? published : nil) ?? uploader
            var cover: Track.Cover?
            if let raw = t["artwork_url"] as? String, let url = URL(string: raw),
               url.scheme == "https", url.host?.hasSuffix(".sndcdn.com") == true {
                cover = .init(url: raw.replacingOccurrences(of: "-large.", with: "-t500x500."),
                              fallbackUrl: raw, width: nil, height: nil)
            }
            return Track(id: "sc:\(id)", title: title, artists: [.init(id: nil, name: artist)],
                         durationMs: t["duration"] as? Double, album: nil, cover: cover,
                         explicit: nil, audioVariant: nil, type: "track", playCount: t["playback_count"] as? Double)
        }
        if permalink && songs.isEmpty { throw URLError(.resourceUnavailable) }
        return songs
    }

    static func fetch(_ query: String, http: URLSession) async throws -> [Track] {
        let link = path(query)
        var url = URLComponents()
        url.scheme = "https"
        url.host = "m.soundcloud.com"
        url.path = link ?? "/search/sounds"
        if link == nil {
            url.queryItems = [URLQueryItem(name: "q", value: query)]
            url.percentEncodedQuery = url.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
        }
        guard let target = url.url else { throw URLError(.badURL) }
        var request = URLRequest(url: target, timeoutInterval: 8)
        request.httpShouldHandleCookies = false
        let (data, response) = try await http.data(for: request)
        try Task.checkCancellation()
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw URLError(.resourceUnavailable) }
        return try parse(data, permalink: link != nil)
    }
}

struct CatalogResults {
    var songs: [Track] = []
    var hits: [SearchHit] = []
    var unavailable: [String] = []

    static func merge(_ lists: [[Track]], query: String) -> [Track] {
        var seen = Set<String>()
        var songs: [Track] = []
        for i in 0..<(lists.map(\.count).max() ?? 0) {
            for list in lists where i < list.count && seen.insert(list[i].id).inserted { songs.append(list[i]) }
        }
        let keywords = query.lowercased().split { !$0.isLetter && !$0.isNumber }
        func matches(_ song: Track) -> Bool {
            let text = (song.title + " " + song.artist).lowercased()
            return keywords.allSatisfy { text.contains($0) }
        }
        return songs.filter(matches) + songs.filter { !matches($0) }
    }
}

extension Worker {
    func results(_ query: String, kind: Kind, source: CatalogSource) async throws -> CatalogResults {
        if SoundCloud.path(query) != nil {
            return CatalogResults(songs: try await SoundCloud.fetch(query, http: http))
        }
        var sources: [CatalogSource] = source == .combined ? [.youtube, .spotify, .soundCloud] : [source]
        if kind != .track && kind != .all { sources.removeAll { $0 == .soundCloud } }
        return try await withThrowingTaskGroup(of: (Int, CatalogResults).self) { group in
            for (index, provider) in sources.enumerated() {
                group.addTask {
                    do {
                        if provider == .soundCloud {
                            return (index, CatalogResults(songs: try await SoundCloud.fetch(query, http: http)))
                        }
                        let hits: [SearchHit] = try await catalog(query, kind: kind, spotify: provider == .spotify)
                        return (index, CatalogResults(songs: hits.compactMap(\.song), hits: hits.filter { $0.item != nil }))
                    } catch {
                        try Task.checkCancellation()
                        return (index, CatalogResults(unavailable: [provider.rawValue]))
                    }
                }
            }
            var ordered = Array(repeating: CatalogResults(), count: sources.count)
            for try await (index, result) in group { ordered[index] = result }
            var seen = Set<String>()
            let hits = ordered.flatMap(\.hits).filter {
                guard let item = $0.item else { return false }
                return seen.insert(($0.kind?.rawValue ?? "") + "/" + item.id).inserted
            }
            return CatalogResults(songs: CatalogResults.merge(ordered.map(\.songs), query: query),
                                  hits: hits, unavailable: ordered.flatMap(\.unavailable))
        }
    }
}
